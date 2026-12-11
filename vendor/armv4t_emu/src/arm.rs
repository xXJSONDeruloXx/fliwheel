use log::*;

use crate::util::arm::*;
use crate::util::bit::{combine64, split64, BitUtilExt};

use crate::exception::Exception;
use crate::mode::Mode;
use crate::reg::{self, cpsr, Reg};
use crate::{Cpu, Memory};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Instruction {
    BranchEx, // Branch and exchange (i.e. switch to THUMB)
    Branch,
    DataProc0,
    DataProc1,
    DataProc2,
    PsrImm,
    PsrReg,
    Multiply,
    MulLong,
    SingleXferI, // Single data transfer, immediate offset
    SingleXferR, // Single data transfer, register offset
    HwSgnXferR,  // Halfword and signed, register offset
    HwSgnXferI,  // Halfword and signed, immediate offset
    BlockXfer,
    Swap,
    SoftwareInt,
    CoprocReg,
    Undefined,
}

const INST_MATCH_ORDER: [Instruction; 18] = [
    Instruction::Branch,
    Instruction::BranchEx,
    Instruction::Swap,
    Instruction::PsrImm,
    Instruction::PsrReg,
    Instruction::DataProc0,
    Instruction::DataProc1,
    Instruction::DataProc2,
    Instruction::Multiply,
    Instruction::MulLong,
    Instruction::SingleXferI,
    Instruction::SingleXferR,
    Instruction::HwSgnXferR,
    Instruction::HwSgnXferI,
    Instruction::BlockXfer,
    Instruction::SoftwareInt,
    Instruction::CoprocReg,
    Instruction::Undefined,
];

/// Bits 27..20 and 7..4 of an ARM instruction: the decoding key.
const DECODE_KEY_MASK: u32 = 0x0ff0_00f0;

/// For each decoding key (bits 27..20 then 7..4), the first entry of
/// `INST_MATCH_ORDER` whose pattern agrees with those bits.
static DECODE_START: [u8; 4096] = decode_start_table();

/// For each decoding key, the index in `INST_MATCH_ORDER` of the instruction
/// when the key bits alone decide it (the first candidate's pattern tests no
/// other bits), else `NO_EXACT`.
static DECODE_EXACT: [u8; 4096] = decode_exact_table();
const NO_EXACT: u8 = 0xff;

/// The ARMv5TE patterns `execute_arm_v5` tests, as (mask, test).
const V5_PATTERNS: [(u32, u32); 5] = [
    (0x0fff_fff0, 0x012f_ff30), // BLX <Rm>
    (0x0fff_0ff0, 0x016f_0f10), // CLZ
    (0x0f90_0ff0, 0x0100_0050), // QADD and friends
    (0x0f90_0090, 0x0100_0080), // the DSP multiplies
    (0x0e10_00d0, 0x0000_00d0), // LDRD / STRD
];

/// Whether any ARMv5TE pattern agrees with a decoding key's bits.
static V5_KEY: [bool; 4096] = v5_key_table();

/// `COND_PASS[cond] >> (cpsr >> 28) & 1`: whether a condition holds for each
/// NZCV value.
static COND_PASS: [u16; 16] = cond_table();

const fn key_bits(key: usize) -> u32 {
    (((key as u32) >> 4) << 20) | (((key as u32) & 0xf) << 4)
}

const fn decode_exact_table() -> [u8; 4096] {
    let mut table = [NO_EXACT; 4096];
    let mut key = 0;
    while key < 4096 {
        let bits = key_bits(key);
        let mut i = 0;
        while i < INST_MATCH_ORDER.len() {
            let (mask, test) = INST_MATCH_ORDER[i].pattern();
            if (bits ^ test) & mask & DECODE_KEY_MASK == 0 {
                if mask & !DECODE_KEY_MASK == 0 {
                    table[key] = i as u8;
                }
                break;
            }
            i += 1;
        }
        key += 1;
    }
    table
}

const fn v5_key_table() -> [bool; 4096] {
    let mut table = [false; 4096];
    let mut key = 0;
    while key < 4096 {
        let bits = key_bits(key);
        let mut i = 0;
        while i < V5_PATTERNS.len() {
            let (mask, test) = V5_PATTERNS[i];
            if (bits ^ test) & mask & DECODE_KEY_MASK == 0 {
                table[key] = true;
            }
            i += 1;
        }
        key += 1;
    }
    table
}

