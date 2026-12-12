use std::sync::Arc;
use std::vec::Vec;

use byteorder::{ByteOrder, LittleEndian};

use crate::devices::{Device, Probe};
use crate::error::MemResult;
use crate::memory::Memory;

/// Snapshot page size (save states and rewind copy RAM a page at a time).
pub const PAGE_SHIFT: u32 = 14;
pub const PAGE_SIZE: usize = 1 << PAGE_SHIFT;

/// RAM's contents at one moment, as shared pages: two snapshots hold the same
/// `Arc` for a page neither saw written in between, and pages that are all
/// one byte value share one allocation.
#[derive(Clone, Default)]
pub struct RamSnapshot {
    pub len: usize,
    pub pages: Vec<Arc<[u8]>>,
}

impl RamSnapshot {
    /// The pages, deduplicated, for writing out: `(index of each page's data,
    /// distinct page data)`.
    pub fn distinct(&self) -> (Vec<u32>, Vec<Arc<[u8]>>) {
        let mut seen: std::collections::HashMap<*const u8, u32> = std::collections::HashMap::new();
        let mut data = Vec::new();
        let index = self
            .pages
            .iter()
            .map(|p| {
                *seen.entry(p.as_ptr()).or_insert_with(|| {
                    data.push(p.clone());
                    (data.len() - 1) as u32
                })
            })
            .collect();
        (index, data)
    }

    /// The inverse of `distinct`.
    pub fn from_distinct(len: usize, index: &[u32], data: Vec<Vec<u8>>) -> Option<RamSnapshot> {
        let data: Vec<Arc<[u8]>> = data.into_iter().map(Arc::from).collect();
        let pages = index.iter().map(|&i| data.get(i as usize).cloned()).collect::<Option<Vec<_>>>()?;
        if pages.len() != len.div_ceil(PAGE_SIZE) || pages.iter().any(|p| p.len() != PAGE_SIZE) {
            return None;
        }
        Some(RamSnapshot { len, pages })
    }
}

/// Basic RAM device.
pub struct Ram {
    mem: Vec<u8>,
    /// One bit per page written since the last snapshot or restore.
    dirty: Vec<u64>,
    /// The snapshot the memory matched at the last snapshot or restore.
    base: Option<RamSnapshot>,
}

impl std::fmt::Debug for Ram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ram").field("mem", &"[..]").finish()
    }
}

impl Ram {
    /// Allocate some RAM. `size` is the size in bytes.
    pub fn new(size: usize) -> Ram {
        let pages = size.div_ceil(PAGE_SIZE);
        Ram {
            mem: vec![b'-'; size], // non-zero value to make it easier to spot bugs
            dirty: vec![!0u64; pages.div_ceil(64)],
            base: None,
        }
    }

    /// Note a write of `len` bytes at `offset` (already checked against the
    /// memory's size by the write itself).
    #[inline(always)]
    fn mark(&mut self, offset: usize, len: usize) {
        let p = offset >> PAGE_SHIFT;
        debug_assert!(p >> 6 < self.dirty.len());
        // SAFETY: `offset` is inside `mem` (the write just done would have
        // panicked otherwise), and `dirty` has a bit for every page of it.
        unsafe { *self.dirty.get_unchecked_mut(p >> 6) |= 1 << (p & 63) };
        if (offset & (PAGE_SIZE - 1)) + len > PAGE_SIZE {
            self.mark_span(offset, len);
        }
    }

    #[cold]
    fn mark_span(&mut self, offset: usize, len: usize) {
        for p in (offset >> PAGE_SHIFT)..=((offset + len - 1) >> PAGE_SHIFT) {
            self.dirty[p >> 6] |= 1 << (p & 63);
        }
    }

    fn page_dirty(&self, p: usize) -> bool {
        self.dirty[p >> 6] & (1 << (p & 63)) != 0
    }

    pub fn len(&self) -> usize {
        self.mem.len()
    }

    pub fn bulk_write(&mut self, offset: u32, data: &[u8]) {
        let offset = offset as usize;
        if data.is_empty() {
            return;
        }
        self.mem[offset..offset + data.len()].copy_from_slice(data);
        self.mark(offset, data.len());
    }

    pub fn bulk_read(&self, offset: u32, data: &mut [u8]) {
        let offset = offset as usize;
        data.copy_from_slice(&self.mem[offset..offset + data.len()]);
    }

    fn page_bytes(&self, p: usize) -> [u8; PAGE_SIZE] {
        let mut b = [0u8; PAGE_SIZE];
        let start = p * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(self.mem.len());
        b[..end - start].copy_from_slice(&self.mem[start..end]);
        b
    }

