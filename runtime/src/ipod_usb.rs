//! An emulated iPod as a computer sees it over USB in disk mode: a high-speed mass-storage device
//! (bulk-only transport, SCSI) with Apple's identity, backed by the iPod's drive image.
//!
//! iTunes and iOpenPod recognise an iPod by its USB ids and serial (the FireWire GUID), by the
//! SCSI INQUIRY strings `Apple` / `iPod`, and by SysInfoExtended, the device's plist that Apple's
//! firmware returns in INQUIRY vital product data pages 0xC2 onwards (listed by page 0xC0). Those
//! name the model, its firmware release and the updater family that game keys are bound to.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::usbip::{Device, Info, SPEED_HIGH};

/// What differs between iPod models.
pub struct Model {
    pub name: &'static str,
    pub product: u16,
    /// The bytes a block of the disk holds, as the drive's partition table counts them.
    pub block: u32,
    /// SysInfoExtended with `{GUID}` and `{SERIAL}` where the device's own go.
    pub sysinfo: &'static str,
    /// The last three characters of the serial number, which name the exact model.
    pub serial_suffix: &'static str,
}

/// The iPod nano (3rd generation), 8 GB, running RetailOS 1.1.3 (updater family 26).
pub const NANO3G: Model = Model {
    name: "iPod nano",
    product: 0x1262,
    block: n3g::mkdisk::BLOCK as u32,
    sysinfo: include_str!("../usb/nano3g-SysInfoExtended.plist"),
    serial_suffix: "Y0R",
};

/// The iPod (5th generation, late 2006: the 5.5G) running RetailOS 1.3 (updater family 25). Its
/// serial is the one its firmware shows, from the machine's identity.
pub const IPOD_5_5G: Model = Model {
    name: "iPod",
    product: 0x1209,
    block: 512,
    sysinfo: include_str!("../usb/ipod5.5g-SysInfoExtended.plist"),
    serial_suffix: "",
};

const BULK_IN: u8 = 0x81;
const BULK_OUT: u8 = 0x02;
const MAX_PACKET: u16 = 512;
/// Bytes of SysInfoExtended in one vital product data page, as Apple's firmware splits it.
const VPD_CHUNK: usize = 248;
/// The largest transfer one command may ask for.
const MAX_TRANSFER: usize = 16 << 20;

const CBW_SIGNATURE: u32 = 0x4342_5355;
const CSW_SIGNATURE: u32 = 0x5342_5355;

/// The serial number the device reports: unique per GUID, ending in the model's suffix.
pub fn serial_number(model: &Model, guid: [u8; 8]) -> String {
    const ALNUM: &[u8] = b"0123456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut v = u64::from_be_bytes(guid);
    let mut s = String::from("8K");
    for _ in 0..6 {
        s.push(ALNUM[(v % ALNUM.len() as u64) as usize] as char);
        v /= ALNUM.len() as u64;
    }
    s + model.serial_suffix
}

pub fn guid_hex(guid: [u8; 8]) -> String {
    guid.iter().map(|b| format!("{b:02X}")).collect()
}

/// The device's SysInfoExtended, without indentation: pages 0xC2..=0xFF hold at most 62 chunks.
pub fn sysinfo_extended(model: &Model, guid: [u8; 8], serial: &str) -> String {
    let doc = model.sysinfo.replace("{GUID}", &guid_hex(guid)).replace("{SERIAL}", serial);
    let mut out: String = doc.lines().map(|l| l.trim_start()).collect::<Vec<_>>().join("\n");
    out.push('\n');
    out
}

pub fn info(model: &Model, busid: &str) -> Info {
    Info {
        busid: busid.into(),
        speed: SPEED_HIGH,
        vendor: 0x05ac,
        product: model.product,
        bcd_device: 0x0001,
        class: (0, 0, 0),
        configuration: 1,
        configurations: 1,
        interfaces: vec![(8, 6, 0x50)],
    }
}

