//! The S5L8702 display pipe at 0x38900000: up to five layer descriptors that the LCD frame
//! engine (LCD +0x70) composes and sends to the panel.
//!
//! The register layout follows qemu-ipod-classic's study of the same block on the classic 6G:
//! slots of 0x18 bytes from 0x58 (stride, format, source, size, -, position), the format code in
//! bits 8..15 (7: ARGB8888, 3: RGB565), CONTROL (+0x08) bits 6, 5 and 4 enabling layers 0, 1 and
//! 2. The 32-bit layers carry real alpha, so the layers are drawn back to front with source-over
//! blending, in the Z order +0xd4 selects.

pub const NREG: usize = 0x1000 / 4;
const SLOT_BASE: u32 = 0x58;
const SLOT_STEP: u32 = 0x18;
const NSLOTS: u32 = 5;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Disp {
    pub reg: Vec<u32>,
}

fn bpp(fmt: u32) -> u32 {
    match fmt {
        2..=5 => 2,
        6 | 7 => 4,
        _ => 0,
    }
}

impl Disp {
    pub fn new() -> Self {
        Disp { reg: vec![0; NREG] }
    }

    pub fn read(&self, off: u32) -> u32 {
        self.reg[(off as usize / 4) % NREG]
    }

    pub fn write(&mut self, off: u32, v: u32) {
        self.reg[(off as usize / 4) % NREG] = v;
    }

    /// Compose the enabled layers into an RGB565 picture, reading memory through `peek8`.
    pub fn compose(&self, fb: &mut [u16], w: usize, h: usize, peek8: &mut dyn FnMut(u32) -> u8) {
        fb.iter_mut().for_each(|p| *p = 0);
        let control = self.reg[0x08 / 4];
        // Z order. +0xd4's low byte picks one of six orders of the three blend stages (+0xd8,
        // +0xe0, +0xe8); RetailOS's table (0x083c7258) gives the stage of layer 0, of layers
        // 1-3, and of a sixth layer, in that order. A higher stage is further front: the menu
        // runs order 1 (layer 0, the UI, at stage 2, over everything) and a game order 4
        // (layer 0 at stage 0, behind the game's own surface in layer 1).
        const ORDERS: [[u8; 3]; 6] = [[1, 2, 0], [2, 1, 0], [0, 2, 1], [2, 0, 1], [0, 1, 2], [1, 0, 2]];
        let order = ORDERS[(self.reg[0xd4 / 4] & 0xff) as usize % 6];
        let mut slots: Vec<u32> = (0..NSLOTS).collect();
        slots.sort_by_key(|&k| (order[(k != 0) as usize], std::cmp::Reverse(k)));
        for k in slots {
            let base = SLOT_BASE + k * SLOT_STEP;
            let r = |o: u32| self.reg[((base + o) / 4) as usize];
            let (stride, fmtw, mut src, sizew, posw) = (r(0), r(4), r(8), r(0xc), r(0x14));
            let bpp = bpp((fmtw >> 8) & 0xff);
            let (mut lw, mut lh) = ((sizew >> 16) as i16 as i32, (sizew & 0xffff) as i16 as i32);
            let (mut x, mut y) = ((posw >> 16) as i16 as i32, (posw & 0xffff) as i16 as i32);
            if src == 0 || lw <= 0 || lh <= 0 || bpp == 0 {
                continue;
            }
            // Enable bits from RetailOS's setter (0x0813d0d0): layers 0..4 are bits 6, 5, 4, 3, 2.
            if control & (1 << (6 - k)) == 0 {
                continue;
            }
            if x < 0 {
                src = src.wrapping_add((-x) as u32 * bpp);
                lw += x;
                x = 0;
            }
            if y < 0 {
                src = src.wrapping_add((-y) as u32 * stride);
                lh += y;
                y = 0;
            }
            lw = lw.min(w as i32 - x);
            lh = lh.min(h as i32 - y);
            if lw <= 0 || lh <= 0 {
                continue;
            }
            for row in 0..lh as u32 {
                let line = src.wrapping_add(row * stride);
                let out = &mut fb[(y as usize + row as usize) * w + x as usize..];
                for i in 0..lw as u32 {
                    let p = line.wrapping_add(i * bpp);
                    if bpp == 2 {
                        out[i as usize] = peek8(p) as u16 | (peek8(p + 1) as u16) << 8;
                        continue;
                    }
                    let (b, g, r, a) = (peek8(p) as u32, peek8(p + 1) as u32, peek8(p + 2) as u32, peek8(p + 3) as u32);
                    if a == 0 {
                        continue;
                    }
                    let (r, g, b) = if a == 0xff {
                        (r, g, b)
                    } else {
                        let d = out[i as usize] as u32;
                        let (dr, dg, db) = ((d >> 8) & 0xf8, (d >> 3) & 0xfc, (d << 3) & 0xf8);
                        ((r * a + dr * (255 - a)) / 255, (g * a + dg * (255 - a)) / 255, (b * a + db * (255 - a)) / 255)
                    };
                    out[i as usize] = (((r & 0xf8) << 8) | ((g & 0xfc) << 3) | (b >> 3)) as u16;
                }
            }
        }
    }
}