const fn cond_table() -> [u16; 16] {
    let mut table = [0u16; 16];
    let mut cond = 0;
    while cond < 16 {
        let mut flags = 0;
        while flags < 16 {
            let n = (flags >> 3) & 1 == 1;
            let z = (flags >> 2) & 1 == 1;
            let c = (flags >> 1) & 1 == 1;
            let v = flags & 1 == 1;
            let pass = match cond {
                0x0 => z,
                0x1 => !z,
                0x2 => c,
                0x3 => !c,
                0x4 => n,
                0x5 => !n,
                0x6 => v,
                0x7 => !v,
                0x8 => c && !z,
                0x9 => !c || z,
                0xA => n == v,
                0xB => n != v,
                0xC => !z && n == v,
                0xD => z || n != v,
                _ => true,
            };
            if pass {
                table[cond] |= 1 << flags;
            }
            flags += 1;
        }
        cond += 1;
    }
    table
}

const fn decode_start_table() -> [u8; 4096] {
    let mut table = [0u8; 4096];
    let mut key = 0;
    while key < 4096 {
        let bits = (((key as u32) >> 4) << 20) | (((key as u32) & 0xf) << 4);
        let mut i = 0;
        while i < INST_MATCH_ORDER.len() {
            let (mask, test) = INST_MATCH_ORDER[i].pattern();
            if (bits ^ test) & mask & DECODE_KEY_MASK == 0 {
                break;
            }
            i += 1;
        }
        table[key] = i as u8;
        key += 1;
    }
    table
}

impl Instruction {
    #[inline]
    #[rustfmt::skip]
    const fn pattern(self) -> (u32, u32) {
        use self::Instruction::*;
        match self {
            BranchEx    => (0x0fff_fff0, 0x012f_ff10),
            Branch      => (0x0e00_0000, 0x0a00_0000),
            DataProc0   => (0x0e00_0010, 0x0000_0000),
            DataProc1   => (0x0e00_0090, 0x0000_0010),
            DataProc2   => (0x0e00_0000, 0x0200_0000),
            PsrImm      => (0x0fb0_0000, 0x0320_0000),
            PsrReg      => (0x0f90_0ff0, 0x0100_0000),
            Multiply    => (0x0fc0_00f0, 0x0000_0090),
            MulLong     => (0x0f80_00f0, 0x0080_0090),
            SingleXferI => (0x0e00_0000, 0x0400_0000),
            SingleXferR => (0x0e00_0010, 0x0600_0000),
            HwSgnXferR  => (0x0e40_0f90, 0x0000_0090),
            HwSgnXferI  => (0x0e40_0090, 0x0040_0090),
            BlockXfer   => (0x0e00_0000, 0x0800_0000),
            Swap        => (0x0fb0_0ff0, 0x0100_0090),
            SoftwareInt => (0x0f00_0000, 0x0f00_0000),
            CoprocReg   => (0x0f00_0010, 0x0e00_0010),
            Undefined   => (0x0000_0000, 0x0000_0000),
        }
    }

    #[inline(always)]
    fn decode_key(inst: u32) -> usize {
        (((inst >> 16) & 0xff0) | ((inst >> 4) & 0xf)) as usize
    }

    #[inline]
    fn decode(inst: u32) -> Instruction {
        let key = Self::decode_key(inst);
        let exact = DECODE_EXACT[key];
        if exact != NO_EXACT {
            return INST_MATCH_ORDER[exact as usize];
        }
        // Patterns before the table's start index cannot match these key
        // bits, so the scan below gives the same answer, usually first try.
        let start = DECODE_START[key] as usize;
        for typ in INST_MATCH_ORDER[start..].iter() {
            let (mask, test) = typ.pattern();
            if inst.mask_match(mask, test) {
                return *typ;
            }
        }
        Instruction::Undefined
    }
}

