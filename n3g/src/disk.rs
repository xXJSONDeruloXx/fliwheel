//! The nano's disk, served at the FTL boundary.
//!
//! RetailOS reaches its NAND through one dispatcher, `ANDCall(op, args)` at 0x08017ff8, which the
//! block driver (ops table at 0x089e0494) calls with a function number and a pointer to its
//! packed arguments. Everything below it -- Whimory's FTL and VFL, the FMISS flash programs, the
//! AES of the user area -- only turns logical sectors into flash pages. The machine answers the
//! dispatcher itself and keeps the logical sectors in a host disk image: 2048-byte sectors, the
//! nano's NAND page size and the block size its driver reports.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

pub const SECTOR: usize = 2048;

pub struct Disk {
    file: File,
    pub sectors: u32,
    pub reads: u64,
    pub writes: u64,
}

impl Disk {
    pub fn open(path: impl AsRef<std::path::Path>) -> std::io::Result<Disk> {
        let file = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
        let len = file.metadata()?.len();
        Ok(Disk { file, sectors: (len / SECTOR as u64) as u32, reads: 0, writes: 0 })
    }

    pub fn read(&mut self, lba: u32, buf: &mut [u8]) -> bool {
        let n = (buf.len() / SECTOR) as u32;
        if lba.checked_add(n).map_or(true, |e| e > self.sectors) {
            return false;
        }
        self.reads += n as u64;
        self.file.seek(SeekFrom::Start(lba as u64 * SECTOR as u64)).is_ok() && self.file.read_exact(buf).is_ok()
    }

    pub fn write(&mut self, lba: u32, buf: &[u8]) -> bool {
        let n = (buf.len() / SECTOR) as u32;
        if lba.checked_add(n).map_or(true, |e| e > self.sectors) {
            return false;
        }
        self.writes += n as u64;
        self.file.seek(SeekFrom::Start(lba as u64 * SECTOR as u64)).is_ok() && self.file.write_all(buf).is_ok()
    }
}
