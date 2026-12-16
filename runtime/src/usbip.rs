//! A USB/IP server (protocol 1.1.1), so a computer can attach an emulated device as if it were
//! plugged in: Linux with `usbip attach`, Windows with usbip-win2. See
//! <https://docs.kernel.org/usb/usbip_protocol.html>.
//!
//! One connection lists the exported devices or imports one; an imported device then takes
//! URBs on that connection until the host detaches or the socket closes. Everything is
//! big-endian. A device answers transfers synchronously: an IN transfer it cannot answer yet
//! (a bulk read submitted before the command it belongs to) waits and is retried after every
//! OUT transfer, in submission order.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

const VERSION: u16 = 0x0111;
const OP_REQ_DEVLIST: u16 = 0x8005;
const OP_REP_DEVLIST: u16 = 0x0005;
const OP_REQ_IMPORT: u16 = 0x8003;
const OP_REP_IMPORT: u16 = 0x0003;
const CMD_SUBMIT: u32 = 1;
const CMD_UNLINK: u32 = 2;
const RET_SUBMIT: u32 = 3;
const RET_UNLINK: u32 = 4;
const DIR_IN: u32 = 1;
/// `-EPIPE`: the endpoint stalled.
pub const EPIPE: i32 = -32;
/// `-ECONNRESET`: the URB was unlinked before it completed.
const ECONNRESET: i32 = -104;
/// USB 2.0 high speed in the kernel's `enum usb_device_speed`.
pub const SPEED_HIGH: u32 = 3;

/// What a device reports before it is imported.
#[derive(Clone)]
pub struct Info {
    pub busid: String,
    pub speed: u32,
    pub vendor: u16,
    pub product: u16,
    pub bcd_device: u16,
    pub class: (u8, u8, u8),
    pub configuration: u8,
    pub configurations: u8,
    /// Class, subclass and protocol of each interface.
    pub interfaces: Vec<(u8, u8, u8)>,
}

/// A device on the far side of the cable.
pub trait Device: Send {
    /// A control transfer on endpoint 0: the reply's data, or `Err(())` to stall.
    fn control(&mut self, setup: [u8; 8], data: &[u8]) -> Result<Vec<u8>, ()>;
    /// Data the host sent to OUT endpoint `ep`.
    fn bulk_out(&mut self, ep: u8, data: &[u8]) -> Result<(), ()>;
    /// Up to `len` bytes for the host from IN endpoint `ep`: `None` while there is nothing yet.
    fn bulk_in(&mut self, ep: u8, len: usize) -> Option<Result<Vec<u8>, ()>>;
}

/// The devices a server exports, asked afresh for every request.
pub trait Exports: Send + Sync {
    fn list(&self) -> Vec<Info>;
    /// Hand the device with this bus id to a host for as long as it holds it: `None` if it is
    /// gone or taken. Dropping the device gives it back.
    fn import(&self, busid: &str) -> Option<(Info, Box<dyn Device>)>;
}

/// Serve `exports` on `addr` (one thread per connection) until the process ends.
pub fn serve(addr: &str, exports: Arc<dyn Exports>) -> io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    info!("USB/IP: listening on {addr}");
    thread::Builder::new().name("usbip".into()).spawn(move || {
        for conn in listener.incoming() {
            let Ok(conn) = conn else { continue };
            let exports = exports.clone();
            let _ = thread::Builder::new().name("usbip-conn".into()).spawn(move || {
                let peer = conn.peer_addr().map(|a| a.to_string()).unwrap_or_default();
                if let Err(e) = session(conn, &*exports) {
                    if e.kind() != io::ErrorKind::UnexpectedEof {
                        info!("USB/IP: {peer}: {e}");
                    }
                }
            });
        }
    })?;
    Ok(())
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes(b[o..o + 4].try_into().unwrap())
}