impl Cpu {
    /// The ARMv5TE additions the nano 3G's ARM926 builds use: BLX <reg>, CLZ,
    /// the saturating adds, the DSP multiplies and LDRD/STRD. Returns true
    /// when `inst` was one of them (condition already checked).
    fn execute_arm_v5(&mut self, inst: u32, pc: u32, mmu: &mut impl Memory) -> bool {
        // BLX <Rm>
        if inst & 0x0fff_fff0 == 0x012f_ff30 {
            let target = self.reg[inst.extract(0, 4) as Reg];
            self.reg[reg::LR] = pc.wrapping_add(4);
            self.reg[reg::PC] = target & !1;
            if target & 1 != 0 {
                self.reg[reg::CPSR] |= 1 << cpsr::T;
            }
            return true;
        }
        // CLZ Rd, Rm
        if inst & 0x0fff_0ff0 == 0x016f_0f10 {
            let rd = inst.extract(12, 4) as Reg;
            self.reg[rd] = self.reg[inst.extract(0, 4) as Reg].leading_zeros();
            return true;
        }
        // QADD / QSUB / QDADD / QDSUB Rd, Rm, Rn
        if inst & 0x0f90_0ff0 == 0x0100_0050 {
            let rd = inst.extract(12, 4) as Reg;
            let rm = self.reg[inst.extract(0, 4) as Reg] as i32;
            let mut rn = self.reg[inst.extract(16, 4) as Reg] as i32;
            let mut q = false;
            if inst.get_bit(22) != 0 {
                let (d, o) = rn.overflowing_mul(2);
                rn = if o { q = true; if rn < 0 { i32::MIN } else { i32::MAX } } else { d };
            }
            let (r, o) = if inst.get_bit(21) == 0 { rm.overflowing_add(rn) } else { rm.overflowing_sub(rn) };
            let r = if o {
                q = true;
                if r < 0 { i32::MAX } else { i32::MIN }
            } else {
                r
            };
            self.reg[rd] = r as u32;
            if q {
                self.reg[reg::CPSR] |= 1 << 27;
            }
            return true;
        }
        // SMLAxy, SMLAWy / SMULWy, SMLALxy, SMULxy
        if inst & 0x0f90_0090 == 0x0100_0080 {
            let op = inst.extract(21, 2);
            let rd = inst.extract(16, 4) as Reg; // destination (RdHi for SMLAL)
            let rn = inst.extract(12, 4) as Reg; // accumulate (RdLo for SMLAL)
            let rs = self.reg[inst.extract(8, 4) as Reg];
            let rm = self.reg[inst.extract(0, 4) as Reg];
            let x = inst.get_bit(5);
            let y = inst.get_bit(6);
            let half = |v: u32, top: u32| -> i32 { (if top != 0 { v >> 16 } else { v }) as u16 as i16 as i32 };
            match op {
                0 => {
                    let p = half(rm, x).wrapping_mul(half(rs, y));
                    let (r, o) = p.overflowing_add(self.reg[rn] as i32);
                    self.reg[rd] = r as u32;
                    if o {
                        self.reg[reg::CPSR] |= 1 << 27;
                    }
                }
                1 => {
                    let p = ((rm as i32 as i64) * (half(rs, y) as i64) >> 16) as i32;
                    if x == 0 {
                        let (r, o) = p.overflowing_add(self.reg[rn] as i32);
                        self.reg[rd] = r as u32;
                        if o {
                            self.reg[reg::CPSR] |= 1 << 27;
                        }
                    } else {
                        self.reg[rd] = p as u32;
                    }
                }
                2 => {
                    let acc = ((self.reg[rd] as u64) << 32 | self.reg[rn] as u64) as i64;
                    let r = acc.wrapping_add(half(rm, x).wrapping_mul(half(rs, y)) as i64) as u64;
                    self.reg[rn] = r as u32;
                    self.reg[rd] = (r >> 32) as u32;
                }
                _ => self.reg[rd] = half(rm, x).wrapping_mul(half(rs, y)) as u32,
            }
            return true;
        }
        // LDRD / STRD: the halfword-transfer space with L=0 and SH=10 / 11.
        if inst & 0x0e10_00d0 == 0x0000_00d0 {
            let p = inst.get_bit(24);
            let u = inst.get_bit(23);
            let w = inst.get_bit(21);
            let rn = inst.extract(16, 4) as Reg;
            let rd = inst.extract(12, 4) as Reg;
            let offset = if inst.get_bit(22) != 0 {
                (inst.extract(8, 4) << 4) | inst.extract(0, 4)
            } else {
                self.reg[inst.extract(0, 4) as Reg]
            };
            let base = self.reg[rn].wrapping_add(((rn == reg::PC) as u32) * 4);
            let post_addr = if u == 0 { base.wrapping_sub(offset) } else { base.wrapping_add(offset) };
            let addr = if p == 0 { base } else { post_addr };
            if inst.get_bit(5) == 0 {
                let lo = mmu.r32(addr);
                let hi = mmu.r32(addr.wrapping_add(4));
                self.reg[rd] = lo;
                self.reg[(rd + 1) & 15] = hi;
            } else {
                mmu.w32(addr, self.reg[rd]);
                mmu.w32(addr.wrapping_add(4), self.reg[(rd + 1) & 15]);
            }
            if (p == 0 || w == 1) && rn != rd && rn != ((rd + 1) & 15) {
                self.reg[rn] = post_addr;
            }
            return true;
        }
        false
    }

    /// ARMv5 interworking for a load into the PC: bit 0 selects Thumb.
    fn load_pc_interworking(&mut self, val: u32) {
        if val & 1 != 0 {
            self.reg[reg::CPSR] |= 1 << cpsr::T;
            self.reg[reg::PC] = val & !1;
        } else {
            self.reg[reg::PC] = val & !3;
        }
    }