enum Phase {
    /// Waiting for a command block.
    Command,
    /// Data and then the status for the host to read.
    DataIn { data: Vec<u8>, at: usize, csw: [u8; 13] },
    /// The status alone.
    Status([u8; 13]),
    /// Data the host sends for a WRITE (or a command whose data is ignored).
    DataOut { lba: Option<u64>, reject: bool, buf: Vec<u8>, want: usize, tag: u32 },
}

pub struct IpodDisk {
    file: File,
    model: &'static Model,
    blocks: u64,
    guid: [u8; 8],
    serial: String,
    sysx: Vec<u8>,
    phase: Phase,
    /// Sense key, additional sense code and qualifier of the last failed command.
    sense: (u8, u8, u8),
    /// The host ejected the medium (START STOP UNIT): the device has been "unplugged".
    pub ejected: bool,
}

impl IpodDisk {
    pub fn open(model: &'static Model, drive: &Path, guid: [u8; 8], serial: String) -> std::io::Result<IpodDisk> {
        let file = std::fs::OpenOptions::new().read(true).write(true).open(drive)?;
        let blocks = file.metadata()?.len() / model.block as u64;
        Ok(IpodDisk {
            file,
            model,
            blocks,
            guid,
            sysx: sysinfo_extended(model, guid, &serial).into_bytes(),
            serial,
            phase: Phase::Command,
            sense: (0, 0, 0),
            ejected: false,
        })
    }

    fn string(&self, idx: u8) -> Option<Vec<u8>> {
        let s = match idx {
            0 => return Some(vec![4, 3, 0x09, 0x04]),
            1 => "Apple Inc.".to_string(),
            2 => self.model.name.to_string(),
            3 => guid_hex(self.guid),
            _ => return None,
        };
        let mut d = vec![0u8, 3];
        for u in s.encode_utf16() {
            d.extend_from_slice(&u.to_le_bytes());
        }
        d[0] = d.len() as u8;
        Some(d)
    }

    fn configuration(&self) -> Vec<u8> {
        let mut c = vec![9, 2, 0, 0, 1, 1, 0, 0xc0, 250];
        c.extend_from_slice(&[9, 4, 0, 0, 2, 8, 6, 0x50, 0]);
        for ep in [BULK_IN, BULK_OUT] {
            c.extend_from_slice(&[7, 5, ep, 2]);
            c.extend_from_slice(&MAX_PACKET.to_le_bytes());
            c.push(0);
        }
        let n = c.len() as u16;
        c[2..4].copy_from_slice(&n.to_le_bytes());
        c
    }

    fn vpd_pages(&self) -> Vec<u8> {
        (0xc2..=0xff).take(self.sysx.len().div_ceil(VPD_CHUNK)).collect()
    }

    fn inquiry(&self, cdb: &[u8]) -> Option<Vec<u8>> {
        let (evpd, page) = (cdb[1] & 1 != 0, cdb[2]);
        let vpd = |page: u8, body: &[u8]| {
            let mut d = vec![0, page, (body.len() >> 8) as u8, body.len() as u8];
            d.extend_from_slice(body);
            d
        };
        if !evpd {
            let mut d = vec![0u8; 36];
            d[1] = 0x80; // removable
            d[2] = 0x02;
            d[3] = 0x02;
            d[4] = 31;
            d[8..16].copy_from_slice(b"Apple   ");
            d[16..32].copy_from_slice(b"iPod            ");
            d[32..36].copy_from_slice(b"1.62");
            return Some(d);
        }
        match page {
            0x00 => {
                let mut p = vec![0x00, 0x80, 0x83, 0xc0];
                p.extend(self.vpd_pages());
                Some(vpd(0, &p))
            }
            0x80 => Some(vpd(0x80, self.serial.as_bytes())),
            0x83 => {
                let mut desc = vec![0x01, 0x03, 0x00, 8];
                desc.extend_from_slice(&self.guid);
                Some(vpd(0x83, &desc))
            }
            0xc0 => Some(vpd(0xc0, &self.vpd_pages())),
            p if p >= 0xc2 && ((p - 0xc2) as usize) < self.sysx.len().div_ceil(VPD_CHUNK) => {
                let at = (p - 0xc2) as usize * VPD_CHUNK;
                Some(vpd(p, &self.sysx[at..(at + VPD_CHUNK).min(self.sysx.len())]))
            }
            _ => None,
        }
    }