/// The 312-byte `usbip_usb_device` record.
fn device_record(d: &Info) -> Vec<u8> {
    let mut r = vec![0u8; 312];
    let path = format!("/sys/devices/fliwheel/{}", d.busid);
    r[..path.len().min(255)].copy_from_slice(&path.as_bytes()[..path.len().min(255)]);
    r[256..256 + d.busid.len().min(31)].copy_from_slice(&d.busid.as_bytes()[..d.busid.len().min(31)]);
    let (bus, dev) = d.busid.split_once('-').map_or((1, 1), |(b, p)| (b.parse().unwrap_or(1), p.parse().unwrap_or(1)));
    r[288..292].copy_from_slice(&(bus as u32).to_be_bytes());
    r[292..296].copy_from_slice(&(dev as u32).to_be_bytes());
    r[296..300].copy_from_slice(&d.speed.to_be_bytes());
    r[300..302].copy_from_slice(&d.vendor.to_be_bytes());
    r[302..304].copy_from_slice(&d.product.to_be_bytes());
    r[304..306].copy_from_slice(&d.bcd_device.to_be_bytes());
    r[306] = d.class.0;
    r[307] = d.class.1;
    r[308] = d.class.2;
    r[309] = d.configuration;
    r[310] = d.configurations;
    r[311] = d.interfaces.len() as u8;
    r
}

fn op_header(code: u16, status: u32) -> Vec<u8> {
    let mut h = Vec::with_capacity(8);
    h.extend_from_slice(&VERSION.to_be_bytes());
    h.extend_from_slice(&code.to_be_bytes());
    h.extend_from_slice(&status.to_be_bytes());
    h
}

fn session(mut conn: TcpStream, exports: &dyn Exports) -> io::Result<()> {
    conn.set_nodelay(true)?;
    let mut h = [0u8; 8];
    conn.read_exact(&mut h)?;
    match u16_at(&h, 2) {
        OP_REQ_DEVLIST => {
            let list = exports.list();
            let mut out = op_header(OP_REP_DEVLIST, 0);
            out.extend_from_slice(&(list.len() as u32).to_be_bytes());
            for d in &list {
                out.extend_from_slice(&device_record(d));
                for &(c, s, p) in &d.interfaces {
                    out.extend_from_slice(&[c, s, p, 0]);
                }
            }
            conn.write_all(&out)
        }
        OP_REQ_IMPORT => {
            let mut busid = [0u8; 32];
            conn.read_exact(&mut busid)?;
            let busid = String::from_utf8_lossy(&busid).trim_end_matches('\0').to_string();
            let Some((info, dev)) = exports.import(&busid) else {
                info!("USB/IP: {busid} is not available");
                return conn.write_all(&op_header(OP_REP_IMPORT, 1));
            };
            let mut out = op_header(OP_REP_IMPORT, 0);
            out.extend_from_slice(&device_record(&info));
            conn.write_all(&out)?;
            info!("USB/IP: {busid} attached by {}", conn.peer_addr().map(|a| a.to_string()).unwrap_or_default());
            let r = urbs(conn, dev);
            info!("USB/IP: {busid} detached");
            r
        }
        op => Err(io::Error::new(io::ErrorKind::InvalidData, format!("unknown request {op:#06x}"))),
    }
}

/// A bulk IN transfer waiting for its data.
struct Pending {
    seqnum: u32,
    ep: u8,
    len: usize,
}

fn ret_submit(seqnum: u32, status: i32, data: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; 48];
    r[0..4].copy_from_slice(&RET_SUBMIT.to_be_bytes());
    r[4..8].copy_from_slice(&seqnum.to_be_bytes());
    r[20..24].copy_from_slice(&status.to_be_bytes());
    r[24..28].copy_from_slice(&(data.len() as u32).to_be_bytes());
    r.extend_from_slice(data);
    r
}

