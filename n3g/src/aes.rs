//! The S5L8702 AES engine at 0x38C00000.
//!
//! RetailOS 1.1.3 decrypts a game's executable with it (0x08017d50): AESTYPE (+0x6c) = 0 selects
//! the key it wrote itself, the 128-bit key in the last four of the eight key words (+0x4c..+0x68)
//! and the IV in +0x74..+0x80, both as big-endian words; the job runs from INADDR (+0x28) to
//! OUTADDR (+0x20), OUTSIZE (+0x18) bytes, in CBC; KEYLEN (+0x14) = 0x0e decrypts a 128-bit key
//! (bit 0 encrypts, bits 1-2 give the key size); STATUS (+0x0c) = 7 clears and GO (+0x04) = 1
//! starts. Worked out from one captured job, which decrypts to an `eapp` header. A job keyed by
//! the chip's own GID or UID key (AESTYPE != 0) cannot be reproduced and is left undone.

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Aes {
    pub reg: Vec<u32>,
}

struct Tables {
    sbox: [u8; 256],
    inv: [u8; 256],
}

fn xtime(x: u8) -> u8 {
    (x << 1) ^ if x & 0x80 != 0 { 0x1b } else { 0 }
}

fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0;
    while b != 0 {
        if b & 1 != 0 {
            p ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    p
}

fn tables() -> Tables {
    let mut sbox = [0u8; 256];
    let mut inv = [0u8; 256];
    for i in 0..256usize {
        // Multiplicative inverse, then the affine transform.
        let x = if i == 0 { 0 } else { (1..=255u8).find(|&y| mul(i as u8, y) == 1).unwrap() };
        let s = x ^ x.rotate_left(1) ^ x.rotate_left(2) ^ x.rotate_left(3) ^ x.rotate_left(4) ^ 0x63;
        sbox[i] = s;
        inv[s as usize] = i as u8;
    }
    Tables { sbox, inv }
}

fn expand(key: &[u8], sbox: &[u8; 256]) -> Vec<[u8; 16]> {
    let nk = key.len() / 4;
    let nr = nk + 6;
    let mut w: Vec<[u8; 4]> = key.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    let mut rcon = 1u8;
    for i in nk..4 * (nr + 1) {
        let mut t = w[i - 1];
        if i % nk == 0 {
            t = [sbox[t[1] as usize] ^ rcon, sbox[t[2] as usize], sbox[t[3] as usize], sbox[t[0] as usize]];
            rcon = xtime(rcon);
        } else if nk > 6 && i % nk == 4 {
            t = t.map(|b| sbox[b as usize]);
        }
        let p = w[i - nk];
        w.push([p[0] ^ t[0], p[1] ^ t[1], p[2] ^ t[2], p[3] ^ t[3]]);
    }
    w.chunks(4)
        .map(|c| {
            let mut k = [0u8; 16];
            for (j, x) in c.iter().enumerate() {
                k[4 * j..4 * j + 4].copy_from_slice(x);
            }
            k
        })
        .collect()
}

fn encrypt_block(b: &mut [u8; 16], rk: &[[u8; 16]], t: &Tables) {
    let nr = rk.len() - 1;
    for i in 0..16 {
        b[i] ^= rk[0][i];
    }
    for r in 1..=nr {
        let mut s = [0u8; 16];
        for c in 0..4 {
            for row in 0..4 {
                s[4 * c + row] = t.sbox[b[4 * ((c + row) % 4) + row] as usize];
            }
        }
        if r != nr {
            for c in 0..4 {
                let a = [s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]];
                s[4 * c] = xtime(a[0]) ^ mul(a[1], 3) ^ a[2] ^ a[3];
                s[4 * c + 1] = a[0] ^ xtime(a[1]) ^ mul(a[2], 3) ^ a[3];
                s[4 * c + 2] = a[0] ^ a[1] ^ xtime(a[2]) ^ mul(a[3], 3);
                s[4 * c + 3] = mul(a[0], 3) ^ a[1] ^ a[2] ^ xtime(a[3]);
            }
        }
        for i in 0..16 {
            b[i] = s[i] ^ rk[r][i];
        }
    }
}