    /// The memory now. Copies only the pages written since the last snapshot
    /// or restore; the rest are shared with that one.
    pub fn snapshot(&mut self) -> RamSnapshot {
        let n = self.mem.len().div_ceil(PAGE_SIZE);
        // Pages of one repeated byte (untouched RAM) share an allocation.
        let mut fills: [Option<Arc<[u8]>>; 256] = std::array::from_fn(|_| None);
        let mut pages = Vec::with_capacity(n);
        for p in 0..n {
            let shared = match &self.base {
                Some(b) if !self.page_dirty(p) => Some(b.pages[p].clone()),
                _ => None,
            };
            let page = match shared {
                Some(page) => page,
                None => {
                    let bytes = self.page_bytes(p);
                    let first = bytes[0];
                    if bytes.iter().all(|&x| x == first) {
                        fills[first as usize].get_or_insert_with(|| Arc::from(&bytes[..])).clone()
                    } else {
                        Arc::from(&bytes[..])
                    }
                }
            };
            pages.push(page);
        }
        self.dirty.iter_mut().for_each(|w| *w = 0);
        let snap = RamSnapshot { len: self.mem.len(), pages };
        self.base = Some(snap.clone());
        snap
    }

    /// Put the memory back as `snap` had it. Copies only the pages that
    /// differ from the last snapshot or restore.
    pub fn restore(&mut self, snap: &RamSnapshot) -> bool {
        if snap.len != self.mem.len() {
            return false;
        }
        for (p, page) in snap.pages.iter().enumerate() {
            let same = !self.page_dirty(p)
                && self.base.as_ref().is_some_and(|b| Arc::ptr_eq(&b.pages[p], page));
            if !same {
                let start = p * PAGE_SIZE;
                let end = (start + PAGE_SIZE).min(self.mem.len());
                self.mem[start..end].copy_from_slice(&page[..end - start]);
            }
        }
        self.dirty.iter_mut().for_each(|w| *w = 0);
        self.base = Some(snap.clone());
        true
    }
}

impl Device for Ram {
    fn kind(&self) -> &'static str {
        "Ram"
    }

    fn probe(&self, offset: u32) -> Probe {
        if (offset as usize) < self.mem.len() {
            Probe::Register("<data>")
        } else {
            Probe::Unmapped
        }
    }
}

impl Memory for Ram {
    #[inline]
    fn r8(&mut self, offset: u32) -> MemResult<u8> {
        let offset = offset as usize;
        let val = self.mem[offset];
        Ok(val)
    }

    #[inline]
    fn r16(&mut self, offset: u32) -> MemResult<u16> {
        let offset = offset as usize;
        let val = LittleEndian::read_u16(&self.mem[offset..]);
        Ok(val)
    }

    #[inline]
    fn r32(&mut self, offset: u32) -> MemResult<u32> {
        let offset = offset as usize;
        let val = LittleEndian::read_u32(&self.mem[offset..]);
        Ok(val)
    }

    #[inline]
    fn w8(&mut self, offset: u32, val: u8) -> MemResult<()> {
        let offset = offset as usize;
        self.mem[offset] = val;
        self.mark(offset, 1);
        Ok(())
    }

    #[inline]
    fn w16(&mut self, offset: u32, val: u16) -> MemResult<()> {
        let offset = offset as usize;
        LittleEndian::write_u16(&mut self.mem[offset..], val);
        self.mark(offset, 2);
        Ok(())
    }

    #[inline]
    fn w32(&mut self, offset: u32, val: u32) -> MemResult<()> {
        let offset = offset as usize;
        LittleEndian::write_u32(&mut self.mem[offset..], val);
        self.mark(offset, 4);
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn snapshots_share_untouched_pages_and_restore_exactly() {
        let mut ram = Ram::new(PAGE_SIZE * 5 + 100);
        ram.w32(10, 0x1234_5678).unwrap();
        let a = ram.snapshot();
        // The four untouched whole pages are one fill page.
        assert!(Arc::ptr_eq(&a.pages[1], &a.pages[2]));
        ram.w16(PAGE_SIZE as u32 * 2 + 7, 0xbeef).unwrap();
        ram.bulk_write(PAGE_SIZE as u32 * 5 + 90, &[9; 10]);
        let b = ram.snapshot();
        assert!(Arc::ptr_eq(&a.pages[0], &b.pages[0]));
        assert!(!Arc::ptr_eq(&a.pages[2], &b.pages[2]));
        ram.w8(3, 7).unwrap();
        assert!(ram.restore(&a));
        assert_eq!(ram.r32(10).unwrap(), 0x1234_5678);
        assert_eq!(ram.r8(3).unwrap(), b'-');
        assert_eq!(ram.r16(PAGE_SIZE as u32 * 2 + 7).unwrap(), 0x2d2d);
        assert_eq!(ram.r8(PAGE_SIZE as u32 * 5 + 99).unwrap(), b'-');
        assert!(ram.restore(&b));
        assert_eq!(ram.r16(PAGE_SIZE as u32 * 2 + 7).unwrap(), 0xbeef);
        assert_eq!(ram.r8(PAGE_SIZE as u32 * 5 + 99).unwrap(), 9);
        let (index, data) = b.distinct();
        let c = RamSnapshot::from_distinct(b.len, &index, data.iter().map(|d| d.to_vec()).collect()).unwrap();
        assert!(ram.restore(&c));
        assert_eq!(ram.r16(PAGE_SIZE as u32 * 2 + 7).unwrap(), 0xbeef);
    }
}
