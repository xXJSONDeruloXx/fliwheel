//! The S5L8702 SHA-1 engine at 0x38000000.
//!
//! RetailOS 1.1.3 drives it by DMA (0x080717a8, 0x080be32c): it loads the chaining value into
//! 0x20..0x30, points 0x84 at whole 64-byte blocks and 0x8c at their length with 0x80 = 1, and
//! writes CONFIG (+0x00) = 0x0a: bit 1 starts, bit 3 continues from the loaded value, bit 0 reads
//! busy. Each hash register holds one state word byte-swapped, so that its little-endian bytes
//! are the digest's bytes (0x08077728 stores them that way; the IV goes in as 0x01234567).
//! Without DMA the block comes from the sixteen data registers at 0x40..0x7c.

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Sha1 {
    pub reg: Vec<u32>,
}

const IV: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];

pub fn compress(h: &mut [u32; 5], block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
    for (i, wi) in w.iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | (!b & d), 0x5a82_7999),
            20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
            _ => (b ^ c ^ d, 0xca62_c1d6),
        };
        let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = t;
    }
    for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
        *x = x.wrapping_add(y);
    }
}

impl Sha1 {
    pub fn new() -> Self {
        Sha1 { reg: vec![0; 0x40] }
    }

    pub fn read(&self, off: u32) -> u32 {
        self.reg[(off as usize / 4) & 0x3f]
    }

    /// Returns true when this write starts a hash, which the bus then runs with `run`.
    pub fn write(&mut self, off: u32, v: u32) -> bool {
        self.reg[(off as usize / 4) & 0x3f] = v;
        off == 0 && v & 2 != 0
    }

    /// Hash the blocks `peek8` reads from the DMA source (or the data registers).
    pub fn run(&mut self, peek8: &mut dyn FnMut(u32) -> u8) {
        let config = self.reg[0];
        let mut h = if config & 8 != 0 {
            let mut h = [0u32; 5];
            for (i, x) in h.iter_mut().enumerate() {
                *x = self.reg[8 + i].swap_bytes();
            }
            h
        } else {
            IV
        };
        let mut block = [0u8; 64];
        if self.reg[0x80 / 4] & 1 != 0 {
            let (addr, len) = (self.reg[0x84 / 4], self.reg[0x8c / 4]);
            for b in 0..len / 64 {
                for (i, x) in block.iter_mut().enumerate() {
                    *x = peek8(addr.wrapping_add(b * 64 + i as u32));
                }
                compress(&mut h, &block);
            }
        } else {
            for i in 0..16 {
                block[4 * i..4 * i + 4].copy_from_slice(&self.reg[0x40 / 4 + i].to_le_bytes());
            }
            compress(&mut h, &block);
        }
        for (i, x) in h.iter().enumerate() {
            self.reg[8 + i] = x.swap_bytes();
        }
        self.reg[0] &= !3;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn abc() {
        let mut h = super::IV;
        let mut b = [0u8; 64];
        b[..3].copy_from_slice(b"abc");
        b[3] = 0x80;
        b[63] = 24;
        super::compress(&mut h, &b);
        assert_eq!(h, [0xa999_3e36, 0x4706_816a, 0xba3e_2571, 0x7850_c26c, 0x9cd0_d89d]);
    }
}