fn decrypt_block(b: &mut [u8; 16], rk: &[[u8; 16]], t: &Tables) {
    let nr = rk.len() - 1;
    for i in 0..16 {
        b[i] ^= rk[nr][i];
    }
    for r in (0..nr).rev() {
        let mut s = [0u8; 16];
        for c in 0..4 {
            for row in 0..4 {
                s[4 * ((c + row) % 4) + row] = t.inv[b[4 * c + row] as usize];
            }
        }
        for i in 0..16 {
            s[i] ^= rk[r][i];
        }
        if r != 0 {
            for c in 0..4 {
                let a = [s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]];
                s[4 * c] = mul(a[0], 14) ^ mul(a[1], 11) ^ mul(a[2], 13) ^ mul(a[3], 9);
                s[4 * c + 1] = mul(a[0], 9) ^ mul(a[1], 14) ^ mul(a[2], 11) ^ mul(a[3], 13);
                s[4 * c + 2] = mul(a[0], 13) ^ mul(a[1], 9) ^ mul(a[2], 14) ^ mul(a[3], 11);
                s[4 * c + 3] = mul(a[0], 11) ^ mul(a[1], 13) ^ mul(a[2], 9) ^ mul(a[3], 14);
            }
        }
        *b = s;
    }
}

/// AES-CBC over `data` in place.
pub fn cbc(key: &[u8], iv: [u8; 16], data: &mut [u8], encrypt: bool) {
    let t = tables();
    let rk = expand(key, &t.sbox);
    let mut chain = iv;
    for blk in data.chunks_exact_mut(16) {
        let mut b = [0u8; 16];
        b.copy_from_slice(blk);
        if encrypt {
            for i in 0..16 {
                b[i] ^= chain[i];
            }
            encrypt_block(&mut b, &rk, &t);
            chain = b;
        } else {
            let c = b;
            decrypt_block(&mut b, &rk, &t);
            for i in 0..16 {
                b[i] ^= chain[i];
            }
            chain = c;
        }
        blk.copy_from_slice(&b);
    }
}

impl Aes {
    pub fn new() -> Self {
        Aes { reg: vec![0; 0x40] }
    }

    pub fn read(&self, off: u32) -> u32 {
        self.reg[(off as usize / 4) & 0x3f]
    }

    /// Returns true when this write starts a job, which the bus then runs with `run`.
    pub fn write(&mut self, off: u32, v: u32) -> bool {
        match off {
            0x0c => self.reg[3] &= !v,
            _ => self.reg[(off as usize / 4) & 0x3f] = v,
        }
        off == 0x04 && v & 1 != 0
    }

    /// Run the job; returns where its output goes and the output.
    pub fn run(&mut self, peek8: &mut dyn FnMut(u32) -> u8) -> Option<(u32, Vec<u8>)> {
        let regs = self.reg.clone();
        let r = |o: u32| regs[(o / 4) as usize];
        let (keylen, ty) = (r(0x14), r(0x6c));
        let (src, dst, size) = (r(0x28), r(0x20), r(0x18));
        self.reg[3] |= 0xf;
        if ty != 0 {
            log::warn!("aes: hardware key {} requested; job left undone", ty);
            return None;
        }
        let words = match (keylen >> 1) & 3 {
            3 => 4,
            2 => 6,
            _ => 8,
        };
        let mut key = Vec::new();
        for i in (8 - words)..8 {
            key.extend_from_slice(&r(0x4c + 4 * i).to_be_bytes());
        }
        let mut iv = [0u8; 16];
        for i in 0..4 {
            iv[4 * i..4 * i + 4].copy_from_slice(&r(0x74 + 4 * i as u32).to_be_bytes());
        }
        let mut data: Vec<u8> = (0..size & !15).map(|i| peek8(src.wrapping_add(i))).collect();
        cbc(&key, iv, &mut data, keylen & 1 != 0);
        Some((dst, data))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fips197() {
        let key: Vec<u8> = (0..16).collect();
        let mut b = [0u8; 16];
        for (i, x) in b.iter_mut().enumerate() {
            *x = (i as u8) * 0x11;
        }
        super::cbc(&key, [0; 16], &mut b, true);
        assert_eq!(b, [0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a]);
        super::cbc(&key, [0; 16], &mut b, false);
        assert_eq!(b[1], 0x11);
    }
}