fn urbs(conn: TcpStream, mut dev: Box<dyn Device>) -> io::Result<()> {
    let mut rd = io::BufReader::with_capacity(1 << 20, conn.try_clone()?);
    let mut wr = io::BufWriter::with_capacity(1 << 20, conn);
    let mut pending: VecDeque<Pending> = VecDeque::new();
    let mut h = [0u8; 48];
    loop {
        // Answer what is ready before blocking for the next request.
        wr.flush()?;
        rd.read_exact(&mut h)?;
        let (cmd, seqnum, dir, ep) = (u32_at(&h, 0), u32_at(&h, 4), u32_at(&h, 12), u32_at(&h, 16) as u8);
        match cmd {
            CMD_SUBMIT => {
                let len = u32_at(&h, 24) as usize;
                let packets = u32_at(&h, 32);
                let setup: [u8; 8] = h[40..48].try_into().unwrap();
                let mut data = Vec::new();
                if dir != DIR_IN {
                    data.resize(len, 0);
                    rd.read_exact(&mut data)?;
                }
                if packets != 0 && packets != u32::MAX {
                    // Isochronous descriptors: no device here uses them.
                    let mut skip = vec![0u8; packets as usize * 16];
                    rd.read_exact(&mut skip)?;
                    wr.write_all(&ret_submit(seqnum, EPIPE, &[]))?;
                    continue;
                }
                if ep == 0 {
                    let (status, out) = match dev.control(setup, &data) {
                        Ok(mut out) => {
                            out.truncate(len);
                            (0, out)
                        }
                        Err(()) => (EPIPE, Vec::new()),
                    };
                    let out = if dir == DIR_IN { out } else { Vec::new() };
                    let mut r = ret_submit(seqnum, status, &out);
                    if dir != DIR_IN && status == 0 {
                        r[24..28].copy_from_slice(&(len as u32).to_be_bytes());
                    }
                    wr.write_all(&r)?;
                } else if dir == DIR_IN {
                    pending.push_back(Pending { seqnum, ep, len });
                } else {
                    let status = if dev.bulk_out(ep, &data).is_ok() { 0 } else { EPIPE };
                    let mut r = ret_submit(seqnum, status, &[]);
                    r[24..28].copy_from_slice(&(if status == 0 { len } else { 0 } as u32).to_be_bytes());
                    wr.write_all(&r)?;
                }
                // Serve waiting reads in order; stop at the first that has nothing yet.
                while let Some(p) = pending.front() {
                    match dev.bulk_in(p.ep, p.len) {
                        None => break,
                        Some(res) => {
                            let p = pending.pop_front().unwrap();
                            match res {
                                Ok(d) => wr.write_all(&ret_submit(p.seqnum, 0, &d))?,
                                Err(()) => wr.write_all(&ret_submit(p.seqnum, EPIPE, &[]))?,
                            }
                        }
                    }
                }
            }
            CMD_UNLINK => {
                let victim = u32_at(&h, 20);
                let before = pending.len();
                pending.retain(|p| p.seqnum != victim);
                let status = if pending.len() < before { ECONNRESET } else { 0 };
                let mut r = vec![0u8; 48];
                r[0..4].copy_from_slice(&RET_UNLINK.to_be_bytes());
                r[4..8].copy_from_slice(&seqnum.to_be_bytes());
                r[20..24].copy_from_slice(&status.to_be_bytes());
                wr.write_all(&r)?;
            }
            c => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("unknown command {c}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;

    impl Device for Echo {
        fn control(&mut self, setup: [u8; 8], _data: &[u8]) -> Result<Vec<u8>, ()> {
            Ok(setup.to_vec())
        }
        fn bulk_out(&mut self, _ep: u8, _data: &[u8]) -> Result<(), ()> {
            Ok(())
        }
        fn bulk_in(&mut self, _ep: u8, _len: usize) -> Option<Result<Vec<u8>, ()>> {
            None
        }
    }

    struct One;

    fn info() -> Info {
        Info {
            busid: "1-1".into(),
            speed: SPEED_HIGH,
            vendor: 0x05ac,
            product: 0x1262,
            bcd_device: 1,
            class: (0, 0, 0),
            configuration: 1,
            configurations: 1,
            interfaces: vec![(8, 6, 0x50)],
        }
    }

    impl Exports for One {
        fn list(&self) -> Vec<Info> {
            vec![info()]
        }
        fn import(&self, busid: &str) -> Option<(Info, Box<dyn Device>)> {
            (busid == "1-1").then(|| (info(), Box::new(Echo) as Box<dyn Device>))
        }
    }

    fn server() -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        drop(l);
        serve(&addr, Arc::new(One)).unwrap();
        addr
    }

    #[test]
    fn a_host_lists_the_exported_device() {
        let mut c = TcpStream::connect(server()).unwrap();
        c.write_all(&op_header(OP_REQ_DEVLIST, 0)).unwrap();
        let mut r = vec![0u8; 8 + 4 + 312 + 4];
        c.read_exact(&mut r).unwrap();
        assert_eq!(&r[..8], &op_header(OP_REP_DEVLIST, 0)[..]);
        assert_eq!(u32_at(&r, 8), 1);
        assert_eq!(&r[12 + 256..12 + 259], b"1-1");
        assert_eq!(u16_at(&r, 12 + 300), 0x05ac);
        assert_eq!(&r[12 + 312..], &[8, 6, 0x50, 0]);
    }

    #[test]
    fn an_imported_device_answers_control_and_unlinks_a_waiting_read() {
        let mut c = TcpStream::connect(server()).unwrap();
        let mut req = op_header(OP_REQ_IMPORT, 0);
        let mut busid = [0u8; 32];
        busid[..3].copy_from_slice(b"1-1");
        req.extend_from_slice(&busid);
        c.write_all(&req).unwrap();
        let mut r = vec![0u8; 8 + 312];
        c.read_exact(&mut r).unwrap();
        assert_eq!(u32_at(&r, 4), 0);
        // GET_DESCRIPTOR on endpoint 0, then a bulk read with nothing to read, then its unlink.
        let submit = |seq: u32, dir: u32, ep: u32, len: u32, setup: [u8; 8]| {
            let mut h = vec![0u8; 48];
            h[0..4].copy_from_slice(&CMD_SUBMIT.to_be_bytes());
            h[4..8].copy_from_slice(&seq.to_be_bytes());
            h[12..16].copy_from_slice(&dir.to_be_bytes());
            h[16..20].copy_from_slice(&ep.to_be_bytes());
            h[24..28].copy_from_slice(&len.to_be_bytes());
            h[40..48].copy_from_slice(&setup);
            h
        };
        c.write_all(&submit(1, DIR_IN, 0, 8, [0x80, 6, 0, 1, 0, 0, 8, 0])).unwrap();
        let mut r = vec![0u8; 48 + 8];
        c.read_exact(&mut r).unwrap();
        assert_eq!((u32_at(&r, 0), u32_at(&r, 4), u32_at(&r, 20), u32_at(&r, 24)), (RET_SUBMIT, 1, 0, 8));
        assert_eq!(&r[48..], &[0x80, 6, 0, 1, 0, 0, 8, 0]);
        c.write_all(&submit(2, DIR_IN, 1, 512, [0; 8])).unwrap();
        let mut unlink = vec![0u8; 48];
        unlink[0..4].copy_from_slice(&CMD_UNLINK.to_be_bytes());
        unlink[4..8].copy_from_slice(&3u32.to_be_bytes());
        unlink[20..24].copy_from_slice(&2u32.to_be_bytes());
        c.write_all(&unlink).unwrap();
        let mut r = vec![0u8; 48];
        c.read_exact(&mut r).unwrap();
        assert_eq!((u32_at(&r, 0), u32_at(&r, 4), u32_at(&r, 20) as i32), (RET_UNLINK, 3, ECONNRESET));
    }
}