    /// Executes one instruction and returns whether the CPU should continue
    /// executing.
    #[inline(always)]
    pub(crate) fn execute_arm(&mut self, mmu: &mut impl Memory) -> bool {
        let pc = self.reg[reg::PC];
        let inst = mmu.x32(pc);
        let inst_type = self::Instruction::decode(inst);

        let cond = inst.extract(28, 4);
        let cpsr = self.reg[reg::CPSR];

        #[cfg(not(feature = "advanced_disasm"))]
        if crate::trace_on() {
            let cflags = cpsr.extract(28, 4);
            trace!(
                "ARM: pc: {:#010x}, inst: {:#010x}, cond: {:#03x}, cflags: {:04b}",
                pc,
                inst,
                cond,
                cflags
            );
            let inst_type = Instruction::decode(inst);
            trace!("Instruction: {:?}", inst_type);
        }
        #[cfg(feature = "advanced_disasm")]
        {
            if log_enabled!(log::Level::Trace) {
                let cs = self.cs.as_mut().unwrap();
                cs.set_mode(capstone::Mode::Arm).unwrap();
                if let Ok(inst) = cs.disasm_count(&inst.to_le_bytes(), pc as u64, 1) {
                    let s = format!("{}", inst);
                    trace!("{}", s.trim());
                } else {
                    trace!("failed to disasm instruction");
                }
            }
        }

        self.reg[reg::PC] = self.reg[reg::PC].wrapping_add(4);

        // ARMv5TE: the unconditional space holds BLX <imm> and PLD.
        if cond == 0xF {
            if inst.extract(25, 3) == 0b101 {
                let h = inst.get_bit(24);
                let s_offset = ((inst.extract(0, 24) << 8) as i32 >> 6) as u32;
                self.reg[reg::LR] = pc.wrapping_add(4);
                self.reg[reg::PC] = pc.wrapping_add(8).wrapping_add(s_offset).wrapping_add(h << 1);
                self.reg[reg::CPSR] |= 1 << cpsr::T;
            }
            // PLD and the rest of the space are hints here.
            return true;
        }

        if (COND_PASS[cond as usize] >> (cpsr >> 28)) & 1 == 0 {
            if crate::trace_on() {
                trace!("cond not met");
            }
            return true;
        }

        if V5_KEY[Instruction::decode_key(inst)] && self.execute_arm_v5(inst, pc, mmu) {
            return true;
        }

        use self::Instruction::*;
        match inst_type {
            BranchEx => {
                let rn = inst.extract(0, 4) as Reg;
                let new_pc = self.reg[rn];
                self.reg[reg::PC] = self.reg[rn] & !1u32;
                // maybe switch to thumb mode
                self.reg[reg::CPSR] |= new_pc.get_bit(0) << cpsr::T;
            }
            Branch => {
                let l = inst.get_bit(24);

                let offset = inst.extract(0, 24);
                // Shift up to sign extend
                // shift right by 6 (instead of 8) to multiply by 4
                let s_offset = ((offset << 8) as i32 >> 6) as u32;
                self.reg[reg::PC] = pc.wrapping_add(s_offset).wrapping_add(8);
                if l != 0 {
                    self.reg[reg::LR] = pc.wrapping_add(4);
                }
            }
            DataProc0 | DataProc1 | DataProc2 => {
                let i = inst.get_bit(25);
                let s = inst.get_bit(20);
                let r = inst.get_bit(4);

                let c = cpsr.get_bit(cpsr::C);
                let v = cpsr.get_bit(cpsr::V);

                let opcode = inst.extract(21, 4);

                let rn = inst.extract(16, 4) as Reg;
                let rd = inst.extract(12, 4) as Reg;

                // Three modes:
                let (valm, shift_carry) = if inst_type == DataProc0 || inst_type == DataProc1 {
                    debug_assert!((r == 1) == (inst_type == DataProc1));
                    let rm = inst.extract(0, 4) as Reg;
                    let shift_type = inst.extract(5, 2);

                    let shift = if inst_type == DataProc0 {
                        inst.extract(7, 5)
                    } else {
                        let rs = inst.extract(8, 4) as Reg;
                        debug_assert!(rs <= 14u8);

                        self.reg[rs] & 0xffu32
                    };

                    let valm = self.reg[rm].wrapping_add(((rm == reg::PC) as u32) * (4 + 4 * r));

                    if r == 0 && shift == 0 {
                        arg_shift0(valm, shift_type, c)
                    } else if shift != 0 {
                        arg_shift(valm, shift, shift_type)
                    } else {
                        // [Rs] == 0, so we do nothing
                        (valm, c)
                    }
                } else {
                    let shift = inst.extract(8, 4) * 2;
                    let imm = inst.extract(0, 8);
                    imm.shift_ror(shift)
                };

                let valn = self.reg[rn].wrapping_add(if rn == reg::PC {
                    4 + 4 * (i == 0 && r == 1) as u32
                } else {
                    0
                });

                // execute the instruction now
                let (res, new_v, new_c) = match opcode {
                    0x0 /* AND */ |
                    0x8 /* TST */ => (valn & valm, v, shift_carry),
                    0x1 /* EOR */ |
                    0x9 /* TEQ */ => (valn ^ valm, v, shift_carry),
                    0x2 /* SUB */ |
                    0xA /* CMP */ => valn.sub_flags(valm, 0),
                    0x3 /* RSB */ => valm.sub_flags(valn, 0),
                    0x4 /* ADD */ |
                    0xB /* CMN */ => valn.add_flags(valm, 0),
                    0x5 /* ADC */ => valn.add_flags(valm, c),
                    0x6 /* SBC */ => valn.sub_flags(valm, 1-c),
                    0x7 /* RSC */ => valm.sub_flags(valn, 1-c),
                    0xC /* ORR */ => (valn | valm, v, shift_carry),
                    0xD /* MOV */ => (valm, v, shift_carry),
                    0xE /* BIC */ => (valn & !valm, v, shift_carry),
                    0xF /* MVN */ => (!valm, v, shift_carry),
                    _ => unreachable!(),
                };

                if s == 1 {
                    if rd != reg::PC {
                        let new_z = (res == 0) as u32;
                        let new_n = res.is_neg() as u32;
                        let new_flags = build_flags(new_v, new_c, new_z, new_n);
                        self.reg[reg::CPSR] = self.reg[reg::CPSR].set_bit(28, 4, new_flags);
                    } else {
                        let spsr = self.reg[reg::SPSR];
                        self.reg.set(self.reg.mode().reg_bank(), reg::CPSR, spsr);
                    }
                }

                match opcode {
                    0x8 | 0x9 | 0xA | 0xB => (), // no writeback
                    _ => self.reg[rd] = res,
                }
            }
            PsrImm | PsrReg => {
                let p = inst.get_bit(22);
                let rs = if p == 0 { reg::CPSR } else { reg::SPSR };

                let op = inst.get_bit(21);

                if op == 0 {
                    // Move psr to rd
                    let rd = inst.extract(12, 4) as Reg;
                    self.reg[rd] = self.reg[rs];
                } else {
                    let i = inst.get_bit(25);
                    let f = inst.get_bit(19);
                    let c = inst.get_bit(16);

                    // user mode can't change the control bits
                    let ctrl = ((self.reg.mode() != Mode::User) as u32) * c;

                    let mask = 0xf000_0000 * f + 0x0000_00ff * ctrl;

                    let val = if i == 0 {
                        let rm = inst.extract(0, 4) as Reg;
                        self.reg[rm]
                    } else {
                        let rot = inst.extract(8, 4) * 2;
                        let imm = inst.extract(0, 8);
                        imm.rotate_right(rot)
                    };

                    let cur = self.reg[rs];
                    let new_psr = (cur & !mask) | val & mask;
                    if rs == reg::CPSR {
                        self.reg.set(self.reg.mode().reg_bank(), reg::CPSR, new_psr);
                    } else {
                        self.reg[rs] = new_psr;
                    }
                };
            }
            Multiply => {
                let a = inst.get_bit(21);
                let s = inst.get_bit(20);

                let rd = inst.extract(16, 4) as Reg;
                let rn = inst.extract(12, 4) as Reg;
                let rs = inst.extract(8, 4) as Reg;
                let rm = inst.extract(0, 4) as Reg;

                let res = self.reg[rm]
                    .wrapping_mul(self.reg[rs])
                    .wrapping_add(if a == 0 { 0 } else { self.reg[rn] });

                self.reg[rd] = res;

                if s == 1 {
                    let v = cpsr.get_bit(cpsr::V);
                    let new_z = (res == 0) as u32;
                    let new_n = res.get_bit(31);
                    let new_flags = build_flags(v, 0, new_z, new_n);

                    self.reg[reg::CPSR] = self.reg[reg::CPSR].set_bit(28, 4, new_flags);
                }
            }
            MulLong => {
                let u = inst.get_bit(22);
                let a = inst.get_bit(21);
                let s = inst.get_bit(20);

                let rdhi = inst.extract(16, 4) as Reg;
                let rdlo = inst.extract(12, 4) as Reg;
                let rs = inst.extract(8, 4) as Reg;
                let rm = inst.extract(0, 4) as Reg;

                let res: u64 = if u == 0 {
                    let vs = self.reg[rs];
                    let vm = self.reg[rm];

                    let prod = (vs as u64) * (vm as u64);
                    prod.wrapping_add(if a == 0 {
                        0u64
                    } else {
                        combine64(self.reg[rdhi], self.reg[rdlo])
                    })
                } else {
                    let vs = self.reg[rs] as i32;
                    let vm = self.reg[rm] as i32;

                    let prod = (vs as i64) * (vm as i64);
                    prod.wrapping_add(if a == 0 {
                        0i64
                    } else {
                        combine64(self.reg[rdhi], self.reg[rdlo]) as i64
                    }) as u64
                };

                let (reshi, reslo) = split64(res);
                self.reg[rdhi] = reshi;
                self.reg[rdlo] = reslo;

                if s != 0 {
                    let new_z = (res == 0) as u32;
                    let new_n = reshi.get_bit(31);
                    let new_flags = build_flags(0, 0, new_z, new_n);

                    self.reg[reg::CPSR] = self.reg[reg::CPSR].set_bit(28, 4, new_flags);
                }
            }
            SingleXferI | SingleXferR => {
                let p = inst.get_bit(24);
                let u = inst.get_bit(23);
                let b = inst.get_bit(22);
                let w = inst.get_bit(21);
                let l = inst.get_bit(20);

                let rn = inst.extract(16, 4) as Reg;
                let rd = inst.extract(12, 4) as Reg;

                let offset = if inst_type == SingleXferI {
                    inst.extract(0, 12)
                } else {
                    // We use the same logic here as for DataProc0
                    let shift = inst.extract(7, 5);
                    let shift_type = inst.extract(5, 2);

                    let rm = inst.extract(0, 4) as Reg;

                    let valm = self.reg[rm];

                    let (shifted, _) = if shift == 0 {
                        let c = cpsr.get_bit(cpsr::C);
                        arg_shift0(valm, shift_type, c)
                    } else {
                        arg_shift(valm, shift, shift_type)
                    };
                    shifted
                };

                let base = self.reg[rn].wrapping_add(((rn == reg::PC) as u32) * 4);
                let post_addr = if u == 0 {
                    base.wrapping_sub(offset)
                } else {
                    base.wrapping_add(offset)
                };

                let addr = if p == 0 { base } else { post_addr };

                if l == 0 {
                    // store
                    let val = self.reg[rd].wrapping_add(((rd == reg::PC) as u32) * 8);
                    if b == 0 {
                        // force alignment of the store
                        mmu.w32(addr, val);
                    } else {
                        mmu.w8(addr, val as u8);
                    };
                } else {
                    let val = if b == 0 {
                        mmu.r32(addr)
                    } else {
                        mmu.r8(addr) as u32
                    };
                    if rd == reg::PC {
                        self.load_pc_interworking(val);
                    } else {
                        self.reg[rd] = val;
                    }
                };

                // post-indexing implies writeback
                // make sure we don't overwrite rd if it was a load
                if (p == 0 || w == 1) && (rd != rn || l == 0) {
                    self.reg[rn] = post_addr;
                }
            }
            HwSgnXferR | HwSgnXferI => {
                let p = inst.get_bit(24);
                let u = inst.get_bit(23);
                let w = inst.get_bit(21);
                let l = inst.get_bit(20);

                let s = inst.get_bit(6);
                let h = inst.get_bit(5);

                let rn = inst.extract(16, 4) as Reg;
                let rd = inst.extract(12, 4) as Reg;

                let offset = if inst_type == HwSgnXferR {
                    let rn = inst.extract(0, 4) as Reg;
                    self.reg[rn]
                } else {
                    (inst.extract(8, 4) << 4) | inst.extract(0, 4)
                };

                let base = self.reg[rn].wrapping_add(((rn == reg::PC) as u32) * 4);
                let post_addr = if u == 0 {
                    base.wrapping_sub(offset)
                } else {
                    base.wrapping_add(offset)
                };

                let addr = if p == 0 { base } else { post_addr };

                if l == 0 {
                    // store
                    debug_assert!(s == 0 && h == 1);
                    let val = self.reg[rd].wrapping_add(((rd == reg::PC) as u32) * 8);
                    mmu.w16(addr & !1, val as u16);
                } else {
                    self.reg[rd] = match (s, h) {
                        (0, 0) /* SWP */ => unreachable!(),
                        (0, 1) /* halfword load */  => mmu.r16(addr & !1) as u32,
                        (1, 0) /* signed byte */    => mmu.r8(addr) as i8 as u32,
                        (1, 1) /* signed half */    => mmu.r16(addr & !1) as i16 as u32,
                        _ => unreachable!()
                    };
                };

                // post-indexing implies writeback
                // make sure we don't overwrite rd if it was a load
                if (p == 0 || w == 1) && (rd != rn || l == 0) {
                    self.reg[rn] = post_addr;
                }
            }
            BlockXfer => {
                let p = inst.get_bit(24);
                let u = inst.get_bit(23);
                let s = inst.get_bit(22);
                let w = inst.get_bit(21);
                let l = inst.get_bit(20);

                let rn = inst.extract(16, 4) as Reg;

                let reglist = inst.extract(0, 16);

                // FIXME: implement S bit correctly
                // FIXME: if reglist is empty apparently theres weird behaviour
                //        ignore this for now
                let total = reglist.count_ones();

                let orig_base = self.reg[rn];
                let base = orig_base;

                let post_addr = if u == 0 {
                    base.wrapping_sub(total * 4)
                } else {
                    base.wrapping_add(total * 4)
                };

                let addr = if u == 0 { post_addr } else { base };

                // If we are going up, and pre-incrementing,
                // or going down, and post-decrementing,
                // then we will be using the range [addr+4, addr+total*4+4]
                let pre_incr = (p == u) as u32;

                let mut rem = reglist;
                if s == 0 || (rem & (1 << reg::PC)) != 0 {
                    if w == 1 {
                        self.reg[rn] = post_addr;
                    }

                    let mut transfer_idx = 0;
                    for _ in 0..16 {
                        if rem == 0 {
                            break;
                        }
                        let r = rem.trailing_zeros() as Reg;
                        let idx_addr = addr.wrapping_add((transfer_idx + pre_incr) * 4);
                        if l == 0 {
                            // store
                            let val = if r == reg::PC {
                                pc.wrapping_add(12)
                            } else if r == rn && w == 1 && transfer_idx == 0 {
                                orig_base
                            } else {
                                self.reg[r]
                            };
                            mmu.w32(idx_addr, val);
                        } else {
                            // load
                            let val = mmu.r32(idx_addr);
                            if r == reg::PC && s == 1 {
                                self.reg[r] = val;
                                let spsr = self.reg[reg::SPSR];
                                self.reg.set(self.reg.mode().reg_bank(), reg::CPSR, spsr);
                            } else if r == reg::PC {
                                self.load_pc_interworking(val);
                            } else {
                                self.reg[r] = val;
                            }
                        };
                        rem -= 1u32 << r;
                        transfer_idx += 1;
                    }
                } else {
                    let mut transfer_idx = 0;
                    for _ in 0..16 {
                        if rem == 0 {
                            break;
                        }
                        let r = rem.trailing_zeros() as Reg;
                        let idx_addr = addr.wrapping_add((transfer_idx + pre_incr) * 4);
                        if l == 0 {
                            // store
                            let val = self.reg.get(0, r);
                            mmu.w32(idx_addr, val);
                        } else {
                            // load
                            let val = mmu.r32(idx_addr);
                            self.reg.set(0, r, val);
                        };
                        rem -= 1u32 << r;
                        transfer_idx += 1;
                    }
                }
            }
            Swap => {
                let b = inst.get_bit(22);

                let rn = inst.extract(16, 4) as Reg;
                let rd = inst.extract(12, 4) as Reg;
                let rm = inst.extract(0, 4) as Reg;

                // If it is not a byte operation then force word align
                let addr = self.reg[rn] & !((1 - b) * 3);

                let val = match b {
                    0 => mmu.r32(addr),
                    1 => mmu.r8(addr) as u32,
                    _ => unreachable!(),
                };
                let oval = self.reg[rm];
                match b {
                    0 => mmu.w32(addr, oval),
                    1 => mmu.w8(addr, oval as u8),
                    _ => unreachable!(),
                };

                self.reg[rd] = val;
            }
            SoftwareInt => {
                // `SWI 0x123456` is a semihosting call the host services;
                // PC already points past it.
                if inst & 0x00ff_ffff == 0x0012_3456 {
                    self.semihost = true;
                } else {
                    self.exception(Exception::Software);
                }
            }
            CoprocReg => {
                let cpopc = inst.extract(21, 3);
                let d = inst.get_bit(20);
                let cn = inst.extract(16, 4);
                let rd = inst.extract(12, 4) as Reg;
                let pn = inst.extract(8, 4);
                let cpinf = inst.extract(5, 3);
                let cm = inst.extract(0, 4);

                if d == 0 {
                    info!(
                        "Writing {:010x?} to P{},C{},C{},{}, cpinfo {}, mode: {:?}",
                        self.reg[rd],
                        pn,
                        cn,
                        cm,
                        cpopc,
                        cpinf,
                        self.mode()
                    );
                } else {
                    info!(
                        "Reading to R{} from P{},C{},C{},{}, cpinfo {}, mode: {:?}",
                        rd,
                        pn,
                        cn,
                        cm,
                        cpopc,
                        cpinf,
                        self.mode()
                    );
                    self.reg[rd] = 0;
                }
            }
            Undefined => return false,
        };

        true
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn decode_by_scan(inst: u32) -> Instruction {
        for typ in INST_MATCH_ORDER.iter() {
            let (mask, test) = typ.pattern();
            if (inst ^ test) & mask == 0 {
                return *typ;
            }
        }
        Instruction::Undefined
    }

    #[test]
    fn decode_tables_agree_with_scan() {
        let mut x: u32 = 0x1234_5678;
        for i in 0..4_000_000u32 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            // Every key, with random other bits, and plain random words.
            let inst = if i % 2 == 0 {
                (x & !DECODE_KEY_MASK) | key_bits((i / 2) as usize % 4096)
            } else {
                x
            };
            assert_eq!(Instruction::decode(inst), decode_by_scan(inst), "{:#010x}", inst);
            let v5 = V5_PATTERNS.iter().any(|&(m, t)| (inst ^ t) & m == 0);
            if v5 {
                assert!(V5_KEY[Instruction::decode_key(inst)], "{:#010x}", inst);
            }
        }
    }