    fn read_blocks(&mut self, lba: u64, n: u64) -> std::io::Result<Vec<u8>> {
        let bs = self.model.block as u64;
        let mut buf = vec![0u8; (n * bs) as usize];
        self.file.seek(SeekFrom::Start(lba * bs))?;
        self.file.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn csw(tag: u32, residue: u32, status: u8) -> [u8; 13] {
        let mut c = [0u8; 13];
        c[0..4].copy_from_slice(&CSW_SIGNATURE.to_le_bytes());
        c[4..8].copy_from_slice(&tag.to_le_bytes());
        c[8..12].copy_from_slice(&residue.to_le_bytes());
        c[12] = status;
        c
    }

    fn fail(&mut self, sense: (u8, u8, u8)) -> Result<Vec<u8>, ()> {
        self.sense = sense;
        Err(())
    }

    /// Run a command whose data (if any) goes to the host.
    fn command_in(&mut self, cdb: &[u8]) -> Result<Vec<u8>, ()> {
        const ILLEGAL: (u8, u8, u8) = (5, 0x20, 0);
        const OUT_OF_RANGE: (u8, u8, u8) = (5, 0x21, 0);
        const NOT_PRESENT: (u8, u8, u8) = (2, 0x3a, 0);
        let be16 = |o: usize| u16::from_be_bytes([cdb[o], cdb[o + 1]]) as u64;
        let be32 = |o: usize| u32::from_be_bytes(cdb[o..o + 4].try_into().unwrap()) as u64;
        let op = cdb[0];
        if self.ejected && !matches!(op, 0x03 | 0x12) {
            return self.fail(NOT_PRESENT);
        }
        let last = self.blocks - 1;
        let bs = self.model.block;
        match op {
            0x00 | 0x1e | 0x35 | 0x2f | 0x91 => Ok(Vec::new()),
            0x1b => {
                // START STOP UNIT with LOEJ and not START: the host ejected the iPod.
                if cdb[4] & 3 == 2 {
                    self.ejected = true;
                }
                Ok(Vec::new())
            }
            0x03 => {
                let (k, asc, q) = std::mem::take(&mut self.sense);
                let mut d = vec![0u8; 18];
                (d[0], d[2], d[7], d[12], d[13]) = (0x70, k, 10, asc, q);
                Ok(d)
            }
            0x12 => match self.inquiry(cdb) {
                Some(d) => Ok(d),
                None => self.fail((5, 0x24, 0)),
            },
            0x25 => {
                let mut d = (last.min(u32::MAX as u64) as u32).to_be_bytes().to_vec();
                d.extend_from_slice(&bs.to_be_bytes());
                Ok(d)
            }
            0x9e if cdb[1] & 0x1f == 0x10 => {
                let mut d = last.to_be_bytes().to_vec();
                d.extend_from_slice(&bs.to_be_bytes());
                d.resize(32, 0);
                Ok(d)
            }
            0x23 => {
                let mut d = vec![0, 0, 0, 8];
                d.extend_from_slice(&(self.blocks.min(u32::MAX as u64) as u32).to_be_bytes());
                d.push(2);
                d.extend_from_slice(&bs.to_be_bytes()[1..]);
                Ok(d)
            }
            // MODE SENSE: no pages, not write-protected.
            0x1a => Ok(vec![3, 0, 0, 0]),
            0x5a => Ok(vec![0, 6, 0, 0, 0, 0, 0, 0]),
            0x28 | 0x88 => {
                let (lba, n) = if op == 0x28 { (be32(2), be16(7)) } else { (u64::from_be_bytes(cdb[2..10].try_into().unwrap()), be32(10)) };
                if lba + n > self.blocks || (n * bs as u64) as usize > MAX_TRANSFER {
                    return self.fail(OUT_OF_RANGE);
                }
                self.read_blocks(lba, n).or_else(|e| {
                    warn!("USB disk: read of {n} blocks at {lba}: {e}");
                    self.fail((3, 0x11, 0))
                })
            }
            // READ BUFFER: Apple's vendor channel; nothing to report.
            0x3c => Ok(vec![0u8; (u32::from_be_bytes([0, cdb[6], cdb[7], cdb[8]]) as usize).min(4096)]),
            _ => {
                debug!("USB disk: unsupported SCSI command {:02x?}", cdb);
                self.fail(ILLEGAL)
            }
        }
    }

    fn command(&mut self, cbw: &[u8]) {
        let tag = u32::from_le_bytes(cbw[4..8].try_into().unwrap());
        let want = u32::from_le_bytes(cbw[8..12].try_into().unwrap()) as usize;
        let to_host = cbw[12] & 0x80 != 0;
        let cdb = &cbw[15..15 + (cbw[14] as usize & 0x1f).clamp(6, 16)];
        let op = cdb[0];
        if !to_host && want > 0 {
            // WRITE(10)/(16) land on the disk; other data from the host (Apple's WRITE BUFFER
            // vendor channel, MODE SELECT) is taken and accepted.
            let lba = match op {
                0x2a => Some((u32::from_be_bytes(cdb[2..6].try_into().unwrap()) as u64, u16::from_be_bytes([cdb[7], cdb[8]]) as u64)),
                0x8a => Some((u64::from_be_bytes(cdb[2..10].try_into().unwrap()), u32::from_be_bytes(cdb[10..14].try_into().unwrap()) as u64)),
                _ => None,
            };
            if let Some((lba, n)) = lba {
                if self.ejected || lba + n > self.blocks || n as usize * self.model.block as usize != want {
                    self.sense = if self.ejected { (2, 0x3a, 0) } else { (5, 0x21, 0) };
                    self.phase = Phase::DataOut { lba: None, reject: true, buf: Vec::new(), want, tag };
                    // The data is drained, then the status fails (see `bulk_out`).
                    return;
                }
            }
            self.phase = Phase::DataOut { lba: lba.map(|l| l.0), reject: false, buf: Vec::with_capacity(want.min(MAX_TRANSFER)), want, tag };
            return;
        }
        match self.command_in(cdb) {
            Ok(mut data) => {
                if !to_host {
                    data.clear();
                }
                data.truncate(want);
                let csw = Self::csw(tag, (want - data.len()) as u32, 0);
                self.phase = if data.is_empty() { Phase::Status(csw) } else { Phase::DataIn { data, at: 0, csw } };
            }
            Err(()) => self.phase = Phase::Status(Self::csw(tag, want as u32, 1)),
        }
    }
}

impl Device for IpodDisk {
    fn control(&mut self, setup: [u8; 8], _data: &[u8]) -> Result<Vec<u8>, ()> {
        let (rt, req) = (setup[0], setup[1]);
        let value = u16::from_le_bytes([setup[2], setup[3]]);
        match (rt & 0x60, req) {
            (0x00, 6) => match (value >> 8) as u8 {
                1 => {
                    let mut d = vec![18, 1, 0x00, 0x02, 0, 0, 0, 64];
                    d.extend_from_slice(&0x05acu16.to_le_bytes());
                    d.extend_from_slice(&self.model.product.to_le_bytes());
                    d.extend_from_slice(&0x0001u16.to_le_bytes());
                    d.extend_from_slice(&[1, 2, 3, 1]);
                    Ok(d)
                }
                2 => Ok(self.configuration()),
                3 => self.string(value as u8).ok_or(()),
                6 => Ok(vec![10, 6, 0x00, 0x02, 0, 0, 0, 64, 1, 0]),
                _ => Err(()),
            },
            (0x00, 0) => Ok(vec![0, 0]),
            (0x00, 8) => Ok(vec![1]),
            (0x00, 10) => Ok(vec![0]),
            // CLEAR_FEATURE (a halted endpoint), SET_FEATURE, SET_ADDRESS, SET_CONFIGURATION,
            // SET_INTERFACE.
            (0x00, 1 | 3 | 5 | 9 | 11) => Ok(Vec::new()),
            // GET MAX LUN: one.
            (0x20, 0xfe) => Ok(vec![0]),
            // BULK-ONLY MASS STORAGE RESET.
            (0x20, 0xff) => {
                self.phase = Phase::Command;
                Ok(Vec::new())
            }
            _ => Err(()),
        }
    }

