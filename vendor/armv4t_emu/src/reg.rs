//! Register identifiers.

use std::ops::{Index, IndexMut};

use log::*;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::mode::Mode;
use crate::util::bit::BitUtilExt;

pub type Reg = u8;

const NUM_RGSR: usize = 37;

/// Stack Pointer (R13)
pub const SP: Reg = 13;
/// Link Register (R14)
pub const LR: Reg = 14;
/// Program Counter (R15)
pub const PC: Reg = 15;
/// Current Program Status Register
pub const CPSR: Reg = 16;
/// Saved Program Status Register
pub const SPSR: Reg = 17;

pub(crate) mod cpsr {
    use super::Reg;

    pub const N: Reg = 31;
    pub const Z: Reg = 30;
    pub const C: Reg = 29;
    pub const V: Reg = 28;

    pub const T: Reg = 5;
}

#[rustfmt::skip]
const REG_MAP: [[usize; 18]; 6] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 16],   // user
    [0, 1, 2, 3, 4, 5, 6, 7, 17, 18, 19, 20, 21, 22, 23, 15, 16, 24], // fiq
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 25, 26, 15, 16, 27],   // irq
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 28, 29, 15, 16, 30],   // supervisor
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 31, 32, 15, 16, 33],   // abort
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 34, 35, 15, 16, 36],   // undefined
];

#[cfg(feature = "serde")]
mod big_array {
    use serde_big_array::big_array;
    big_array! { BigArray; +super::NUM_RGSR }
}

/// The registers. The current bank's 18 live in `cur`, so an instruction's
/// register access is one index; `reg` holds every banked copy, and is
/// current for the other banks (the current bank's slots there are stale
/// until a bank switch writes `cur` back).
#[derive(Copy, Clone)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub(crate) struct RegFile {
    #[cfg_attr(feature = "serde", serde(with = "big_array::BigArray"))]
    reg: [u32; NUM_RGSR],
    cur: [u32; 18],
    bank: usize,
}

impl PartialEq for RegFile {
    fn eq(&self, other: &Self) -> bool {
        self.synced().reg[..] == other.synced().reg[..] && self.bank == other.bank
    }
}

impl Eq for RegFile {}

// This is pretty jank, due to the way registers are stored
// It could use some improvement.
impl std::fmt::Debug for RegFile {
    fn fmt(&self, fmt: &mut std::fmt::Formatter) -> std::fmt::Result {
        let this = self.synced();
        let mut builder = fmt.debug_struct("RegFile");
        builder.field("cur_bank", &self.bank);
        for (bank, map) in REG_MAP.iter().enumerate() {
            let mut regs = Vec::new();
            for (i, reg) in map.iter().copied().enumerate() {
                match i as u8 {
                    SP => regs.push(("SP".to_string(), this.reg[reg])),
                    LR => regs.push(("LR".to_string(), this.reg[reg])),
                    PC => regs.push(("PC".to_string(), this.reg[reg])),
                    CPSR => regs.push(("CPSR".to_string(), this.reg[reg])),
                    SPSR => regs.push(("SPSR".to_string(), this.reg[reg])),
                    _ => regs.push((format!("r{}", i), this.reg[reg])),
                };
            }
            builder.field(
                match bank {
                    0 => "user       ",
                    1 => "fiq        ",
                    2 => "irq        ",
                    3 => "supervisor ",
                    4 => "abort      ",
                    5 => "undefined  ",
                    _ => unreachable!(),
                },
                &format!("{:08x?}", regs).replace("\"", ""),
            );
        }
        builder.finish()
    }
}

impl RegFile {
    pub fn new_empty() -> RegFile {
        RegFile {
            reg: [0; NUM_RGSR],
            cur: [0; 18],
            bank: 0,
        }
    }

    /// A copy whose `reg` is current for every bank.
    fn synced(&self) -> RegFile {
        let mut this = *self;
        this.write_back();
        this
    }

    /// Store `cur` into the current bank's slots of `reg`. The user bank maps
    /// SPSR onto the CPSR slot; CPSR wins there.
    fn write_back(&mut self) {
        let map = &REG_MAP[self.bank];
        for i in 0..18 {
            if i != CPSR as usize && map[i] == map[CPSR as usize] {
                continue;
            }
            self.reg[map[i]] = self.cur[i];
        }
    }

    /// Where the current bank holds `slot` of `reg`, if it does.
    fn cur_index(&self, slot: usize) -> Option<usize> {
        if slot == REG_MAP[self.bank][CPSR as usize] {
            return Some(CPSR as usize);
        }
        REG_MAP[self.bank].iter().position(|&s| s == slot)
    }

    #[inline]
    pub fn mode(&self) -> Mode {
        // `expect` should never be fired, as mode bits are checked to be valid when
        // setting the CPSR value.
        Mode::from_bits(self.cur[CPSR as usize].extract(0, 5) as u8).unwrap_or_else(|| {
            panic!(
                "CPSR contained invalid mode bits: {:#010x}",
                self.cur[CPSR as usize]
            )
        })
    }