    #[test]
    fn cond_table_agrees() {
        for cond in 0..16u32 {
            for flags in 0..16u32 {
                let cpsr = flags << 28;
                assert_eq!((COND_PASS[cond as usize] >> (cpsr >> 28)) & 1 == 1, cond_met(cond, cpsr));
            }
        }
    }

    #[test]
    #[rustfmt::skip]
    fn test_decode() {
        use super::Instruction::*;

        macro_rules! check (
            ($inst: expr, $val: expr) => {
                assert_eq!($inst, Instruction::decode($val));
            }
        );
        check!(BranchEx,    0xE12F_FF1C);
        check!(Branch,      0xEB00_00F8);
        check!(DataProc0,   0xE1A0_816C);
        check!(DataProc1,   0xE092_3011);
        check!(DataProc1,   0xC092_3011);
        check!(DataProc2,   0xE2A2_3AFF);
        check!(PsrImm,      0x1329_F000);
        check!(PsrReg,      0xE10F_A000);
        check!(Multiply,    0x8004_0393);
        check!(MulLong,     0xE083_4192);
        check!(SingleXferI, 0x85C6_7011);
        check!(SingleXferR, 0xB796_5100);
        check!(HwSgnXferR,  0xE10B_00B1);
        check!(HwSgnXferI,  0xE1EB_10B4);
        check!(BlockXfer,   0xE8BF_8006);
        check!(Swap,        0xE10D_1090);
        check!(SoftwareInt, 0xEF00_0000);
        check!(Undefined,   0xE7DE_AD10);
    }