    fn bulk_out(&mut self, _ep: u8, data: &[u8]) -> Result<(), ()> {
        match &mut self.phase {
            Phase::DataOut { lba, reject, buf, want, tag } => {
                let take = data.len().min(*want - buf.len());
                buf.extend_from_slice(&data[..take]);
                if buf.len() < *want {
                    return Ok(());
                }
                let (lba, reject, tag) = (*lba, *reject, *tag);
                let buf = std::mem::take(buf);
                let status = match lba {
                    Some(lba) => {
                        let bs = self.model.block as u64;
                        let r = self.file.seek(SeekFrom::Start(lba * bs)).and_then(|_| self.file.write_all(&buf));
                        match r {
                            Ok(()) => 0,
                            Err(e) => {
                                warn!("USB disk: write at {lba}: {e}");
                                self.sense = (3, 0x0c, 0);
                                1
                            }
                        }
                    }
                    // A rejected WRITE drains its data and fails; anything else is accepted.
                    None if reject => 1,
                    None => 0,
                };
                self.phase = Phase::Status(Self::csw(tag, 0, status));
                Ok(())
            }
            _ if data.len() == 31 && u32::from_le_bytes(data[0..4].try_into().unwrap()) == CBW_SIGNATURE => {
                self.command(data);
                Ok(())
            }
            _ => {
                debug!("USB disk: {} stray bytes on the bulk OUT endpoint", data.len());
                Err(())
            }
        }
    }