    #[inline]
    pub fn update_bank(&mut self) {
        let bank = self.mode().reg_bank();
        if bank != self.bank {
            self.write_back();
            self.bank = bank;
            let map = &REG_MAP[bank];
            for i in 0..18 {
                self.cur[i] = self.reg[map[i]];
            }
        }
    }

    #[inline]
    pub fn set(&mut self, bank: usize, reg: Reg, mut val: u32) {
        if reg == CPSR {
            let bits = val.extract(0, 5) as u8;
            let mode = Mode::from_bits(bits);
            if mode.is_none() {
                // Switching to an invalid mode leads to unpredictable behavior.
                //
                // Panicking here would be unnecessarily harsh, as the error is
                // originating from emulated code, which the end-user might not
                // have written themselves.
                //
                // Instead, we take a page out of QEMU's book and simply leave
                // the mode bits unchanged, while logging an error.
                error!(
                    "Attempted to write to CPSR with invalid mode bits: {:#x}",
                    bits
                );

                let oldval = self.cur[CPSR as usize];
                val = (val & !0x1f) | (oldval & 0x1f);
            }
        }

        if bank == self.bank && reg != SPSR {
            self.cur[reg as usize] = val;
        } else {
            let slot = REG_MAP[bank][reg as usize];
            match self.cur_index(slot) {
                Some(i) => self.cur[i] = val,
                None => self.reg[slot] = val,
            }
        }
        if reg == CPSR {
            self.update_bank()
        }
    }

    #[inline]
    pub fn get(&self, bank: usize, reg: Reg) -> u32 {
        if bank == self.bank && reg != SPSR {
            return self.cur[reg as usize];
        }
        let slot = REG_MAP[bank][reg as usize];
        match self.cur_index(slot) {
            Some(i) => self.cur[i],
            None => self.reg[slot],
        }
    }
}

impl Index<Reg> for RegFile {
    type Output = u32;
    #[inline(always)]
    fn index(&self, idx: Reg) -> &u32 {
        &self.cur[idx as usize]
    }
}

impl IndexMut<Reg> for RegFile {
    #[inline(always)]
    fn index_mut(&mut self, idx: Reg) -> &mut u32 {
        &mut self.cur[idx as usize]
    }
}

#[cfg(test)]
mod test {
    use super::*;

    /// The register file before `cur`: every access through `REG_MAP`.
    struct Flat {
        reg: [u32; NUM_RGSR],
        bank: usize,
    }

    impl Flat {
        fn set(&mut self, bank: usize, reg: Reg, mut val: u32) {
            if reg == CPSR && Mode::from_bits(val.extract(0, 5) as u8).is_none() {
                val = (val & !0x1f) | (self.reg[CPSR as usize] & 0x1f);
            }
            self.reg[REG_MAP[bank][reg as usize]] = val;
            if reg == CPSR {
                self.bank = Mode::from_bits(self.reg[CPSR as usize] as u8 & 0x1f).unwrap().reg_bank();
            }
        }
        fn get(&self, bank: usize, reg: Reg) -> u32 {
            self.reg[REG_MAP[bank][reg as usize]]
        }
    }

    #[test]
    fn banked_registers_match_the_flat_file() {
        const MODES: [u32; 7] = [0x10, 0x11, 0x12, 0x13, 0x17, 0x1b, 0x1f];
        let mut a = RegFile::new_empty();
        let mut b = Flat { reg: [0; NUM_RGSR], bank: 0 };
        a.set(0, CPSR, 0x10);
        b.set(0, CPSR, 0x10);
        let mut x: u32 = 0x9e37_79b9;
        for _ in 0..200_000 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let bank = (x >> 3) as usize % 6;
            // Skip the user bank's SPSR, which aliases CPSR (unpredictable on ARM).
            let reg = match (x >> 8) as u8 % 18 {
                SPSR if bank == 0 => 0,
                r => r,
            };
            match x % 5 {
                0 => {
                    let v = (x & !0x1f) | MODES[(x >> 12) as usize % MODES.len()];
                    a.set(bank, CPSR, v);
                    b.set(bank, CPSR, v);
                }
                1 | 2 if reg != CPSR => {
                    a.set(bank, reg, x);
                    b.set(bank, reg, x);
                }
                3 if reg < CPSR => {
                    a[reg] = x;
                    let cur = b.bank;
                    b.reg[REG_MAP[cur][reg as usize]] = x;
                }
                _ => {}
            }
            assert_eq!(a.bank, b.bank);
            for bank in 0..6 {
                for reg in 0..18u8 {
                    if bank == 0 && reg == SPSR {
                        continue;
                    }
                    assert_eq!(a.get(bank, reg), b.get(bank, reg), "bank {} reg {}", bank, reg);
                }
            }
            for reg in 0..CPSR {
                assert_eq!(a[reg], b.reg[REG_MAP[b.bank][reg as usize]]);
            }
        }
    }
}
