//! Build a nano 3G disk image (the same layout as `tools/mkdisk.py`).
//!
//! The nano's FTL serves 2048-byte pages, but RetailOS addresses the disk in 4096-byte blocks.
//! Block 0 is an MBR whose fields count 4096-byte blocks; partition 1 (type 0x00) holds the
//! firmware partition exactly as iTunes writes it (the IPSW's `Firmware-26.9.1.3`), partition 2
//! (type 0x0b) a FAT32 volume with 4096-byte sectors for the user's data.

use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

/// The block the partition table and the data volume count in.
pub const BLOCK: usize = 4096;
const BS: usize = BLOCK;

fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// The metadata of a freshly formatted FAT32 volume of `nsec` 4096-byte sectors (reserved area,
/// both FATs and the root directory cluster); the rest of the volume is zero.
fn fat32(nsec: u32, hidden: u32, serial: u32) -> Vec<u8> {
    const LABEL: &[u8; 11] = b"IPOD       ";
    let (rsvd, nfats, spc) = (32u32, 2u32, 1u32);
    let mut fatsz = 1u32;
    let clusters = loop {
        let clusters = (nsec - rsvd - nfats * fatsz) / spc;
        let need = ((clusters + 2) * 4).div_ceil(BS as u32);
        if need <= fatsz {
            break clusters;
        }
        fatsz = need;
    };
    let mut bs = vec![0u8; BS];
    bs[0..3].copy_from_slice(&[0xeb, 0x58, 0x90]);
    bs[3..11].copy_from_slice(b"MSWIN4.1");
    put16(&mut bs, 0x0b, BS as u16);
    bs[0x0d] = spc as u8;
    put16(&mut bs, 0x0e, rsvd as u16);
    bs[0x10] = nfats as u8;
    bs[0x15] = 0xf8;
    put16(&mut bs, 0x18, 63);
    put16(&mut bs, 0x1a, 255);
    put32(&mut bs, 0x1c, hidden);
    put32(&mut bs, 0x20, nsec);
    put32(&mut bs, 0x24, fatsz);
    put32(&mut bs, 0x2c, 2);
    put16(&mut bs, 0x30, 1);
    put16(&mut bs, 0x32, 6);
    // RetailOS's volume classifier looks for "FAT" at +0x34 or +0x2b of the boot sector rather
    // than at +0x52 (as on the classic 6G); +0x34 is reserved space that real FAT drivers ignore.
    bs[0x34..0x37].copy_from_slice(b"FAT");
    bs[0x40] = 0x80;
    bs[0x42] = 0x29;
    put32(&mut bs, 0x43, serial);
    bs[0x47..0x52].copy_from_slice(LABEL);
    bs[0x52..0x5a].copy_from_slice(b"FAT32   ");
    bs[0x1fe..0x200].copy_from_slice(&[0x55, 0xaa]);
    bs[BS - 2..].copy_from_slice(&[0x55, 0xaa]);
    let mut fsi = vec![0u8; BS];
    fsi[0..4].copy_from_slice(b"RRaA");
    fsi[0x1e4..0x1e8].copy_from_slice(b"rrAa");
    put32(&mut fsi, 0x1e8, clusters - 1);
    put32(&mut fsi, 0x1ec, 3);
    fsi[0x1fc..0x200].copy_from_slice(&[0, 0, 0x55, 0xaa]);
    let mut meta = vec![0u8; (rsvd + nfats * fatsz + spc) as usize * BS];
    for base in [0usize, 6] {
        meta[base * BS..(base + 1) * BS].copy_from_slice(&bs);
        meta[(base + 1) * BS..(base + 2) * BS].copy_from_slice(&fsi);
    }
    for f in 0..nfats {
        let o = (rsvd + f * fatsz) as usize * BS;
        put32(&mut meta, o, 0x0fff_fff8);
        put32(&mut meta, o + 4, 0x0fff_ffff);
        put32(&mut meta, o + 8, 0x0fff_ffff);
    }
    let root = (rsvd + nfats * fatsz) as usize * BS;
    meta[root..root + 11].copy_from_slice(LABEL);
    meta[root + 11] = 0x08;
    meta
}

/// Write the disk to `out` (created or truncated; it is mostly holes, so make it sparse first
/// where the file system needs telling): the firmware partition `fw`, then `data_mb` MB of FAT32.
pub fn build(out: &Path, fw: &[u8], data_mb: u32, serial: u32) -> std::io::Result<()> {
    let fw_start = 2u32;
    let fw_blocks = fw.len().div_ceil(BS) as u32;
    let fat_start = fw_start + fw_blocks;
    let fat_blocks = (data_mb as usize * 1024 * 1024 / BS) as u32;
    let mut mbr = vec![0u8; BS];
    for (i, (t, lba, cnt)) in [(0x00u8, fw_start, fw_blocks), (0x0b, fat_start, fat_blocks)].into_iter().enumerate() {
        let o = 0x1be + 16 * i;
        mbr[o + 4] = t;
        put32(&mut mbr, o + 8, lba);
        put32(&mut mbr, o + 12, cnt);
    }
    mbr[0x1fe..0x200].copy_from_slice(&[0x55, 0xaa]);
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(out)?;
    f.write_all(&mbr)?;
    f.seek(SeekFrom::Start(fw_start as u64 * BS as u64))?;
    f.write_all(fw)?;
    f.seek(SeekFrom::Start(fat_start as u64 * BS as u64))?;
    f.write_all(&fat32(fat_blocks, fat_start, serial))?;
    f.set_len((fat_start + fat_blocks) as u64 * BS as u64)?;
    f.sync_all()
}

/// The FireWire GUID of the player whose disk is `drive`: Apple's prefix `000A2700`, then the data
/// volume's serial, which [`build`] picks once. A player keeps its GUID for as long as its disk,
/// as a real one does until it is restored, so the game keys iTunes or iOpenPod bound to it last.
pub fn guid(drive: &Path) -> std::io::Result<[u8; 8]> {
    use std::io::Read;
    let mut f = std::fs::File::open(drive)?;
    let mut mbr = [0u8; 0x200];
    f.read_exact(&mut mbr)?;
    let start = u32::from_le_bytes(mbr[0x1ce + 8..0x1ce + 12].try_into().unwrap());
    let mut bs = [0u8; 0x200];
    f.seek(SeekFrom::Start(start as u64 * BS as u64))?;
    f.read_exact(&mut bs)?;
    let serial = u32::from_le_bytes(bs[0x43..0x47].try_into().unwrap());
    let mut g = [0x00, 0x0a, 0x27, 0x00, 0, 0, 0, 0];
    g[4..].copy_from_slice(&serial.to_be_bytes());
    Ok(g)
}