    fn bulk_in(&mut self, _ep: u8, len: usize) -> Option<Result<Vec<u8>, ()>> {
        match std::mem::replace(&mut self.phase, Phase::Command) {
            Phase::DataIn { data, at, csw } => {
                let end = (at + len).min(data.len());
                let out = data[at..end].to_vec();
                self.phase = if end < data.len() { Phase::DataIn { data, at: end, csw } } else { Phase::Status(csw) };
                Some(Ok(out))
            }
            Phase::Status(csw) => Some(Ok(csw.to_vec())),
            other => {
                self.phase = other;
                None
            }
        }
    }
}

impl Drop for IpodDisk {
    fn drop(&mut self) {
        let _ = self.file.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: [u8; 8] = [0x00, 0x0a, 0x27, 0x00, 0x6b, 0x22, 0x28, 0xff];

    fn cbw(tag: u32, len: u32, to_host: bool, cdb: &[u8]) -> Vec<u8> {
        let mut c = vec![0u8; 31];
        c[0..4].copy_from_slice(&CBW_SIGNATURE.to_le_bytes());
        c[4..8].copy_from_slice(&tag.to_le_bytes());
        c[8..12].copy_from_slice(&len.to_le_bytes());
        c[12] = if to_host { 0x80 } else { 0 };
        c[14] = cdb.len() as u8;
        c[15..15 + cdb.len()].copy_from_slice(cdb);
        c
    }

    /// Run one command with data for the host and return (data, CSW status).
    fn read(d: &mut IpodDisk, tag: u32, len: u32, cdb: &[u8]) -> (Vec<u8>, u8) {
        d.bulk_out(BULK_OUT, &cbw(tag, len, true, cdb)).unwrap();
        let mut data = Vec::new();
        loop {
            let chunk = d.bulk_in(BULK_IN, 512).unwrap().unwrap();
            if chunk.len() == 13 && chunk[0..4] == CSW_SIGNATURE.to_le_bytes() {
                assert_eq!(u32::from_le_bytes(chunk[4..8].try_into().unwrap()), tag);
                return (data, chunk[12]);
            }
            data.extend_from_slice(&chunk);
        }
    }

    fn inquiry(d: &mut IpodDisk, page: u8) -> Vec<u8> {
        let (r, status) = read(d, 1, 255, &[0x12, 1, page, 0, 255, 0]);
        assert_eq!(status, 0, "page {page:#x}");
        r[4..4 + u16::from_be_bytes([r[2], r[3]]) as usize].to_vec()
    }

    fn disk() -> (IpodDisk, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!("fliwheel-usb-test-{}.img", std::process::id()));
        std::fs::write(&path, vec![0u8; 64 * 4096]).unwrap();
        (IpodDisk::open(&NANO3G, &path, GUID, serial_number(&NANO3G, GUID)).unwrap(), path)
    }

