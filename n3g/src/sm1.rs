//! The S5L8702 "SM1" audio engine at 0x38500000, as far as RetailOS's bring-up handshake goes.
//!
//! Register roles from qemu-ipod-classic's study of the same block (`ipod_classic_sm1.h`): the
//! identity word at +0xc80 must read 0x004e7309 (RetailOS hangs in `b .` otherwise, 0x0808acc8 on
//! the nano 3G), the status at +0xa98 reports bit 2 when the engine is up, the run state at
//! +0x400 reads 1 once started, and the per-channel sub-blocks (idx 0..3 at idx*0x20, then 0x100,
//! 0x180, 0x200, 0x230) take commands at +0x10 (4 power up, 16 run, 96 stop) and report 7 at
//! +0x14 while powered.

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Sm1 {
    pub reg: Vec<u32>,
    powered: bool,
}

const SUBS: [u32; 8] = [0x00, 0x20, 0x40, 0x60, 0x100, 0x180, 0x200, 0x230];

impl Sm1 {
    pub fn new() -> Self {
        Sm1 { reg: vec![0; 0x400], powered: false }
    }

    fn sub(off: u32) -> Option<(u32, u32)> {
        SUBS.iter().find(|&&b| off >= b && off < b + 0x20).map(|&b| (b, off - b))
    }

    pub fn read(&self, off: u32) -> u32 {
        if off >= 0x1000 {
            return 0;
        }
        match off {
            0xc80 => 0x004e_7309,
            0xa98 => self.reg[0xa98 / 4] | if self.powered { 1 << 2 } else { 0 },
            // The run state follows the last command: 1 starts, 0 stops.
            0x400 => self.reg[0x100] & 3,
            _ => self.reg[off as usize / 4],
        }
    }

    pub fn write(&mut self, off: u32, v: u32) {
        if off >= 0x1000 {
            return;
        }
        self.reg[off as usize / 4] = v;
        if let Some((b, 0x10)) = Self::sub(off) {
            let state = match v {
                4 | 8 | 16 => 7,
                _ => 0,
            };
            self.reg[(b + 0x14) as usize / 4] = state;
            if state != 0 {
                self.powered = true;
            }
        }
        if (off == 0x400 && v & 1 != 0) || (off == 0x824 && v != 0) {
            self.powered = true;
        }
    }
}
