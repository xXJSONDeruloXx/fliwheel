//! The S5L8702 display pipe at 0x38900000: up to five layer descriptors that the LCD frame
//! engine (LCD +0x70) composes and sends to the panel.
//!
//! The register layout follows qemu-ipod-classic's study of the same block on the classic 6G:
//! slots of 0x18 bytes from 0x58 (stride, format, source, size, -, position), the format code in
//! bits 8..15 (7: ARGB8888, 3: RGB565), CONTROL (+0x08) bits 6, 5 and 4 enabling layers 0, 1 and
//! 2. Layer 0 is at the front and the 32-bit layers carry real alpha, so the layers are drawn
//! back to front with source-over blending.

pub const NREG: usize = 0x1000 / 4;
const SLOT_BASE: u32 = 0x58;
const SLOT_STEP: u32 = 0x18;
const NSLOTS: u32 = 5;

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
        for k in (0..NSLOTS).rev() {
            let base = SLOT_BASE + k * SLOT_STEP;
            let r = |o: u32| self.reg[((base + o) / 4) as usize];
            let (stride, fmtw, mut src, sizew, posw) = (r(0), r(4), r(8), r(0xc), r(0x14));
            let bpp = bpp((fmtw >> 8) & 0xff);
            let (mut lw, mut lh) = ((sizew >> 16) as i16 as i32, (sizew & 0xffff) as i16 as i32);
            let (mut x, mut y) = ((posw >> 16) as i16 as i32, (posw & 0xffff) as i16 as i32);
            if src == 0 || lw <= 0 || lh <= 0 || bpp == 0 {
                continue;
            }
            if k < 3 && control & (1 << (6 - k)) == 0 {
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