    #[test]
    fn the_whole_sysinfo_extended_comes_back_from_the_vital_product_pages() {
        let (mut d, path) = disk();
        let pages = inquiry(&mut d, 0xc0);
        let mut doc = Vec::new();
        for p in pages {
            doc.extend(inquiry(&mut d, p));
        }
        let doc = String::from_utf8(doc).unwrap();
        assert_eq!(doc, sysinfo_extended(&NANO3G, GUID, &serial_number(&NANO3G, GUID)));
        assert!(doc.trim_end().ends_with("</plist>"));
        assert!(doc.contains("<string>000A27006B2228FF</string>"));
        assert!(doc.contains("<key>UpdaterFamilyID</key>\n<integer>26</integer>"));
        assert!(doc.contains("<key>VisibleBuildID</key>\n<string>1.1.3</string>"));
        assert_eq!(inquiry(&mut d, 0x80), serial_number(&NANO3G, GUID).as_bytes());
        assert!(serial_number(&NANO3G, GUID).ends_with("Y0R"));
        drop(d);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_written_block_reads_back_and_eject_ends_disk_mode() {
        let (mut d, path) = disk();
        let (cap, _) = read(&mut d, 2, 8, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(cap, [0, 0, 0, 63, 0, 0, 0x10, 0]);
        let block: Vec<u8> = (0..4096u32).map(|i| (i * 7) as u8).collect();
        d.bulk_out(BULK_OUT, &cbw(3, 4096, false, &[0x2a, 0, 0, 0, 0, 5, 0, 0, 1, 0])).unwrap();
        for c in block.chunks(512) {
            d.bulk_out(BULK_OUT, c).unwrap();
        }
        assert_eq!(d.bulk_in(BULK_IN, 13).unwrap().unwrap()[12], 0);
        let (back, status) = read(&mut d, 4, 4096, &[0x28, 0, 0, 0, 0, 5, 0, 0, 1, 0]);
        assert_eq!((status, back), (0, block));
        // A read past the end fails with ILLEGAL REQUEST.
        let (_, status) = read(&mut d, 5, 4096, &[0x28, 0, 0, 0, 0, 64, 0, 0, 1, 0]);
        assert_eq!(status, 1);
        let (sense, _) = read(&mut d, 6, 18, &[0x03, 0, 0, 0, 18, 0]);
        assert_eq!((sense[2], sense[12]), (5, 0x21));
        // START STOP UNIT with LOEJ: ejected, and the medium is gone.
        let (_, status) = read(&mut d, 7, 0, &[0x1b, 0, 0, 0, 2, 0]);
        assert_eq!((status, d.ejected), (0, true));
        let (_, status) = read(&mut d, 8, 0, &[0x00, 0, 0, 0, 0, 0]);
        assert_eq!(status, 1);
        drop(d);
        let _ = std::fs::remove_file(path);
    }
}