    #[test]
    fn decode_table_matches_linear_scan() {
        let linear = |inst: u32| {
            INST_MATCH_ORDER
                .iter()
                .copied()
                .find(|t| {
                    let (mask, test) = t.pattern();
                    (inst ^ test) & mask == 0
                })
                .unwrap()
        };
        let mut x: u32 = 0x1234_5678;
        for _ in 0..1_000_000 {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            assert_eq!(Instruction::decode(x), linear(x), "{:#010x}", x);
        }
        for key in 0..4096u32 {
            for low in [0u32, 0xf, 0xf00, 0xfff0f, 0xfff0f] {
                let inst = ((key >> 4) << 20) | ((key & 0xf) << 4) | low;
                assert_eq!(Instruction::decode(inst), linear(inst), "{:#010x}", inst);
            }
        }
    }

    macro_rules! emutest {
        ($name:ident, $mem_checks: expr) => {
            #[test]
            #[cfg(feature = "emutest")]
            fn $name() {
                use crate::ExampleMem;

                let prog = include_bytes!(concat!("../tests/data/", stringify!($name), ".bin"));
                let mut mmu = ExampleMem::new_with_data(prog);
                let mut cpu = Cpu::new();
                cpu.reg_set(Mode::User, reg::PC, 0x00);
                cpu.reg_set(Mode::User, reg::CPSR, 0x10);

                while cpu.step(&mut mmu) {}

                for &(addr, val) in ($mem_checks).iter() {
                    assert_eq!(val, mmu.r32(addr), "addr: {:#010x}", addr);
                }
            }
        };
    }

    emutest!(emutest_arm0, [(0x100, 5), (0x104, 0)]);
    emutest!(emutest_arm1, [(0x100, 5), (0x104, 5), (0x108, 5)]);
    emutest!(
        emutest_arm2,
        [(0x100, 6), (0x104, 0x2000_00e1), (0x108, 0xe100_001c)]
    );
    emutest!(emutest_arm3, [(0x100, 64)]);
    emutest!(
        emutest_arm4,
        [
            (0x100, 6),
            (0x104, 0x2000_00e1),
            (0x108, 0xe100_001c),
            (0x10c, 6),
            (0x110, 6 * 0x100),
        ]
    );
    emutest!(
        emutest_arm5,
        [(0x100, 0xf000), (0x104, 0xfff0), (0x108, 0x104)]
    );
    emutest!(
        emutest_arm6,
        [
            (0x1f4, 0xa),
            (0x1f8, 0xc),
            (0x1fc, 0x10),
            (0x200, 6),
            (0x204, 0x200),
        ]
    );
    emutest!(emutest_arm7, [(0x1fc, 1), (0x200, 1), (0x204, 0x200)]);
    emutest!(emutest_arm8, [(0x200, 10), (0x204, 83)]);
}
