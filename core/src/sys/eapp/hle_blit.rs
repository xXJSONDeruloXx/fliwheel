//! Native versions of hot guest pixel loops.
//!
//! Spore Origins' nano build draws everything in software: about 12 million
//! instructions a frame, most of them in two of its pixel loops. When the
//! guest reaches one of those loops and the code there is exactly the
//! instruction sequence below, the loop runs here instead, leaving every
//! register, flag and memory write as the ARM code would. A pixel whose
//! access would fault is left to the interpreter.
//!
//! `FLIWHEEL_HLE_CHECK=1` checks this against the interpreter: each loop runs
//! here as a dry run first, then in the interpreter, and the results are
//! compared when the guest leaves the loop.

use armv4t_emu::reg;

use super::Eapp;
use crate::memory::Memory;

/// A loop that can run natively.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Loop {
    /// The alpha-blended RGB565 span, 0x1809daf4..0x1809dbf4.
    Span,
    /// The bilinear-filtered, colour-modulated span, 0x18093204..0x18093648.
    Bilinear,
    /// The alpha-masked solid-colour span, 0x1809b7d8..0x1809b864.
    Fill,
    /// The bilinear-filtered coverage mask over a solid colour, 0x1808bc30..0x1808bd80.
    Mask,
}

pub(super) const SPAN_PC: u32 = 0x1809_daf4;
const SPAN_EXIT: u32 = 0x1809_dbf4;
pub(super) const BILINEAR_PC: u32 = 0x1809_3204;
const BILINEAR_EXIT: u32 = 0x1809_3648;
pub(super) const FILL_PC: u32 = 0x1809_b7d8;
const FILL_EXIT: u32 = 0x1809_b864;
pub(super) const MASK_PC: u32 = 0x1808_bc30;
const MASK_EXIT: u32 = 0x1808_bd80;

const SPAN_CODE: [u32; 64] = [
    0xe1a00fcc, 0xe08c0820, 0xe1a00840, 0xe59d6010, 0xe1000e8b, 0xe0868080,
    0xe5d80001, 0xe1a00400, 0xe12005a0, 0xe3500000, 0x02811002, 0x0a000030,
    0xe35000fe, 0xaa00001f, 0xe5d88000, 0xe1d170b0, 0xe20890f8, 0xe1a0a809,
    0xe12a03ea, 0xe2076b3e, 0xe20aab3e, 0xe1a0a40a, 0xe04aa406, 0xe20880fc,
    0xe1a08588, 0xe126608a, 0xe12803a8, 0xe206ab3e, 0xe2076e7e, 0xe2088e7e,
    0xe1a08408, 0xe0488406, 0xe1266088, 0xe1a08289, 0xe12805e8, 0xe207701f,
    0xe1a08d88, 0xe1a089a8, 0xe0488407, 0xe1207088, 0xe2066e7e, 0xe18a6006,
    0xe200001f, 0xe1860000, 0xe0c100b2, 0xea00000e, 0xe5d86000, 0xe20670f8,
    0xe1a00807, 0xe20660fc, 0xe1a06586, 0xe12603a6, 0xe12003e0, 0xe1a07287,
    0xe12705e7, 0xe2066e7e, 0xe2000b3e, 0xe1800006, 0xe207701f, 0xe1800007,
    0xe0c100b2, 0xe2544001, 0xe08cc002, 0x1affffbf,
];

const BILINEAR_CODE: [u32; 273] = [
    0xe1b02848, 0xe59d0054, 0xe3a03000, 0x43a03001, 0x43a02000, 0xe1520000,
    0xa59d0040, 0xa3a03001, 0xa2402001, 0xe59d0038, 0xe59d4050, 0xe1b00840,
    0xe3a0c000, 0x43a0c001, 0x43a00000, 0xe1500004, 0xa59d4044, 0xe59d5048,
    0xa2440001, 0xe59d4044, 0xa3a0c001, 0xe1040482, 0xe59d0048, 0xe59d6048,
    0xe0802084, 0xe2840001, 0xe0850080, 0xe59d5044, 0xe35c0000, 0xe0845005,
    0xe59d4048, 0x11a00002, 0xe0844085, 0xe2855001, 0xe0865085, 0x11a05004,
    0xe3530000, 0xe1d230b0, 0x11a04002, 0x11a05000, 0xe1d0c0b0, 0xe2132001,
    0x13a020ff, 0xe21c0001, 0x13a000ff, 0xe1d440b0, 0xe040e002, 0xe59d0038,
    0xe1d550b0, 0xe2146001, 0x13a060ff, 0xe1a00800, 0xe2157001, 0xe1a00820,
    0x13a070ff, 0xe0477006, 0xe0070790, 0xe00e0e90, 0xe0876806, 0xe1a06826,
    0xe08e2802, 0xe0467822, 0xe1a06808, 0xe1a06826, 0xe0222796, 0xe1a02402,
    0xe1a02c22, 0xe1a07402, 0xe59d202c, 0xe1a02442, 0xe12702a7, 0xe3570000,
    0x02811002, 0x0a0000b2, 0xe35700fe, 0xaa000068, 0xe1d1e0b0, 0xe58de04c,
    0xe20eeb3e, 0xe58de018, 0xe20ceb3e, 0xe58de004, 0xe204eb3e, 0xe58de008,
    0xe205eb3e, 0xe58de00c, 0xe59de004, 0xe2032b3e, 0xe04ee002, 0xe00e0e90,
    0xe08e2802, 0xe58d2000, 0xe59d2008, 0xe59de00c, 0xe04e2002, 0xe59de008,
    0xe0020290, 0xe082280e, 0xe1a0e822, 0xe59d2000, 0xe04ee822, 0xe0222e96,
    0xe3a0eb3e, 0xe00e2822, 0xe1a0e402, 0xe1a02449, 0xe12202ae, 0xe59de018,
    0xe2022b3e, 0xe1a02402, 0xe042240e, 0xe122e782, 0xe59de04c, 0xe2022b3e,
    0xe58d2014, 0xe20c2d1f, 0xe58d2004, 0xe20eee7e, 0xe2042d1f, 0xe58de010,
    0xe58d2008, 0xe203ed1f, 0xe2052d1f, 0xe58d200c, 0xe59d2004, 0xe203303e,
    0xe042200e, 0xe0020290, 0xe1a030a3, 0xe082280e, 0xe58d2000, 0xe59d200c,
    0xe59de008, 0xe20cc03e, 0xe042200e, 0xe0020290, 0xe063c0ac, 0xe082280e,
    0xe00c0c90, 0xe1a0e822, 0xe204403e, 0xe59d2000, 0xe1a040a4, 0xe205503e,
    0xe08c3803, 0xe064c0a5, 0xe04ee822, 0xe000009c, 0xe0222e96, 0xe3a0ee7e,
    0xe0800804, 0xe1a00820, 0xe00e2822, 0xe1a0e402, 0xe0400823, 0xe1a0244a,
    0xe12202ae, 0xe0203096, 0xe59de010, 0xe2022e7e, 0xe1a00580, 0xe1a00da0,
    0xe1a02402, 0xe042240e, 0xe1a03400, 0xe1a0044b, 0xe12000a3, 0xe122e782,
    0xe59de04c, 0xe1a00d80, 0xe1a009a0, 0xe20ee01f, 0xe040040e, 0xe59d3014,
    0xe120e780, 0xe2022e7e, 0xe1832002, 0xe200001f, 0xe1820000, 0xe0c100b2,
    0xea000047, 0xe20ceb3e, 0xe58de010, 0xe205eb3e, 0xe58de014, 0xe59de010,
    0xe2032b3e, 0xe04ee002, 0xe00e0e90, 0xe2047b3e, 0xe08e2802, 0xe59de014,
    0xe04ee007, 0xe00e0e90, 0xe08e7807, 0xe1a07827, 0xe0477822, 0xe0222796,
    0xe3a0eb3e, 0xe00e2822, 0xe1a07402, 0xe1a02449, 0xe12202a7, 0xe20ced1f,
    0xe2022b3e, 0xe58d2018, 0xe58de010, 0xe2032d1f, 0xe205ed1f, 0xe58de014,
    0xe59de010, 0xe2047d1f, 0xe04ee002, 0xe00e0e90, 0xe203303e, 0xe08e2802,
    0xe59de014, 0xe1a030a3, 0xe04ee007, 0xe00e0e90, 0xe20cc03e, 0xe063c0ac,
    0xe00c0c90, 0xe204403e, 0xe1a040a4, 0xe205503e, 0xe08c3803, 0xe064c0a5,
    0xe000009c, 0xe08e7807, 0xe0800804, 0xe1a00820, 0xe0400823, 0xe1a07827,
    0xe0477822, 0xe0203096, 0xe0222796, 0xe3a0ee7e, 0xe1a00580, 0xe1a00da0,
    0xe00e2822, 0xe1a07402, 0xe1a03400, 0xe1a0044b, 0xe1a0244a, 0xe12202a7,
    0xe12000a3, 0xe59d3018, 0xe2022e7e, 0xe1832002, 0xe200001f, 0xe1820000,
    0xe0c100b2, 0xe59d0038, 0xe59d2034, 0xe0800002, 0xe58d0038, 0xe59d0030,
    0xe59d202c, 0xe0888000, 0xe59d0028, 0xe0899000, 0xe59d0024, 0xe08aa000,
    0xe59d0020, 0xe08bb000, 0xe59d001c, 0xe0822000, 0xe59d003c, 0xe58d202c,
    0xe2500001, 0xe58d003c, 0x1afffeee,
];

const FILL_CODE: [u32; 35] = [
    0xe1a00fc3, 0xe59d4010, 0xe0830820, 0xe1a00840, 0xe1000488, 0xe59d4014,
    0xe7d40000, 0xe59d4018, 0xe1a00400, 0xe12004a0, 0xe3500000, 0x0a000012,
    0xe35000fe, 0xa1c1e0b0, 0xaa00000f, 0xe1d150b0, 0xe2054b3e, 0xe0496404,
    0xe1244086, 0xe2046b3e, 0xe2054e7e, 0xe04a7404, 0xe1244087, 0xe205501f,
    0xe04b7405, 0xe1205087, 0xe2044e7e, 0xe1864004, 0xe200001f, 0xe1840000,
    0xe1c100b0, 0xe25cc001, 0xe2811002, 0xe0833002, 0x1affffdc,
];

const MASK_CODE: [u32; 84] = [
    0xe1b05843, 0xe59d4020, 0xe3a06000, 0x43a06001, 0x43a05000, 0xe1550004,
    0xa59d4008, 0xa3a06001, 0xa2445001, 0xe1b04841, 0xe59da01c, 0xe3a07000,
    0x43a07001, 0x43a04000, 0xe154000a, 0xa2494001, 0xe10a4985, 0xa3a07001,
    0xe28a5001, 0xe08c400a, 0xe08aa009, 0xe08cb00a, 0xe3570000, 0xe28aa001,
    0xe08ca00a, 0xe08c5005, 0x11a05004, 0x11a0a00b, 0xe3560000, 0x11a0b004,
    0x11a0a005, 0xe5da7000, 0xe5d55000, 0xe5d44000, 0xe5db6000, 0xe045a004,
    0xe1a05801, 0xe1a05825, 0xe0477006, 0xe00a0a95, 0xe0050597, 0xe08a4804,
    0xe0855806, 0xe1a05825, 0xe1a06803, 0xe1a06826, 0xe0455824, 0xe0244596,
    0xe59d500c, 0xe1a04404, 0xe1a04c24, 0xe1a04404, 0xe12405a4, 0xe3540000,
    0x0a000015, 0xe35400fe, 0xa1c020b0, 0xaa000012, 0xe1d060b0, 0xe59d7018,
    0xe2065b3e, 0xe0477405, 0xe1255487, 0xe59da014, 0xe2057b3e, 0xe2065e7e,
    0xe04aa405, 0xe125548a, 0xe59da010, 0xe206601f, 0xe04aa406, 0xe124648a,
    0xe2055e7e, 0xe1875005, 0xe204401f, 0xe1854004, 0xe1c040b0, 0xe59d4004,
    0xe2588001, 0xe0811004, 0xe59d4000, 0xe2800002, 0xe0833004, 0x1affffab,
];

impl Loop {
    pub(super) fn at(pc: u32) -> Option<Loop> {
        match pc {
            SPAN_PC => Some(Loop::Span),
            BILINEAR_PC => Some(Loop::Bilinear),
            FILL_PC => Some(Loop::Fill),
            MASK_PC => Some(Loop::Mask),
            _ => None,
        }
    }
    fn code(self) -> (u32, &'static [u32]) {
        match self {
            Loop::Span => (SPAN_PC, &SPAN_CODE),
            Loop::Bilinear => (BILINEAR_PC, &BILINEAR_CODE),
            Loop::Fill => (FILL_PC, &FILL_CODE),
            Loop::Mask => (MASK_PC, &MASK_CODE),
        }
    }
    pub(super) fn exit(self) -> u32 {
        match self {
            Loop::Span => SPAN_EXIT,
            Loop::Bilinear => BILINEAR_EXIT,
            Loop::Fill => FILL_EXIT,
            Loop::Mask => MASK_EXIT,
        }
    }
    pub(super) fn index(self) -> usize {
        self as usize
    }
}

/// What a native run leaves: every register, CPSR, and (in a dry run) the
/// memory writes in order.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Outcome {
    pub regs: [u32; 16],
    pub cpsr: u32,
    pub writes: Vec<(u32, u32, u8)>,
}

#[inline(always)]
fn half(v: u32, top: bool) -> i64 {
    (if top { v >> 16 } else { v }) as u16 as i16 as i64
}

/// SMULWy: the top 32 bits of the 48-bit product.
#[inline(always)]
fn smulw(rm: u32, rs: u32, top: bool) -> u32 {
    ((rm as i32 as i64 * half(rs, top)) >> 16) as i32 as u32
}

/// SMLAWy; sets `q` on overflow.
#[inline(always)]
fn smlaw(rm: u32, rs: u32, top: bool, rn: u32, q: &mut bool) -> u32 {
    let (r, o) = (smulw(rm, rs, top) as i32).overflowing_add(rn as i32);
    *q |= o;
    r as u32
}

/// SMLABB; sets `q` on overflow.
#[inline(always)]
fn smlabb(rm: u32, rs: u32, rn: u32, q: &mut bool) -> u32 {
    let p = half(rm, false) as i32 * half(rs, false) as i32;
    let (r, o) = p.overflowing_add(rn as i32);
    *q |= o;
    r as u32
}

/// The guest state a loop works on: registers, a copy of the stack frame
/// (`sp .. sp + 4 * stack.len()`), the Q flag, and the NZCV of the last
/// flag-setting instruction.
#[derive(Clone)]
struct State {
    r: [u32; 16],
    stack: [u32; 24],
    q: bool,
    nzcv: u32,
}

const SP: usize = 13;
const LR: usize = 14;

impl State {
    #[inline(always)]
    fn ld(&self, off: u32) -> u32 {
        self.stack[(off / 4) as usize]
    }
    #[inline(always)]
    fn st(&mut self, off: u32, v: u32) {
        self.stack[(off / 4) as usize] = v;
    }
    /// SUBS/CMP flags for `a - b`.
    #[inline(always)]
    fn sub_flags(&mut self, a: u32, b: u32) -> u32 {
        let r = a.wrapping_sub(b);
        let n = r >> 31;
        let z = (r == 0) as u32;
        let c = (a >= b) as u32;
        let v = (((a ^ b) & (a ^ r)) >> 31) & 1;
        self.nzcv = (n << 3) | (z << 2) | (c << 1) | v;
        r
    }
    /// N and Z from a result, C from the shifter (MOVS/ANDS), V kept.
    #[inline(always)]
    fn logic_flags(&mut self, r: u32, c: u32) {
        let n = r >> 31;
        let z = (r == 0) as u32;
        self.nzcv = (n << 3) | (z << 2) | (c << 1) | (self.nzcv & 1);
    }
    fn n(&self) -> bool {
        self.nzcv & 8 != 0
    }
    fn z(&self) -> bool {
        self.nzcv & 4 != 0
    }
    fn ge(&self) -> bool {
        (self.nzcv >> 3) & 1 == self.nzcv & 1
    }
}

impl Eapp {
    /// Whether the code at `lp` is the expected instruction sequence.
    pub(super) fn loop_code_matches(&mut self, lp: Loop) -> bool {
        let (pc, code) = lp.code();
        for (i, &w) in code.iter().enumerate() {
            let got = self.read_guest_u32(pc + i as u32 * 4);
            if got != Some(w) {
                log::info!(target: "EAPP", "{:?} loop word {} is {:x?}", lp, i, got);
                return false;
            }
        }
        true
    }

    fn hle_state(&mut self) -> Option<State> {
        let mode = self.cpu.mode();
        let mut r = [0u32; 16];
        for (i, v) in r.iter_mut().enumerate() {
            *v = self.cpu.reg_get(mode, i as u8);
        }
        let mut stack = [0u32; 24];
        for (i, v) in stack.iter_mut().enumerate() {
            *v = self.bus.r32(r[SP].wrapping_add(i as u32 * 4)).ok()?;
        }
        let cpsr = self.cpu.reg_get(mode, reg::CPSR);
        Some(State { r, stack, q: cpsr & (1 << 27) != 0, nzcv: cpsr >> 28 })
    }

    /// Run `lp` from its first instruction. With `dry`, memory is left alone
    /// and the writes are listed in the outcome; otherwise memory and the CPU
    /// are updated. Returns the guest instructions it stands for and the
    /// outcome, or `None` if it did nothing.
    pub(super) fn hle_loop(&mut self, lp: Loop, dry: bool) -> Option<(u64, Outcome)> {
        let mut s = self.hle_state()?;
        let stack0 = s.stack;
        let mut writes = Vec::new();
        let mut steps = 0u64;
        let mut done = false;
        loop {
            let mut t = s.clone();
            let pixel = match lp {
                Loop::Span => span_pixel(self, &mut t),
                Loop::Bilinear => bilinear_pixel(self, &mut t),
                Loop::Fill => fill_pixel(self, &mut t),
                Loop::Mask => mask_pixel(self, &mut t),
            };
            let Some((cost, px)) = pixel else { break };
            if let Some((addr, v)) = px {
                if dry {
                    writes.push((addr, v as u32, 2));
                } else if self.bus.w16(addr, v).is_err() {
                    break;
                }
            }
            s = t;
            steps += cost;
            // The loop's closing `subs` / `bne`.
            if s.z() {
                done = true;
                break;
            }
        }
        if steps == 0 {
            return None;
        }
        s.r[15] = if done { lp.exit() } else { lp.code().0 };
        // The stack words the loop changed.
        for i in 0..24 {
            if s.stack[i] != stack0[i] {
                let a = s.r[SP].wrapping_add(i as u32 * 4);
                if dry {
                    writes.push((a, s.stack[i], 4));
                } else {
                    let _ = self.bus.w32(a, s.stack[i]);
                }
            }
        }
        let mode = self.cpu.mode();
        let cpsr0 = self.cpu.reg_get(mode, reg::CPSR);
        let cpsr = (cpsr0 & 0x07ff_ffff) | (s.nzcv << 28) | ((s.q as u32) << 27);
        let out = Outcome { regs: s.r, cpsr, writes };
        if !dry {
            for i in 0..16u8 {
                self.cpu.reg_set(mode, i, s.r[i as usize]);
            }
            self.cpu.reg_set(mode, reg::CPSR, cpsr);
        }
        Some((steps, out))
    }

    /// The registers, flags and memory as `out` says they should be.
    pub(super) fn hle_matches(&mut self, out: &Outcome) -> Result<(), String> {
        let mode = self.cpu.mode();
        for i in 0..16u8 {
            let got = self.cpu.reg_get(mode, i);
            if got != out.regs[i as usize] {
                return Err(format!("r{} is {:#x}, native {:#x}", i, got, out.regs[i as usize]));
            }
        }
        let cpsr = self.cpu.reg_get(mode, reg::CPSR);
        if cpsr != out.cpsr {
            return Err(format!("cpsr is {:#x}, native {:#x}", cpsr, out.cpsr));
        }
        let mut last = std::collections::HashMap::new();
        for &(a, v, w) in &out.writes {
            last.insert(a, (v, w));
        }
        for (a, (v, w)) in last {
            let got = if w == 2 { self.bus.r16(a).map(|x| x as u32) } else { self.bus.r32(a) }.ok();
            if got != Some(v) {
                return Err(format!("[{:#x}] is {:x?}, native {:#x}", a, got, v));
            }
        }
        Ok(())
    }
}

/// Instructions one pixel takes in the guest, by path (for the step count).
const SPAN_SKIP: u64 = 15;
const SPAN_BLEND: u64 = 50;
const SPAN_OPAQUE: u64 = 32;
const BIL_SKIP: u64 = 87;
const BIL_BLEND: u64 = 233;
const BIL_OPAQUE: u64 = 182;

/// One pass of the span loop. Returns its cost and the pixel to store, or
/// `None` if a read would fault.
fn span_pixel(e: &mut Eapp, t: &mut State) -> Option<(u64, Option<(u32, u16)>)> {
    let r = &mut t.r;
    let (r2, r3, r5, fp, lr) = (r[2], r[3], r[5], r[11], r[14]);
    let ip = r[12];
    r[0] = ((ip as i32).wrapping_add((((ip as i32) >> 31) as u32 >> 16) as i32) >> 16) as u32;
    r[6] = t.stack[4];
    r[0] = smlabb(fp, lr, r[0], &mut t.q);
    r[8] = r[6].wrapping_add(r[0] << 1);
    r[0] = e.bus.r8(r[8].wrapping_add(1)).ok()? as u32;
    r[0] = smulw(r[0] << 8, r5, false);
    let mut out = None;
    let cost;
    if r[0] == 0 {
        r[1] = r[1].wrapping_add(2);
        cost = SPAN_SKIP;
    } else if (r[0] as i32) < 0xfe {
        r[8] = e.bus.r8(r[8]).ok()? as u32;
        r[7] = e.bus.r16(r[1]).ok()? as u32;
        r[9] = r[8] & 0xf8;
        r[10] = r[9] << 16;
        r[10] = smulw(r[10], r3, true);
        r[6] = r[7] & 0xf800;
        r[10] &= 0xf800;
        r[10] <<= 8;
        r[10] = r[10].wrapping_sub(r[6] << 8);
        r[8] &= 0xfc;
        r[8] <<= 11;
        r[6] = smlaw(r[10], r[0], false, r[6], &mut t.q);
        r[8] = smulw(r[8], r3, false);
        r[10] = r[6] & 0xf800;
        r[6] = r[7] & 0x7e0;
        r[8] &= 0x7e0;
        r[8] <<= 8;
        r[8] = r[8].wrapping_sub(r[6] << 8);
        r[6] = smlaw(r[8], r[0], false, r[6], &mut t.q);
        r[8] = r[9] << 5;
        r[8] = smulw(r[8], r5, true);
        r[7] &= 0x1f;
        r[8] <<= 27;
        r[8] >>= 19;
        r[8] = r[8].wrapping_sub(r[7] << 8);
        r[0] = smlaw(r[8], r[0], false, r[7], &mut t.q);
        r[6] &= 0x7e0;
        r[6] |= r[10];
        r[0] &= 0x1f;
        r[0] |= r[6];
        out = Some((r[1], r[0] as u16));
        r[1] = r[1].wrapping_add(2);
        cost = SPAN_BLEND;
    } else {
        r[6] = e.bus.r8(r[8]).ok()? as u32;
        r[7] = r[6] & 0xf8;
        r[0] = r[7] << 16;
        r[6] &= 0xfc;
        r[6] <<= 11;
        r[6] = smulw(r[6], r3, false);
        r[0] = smulw(r[0], r3, true);
        r[7] <<= 5;
        r[7] = smulw(r[7], r5, true);
        r[6] &= 0x7e0;
        r[0] &= 0xf800;
        r[0] |= r[6];
        r[7] &= 0x1f;
        r[0] |= r[7];
        out = Some((r[1], r[0] as u16));
        r[1] = r[1].wrapping_add(2);
        cost = SPAN_OPAQUE;
    }
    // subs r4, r4, #1; add ip, ip, r2
    let r4 = t.r[4];
    t.r[4] = t.sub_flags(r4, 1);
    t.r[12] = t.r[12].wrapping_add(r2);
    Some((cost, out))
}

const FILL_SKIP: u64 = 16;
const FILL_OPAQUE: u64 = 18;
const FILL_BLEND: u64 = 35;

/// One pass of the fill loop (addresses on the right): a solid colour in
/// lr (and its channels in sb/sl/fp) through an 8-bit coverage mask.
fn fill_pixel(e: &mut Eapp, t: &mut State) -> Option<(u64, Option<(u32, u16)>)> {
    let mut r = t.r;
    // 7d8..7e4: the mask column from the u accumulator in r3.
    r[0] = ((r[3] as i32).wrapping_add((((r[3] as i32) >> 31) as u32 >> 16) as i32) >> 16) as u32;
    r[4] = t.ld(0x10);
    r[0] = smlabb(r[8], r[4], r[0], &mut t.q); // 7e8 smlabb r0, r8, r4, r0
    r[4] = t.ld(0x14); // 7ec
    r[0] = e.bus.r8(r[4].wrapping_add(r[0])).ok()? as u32; // 7f0 ldrb r0, [r4, r0]
    r[4] = t.ld(0x18); // 7f4
    r[0] <<= 8; // 7f8
    r[0] = smulw(r[0], r[4], false); // 7fc smulwb r0, r0, r4
    t.sub_flags(r[0], 0); // 800 cmp r0, #0
    let mut out = None;
    let cost;
    if t.z() {
        cost = FILL_SKIP; // 804 beq
    } else {
        t.sub_flags(r[0], 0xfe); // 808 cmp r0, #0xfe
        if t.ge() {
            out = Some((r[1], r[14] as u16)); // 80c strhge lr, [r1]
            cost = FILL_OPAQUE;
        } else {
            r[5] = e.bus.r16(r[1]).ok()? as u32; // 814
            r[4] = r[5] & 0xf800; // 818
            r[6] = r[9].wrapping_sub(r[4] << 8); // 81c sub r6, sb, r4, lsl #8
            r[4] = smlaw(r[6], r[0], false, r[4], &mut t.q); // 820 smlawb r4, r6, r0, r4
            r[6] = r[4] & 0xf800; // 824
            r[4] = r[5] & 0x7e0; // 828
            r[7] = r[10].wrapping_sub(r[4] << 8); // 82c sub r7, sl, r4, lsl #8
            r[4] = smlaw(r[7], r[0], false, r[4], &mut t.q); // 830
            r[5] &= 0x1f; // 834
            r[7] = r[11].wrapping_sub(r[5] << 8); // 838 sub r7, fp, r5, lsl #8
            r[0] = smlaw(r[7], r[0], false, r[5], &mut t.q); // 83c smlawb r0, r7, r0, r5
            r[4] &= 0x7e0; // 840
            r[4] |= r[6]; // 844
            r[0] &= 0x1f; // 848
            r[0] |= r[4]; // 84c
            out = Some((r[1], r[0] as u16)); // 850 strh r0, [r1]
            cost = FILL_BLEND;
        }
    }
    // 854..860: subs ip, ip, #1; add r1, r1, #2; add r3, r3, r2; bne
    r[12] = t.sub_flags(r[12], 1);
    r[1] = r[1].wrapping_add(2);
    r[3] = r[3].wrapping_add(r[2]);
    t.r = r;
    Some((cost, out))
}

const MASK_SKIP: u64 = 59;
const MASK_OPAQUE: u64 = 62;
const MASK_BLEND: u64 = 84;

/// One pass of the mask loop (addresses on the right): a solid colour
/// (r2, channels at sp+0x18/0x14/0x10) through a bilinear-filtered 8-bit
/// mask at ip, row stride sb.
fn mask_pixel(e: &mut Eapp, t: &mut State) -> Option<(u64, Option<(u32, u16)>)> {
    let mut r = t.r;
    let (sb, ip) = (r[9], r[12]);
    // bc30 asrs r5, r3, #16
    let c = (r[3] >> 15) & 1;
    r[5] = ((r[3] as i32) >> 16) as u32;
    t.logic_flags(r[5], c);
    r[4] = t.ld(0x20); // bc34
    r[6] = 0; // bc38
    if t.n() {
        r[6] = 1; // bc3c
        r[5] = 0; // bc40
    }
    t.sub_flags(r[5], r[4]); // bc44 cmp r5, r4
    if t.ge() {
        r[4] = t.ld(0x8); // bc48
        r[6] = 1; // bc4c
        r[5] = r[4].wrapping_sub(1); // bc50
    }
    // bc54 asrs r4, r1, #16
    let c = (r[1] >> 15) & 1;
    r[4] = ((r[1] as i32) >> 16) as u32;
    t.logic_flags(r[4], c);
    r[10] = t.ld(0x1c); // bc58
    r[7] = 0; // bc5c
    if t.n() {
        r[7] = 1; // bc60
        r[4] = 0; // bc64
    }
    t.sub_flags(r[4], r[10]); // bc68 cmp r4, sl
    if t.ge() {
        r[4] = sb.wrapping_sub(1); // bc6c
    }
    r[10] = smlabb(r[5], sb, r[4], &mut t.q); // bc70 smlabb sl, r5, sb, r4
    if t.ge() {
        r[7] = 1; // bc74
    }
    r[5] = r[10].wrapping_add(1); // bc78
    r[4] = ip.wrapping_add(r[10]); // bc7c
    r[10] = r[10].wrapping_add(sb); // bc80
    r[11] = ip.wrapping_add(r[10]); // bc84
    t.sub_flags(r[7], 0); // bc88 cmp r7, #0
    r[10] = r[10].wrapping_add(1); // bc8c
    r[10] = ip.wrapping_add(r[10]); // bc90
    r[5] = ip.wrapping_add(r[5]); // bc94
    if !t.z() {
        r[5] = r[4]; // bc98
        r[10] = r[11]; // bc9c
    }
    t.sub_flags(r[6], 0); // bca0 cmp r6, #0
    if !t.z() {
        r[11] = r[4]; // bca4
        r[10] = r[5]; // bca8
    }
    r[7] = e.bus.r8(r[10]).ok()? as u32; // bcac
    r[5] = e.bus.r8(r[5]).ok()? as u32; // bcb0
    r[4] = e.bus.r8(r[4]).ok()? as u32; // bcb4
    r[6] = e.bus.r8(r[11]).ok()? as u32; // bcb8
    r[10] = r[5].wrapping_sub(r[4]); // bcbc
    r[5] = (r[1] << 16) >> 16; // bcc0..c4
    r[7] = r[7].wrapping_sub(r[6]); // bcc8
    r[10] = r[5].wrapping_mul(r[10]); // bccc
    r[5] = r[7].wrapping_mul(r[5]); // bcd0
    r[4] = r[10].wrapping_add(r[4] << 16); // bcd4
    r[5] = r[5].wrapping_add(r[6] << 16); // bcd8
    r[5] >>= 16; // bcdc
    r[6] = (r[3] << 16) >> 16; // bce0..e4
    r[5] = r[5].wrapping_sub(r[4] >> 16); // bce8
    r[4] = r[6].wrapping_mul(r[5]).wrapping_add(r[4]); // bcec mla r4, r6, r5, r4
    r[5] = t.ld(0xc); // bcf0
    r[4] <<= 8; // bcf4
    r[4] >>= 24; // bcf8
    r[4] <<= 8; // bcfc
    r[4] = smulw(r[4], r[5], false); // bd00 smulwb r4, r4, r5
    t.sub_flags(r[4], 0); // bd04
    let mut out = None;
    let cost;
    if t.z() {
        cost = MASK_SKIP;
    } else {
        t.sub_flags(r[4], 0xfe); // bd0c
        if t.ge() {
            out = Some((r[0], r[2] as u16)); // bd10 strhge r2, [r0]
            cost = MASK_OPAQUE;
        } else {
            r[6] = e.bus.r16(r[0]).ok()? as u32; // bd18
            r[7] = t.ld(0x18); // bd1c
            r[5] = r[6] & 0xf800; // bd20
            r[7] = r[7].wrapping_sub(r[5] << 8); // bd24
            r[5] = smlaw(r[7], r[4], false, r[5], &mut t.q); // bd28 smlawb r5, r7, r4, r5
            r[10] = t.ld(0x14); // bd2c
            r[7] = r[5] & 0xf800; // bd30
            r[5] = r[6] & 0x7e0; // bd34
            r[10] = r[10].wrapping_sub(r[5] << 8); // bd38
            r[5] = smlaw(r[10], r[4], false, r[5], &mut t.q); // bd3c
            r[10] = t.ld(0x10); // bd40
            r[6] &= 0x1f; // bd44
            r[10] = r[10].wrapping_sub(r[6] << 8); // bd48
            r[4] = smlaw(r[10], r[4], false, r[6], &mut t.q); // bd4c smlawb r4, sl, r4, r6
            r[5] &= 0x7e0; // bd50
            r[5] |= r[7]; // bd54
            r[4] &= 0x1f; // bd58
            r[4] |= r[5]; // bd5c
            out = Some((r[0], r[4] as u16)); // bd60
            cost = MASK_BLEND;
        }
    }
    r[4] = t.ld(0x4); // bd64
    r[8] = t.sub_flags(r[8], 1); // bd68 subs r8, r8, #1
    r[1] = r[1].wrapping_add(r[4]); // bd6c
    r[4] = t.ld(0x0); // bd70
    r[0] = r[0].wrapping_add(2); // bd74
    r[3] = r[3].wrapping_add(r[4]); // bd78
    t.r = r;
    Some((cost, out))
}

/// One pass of the bilinear loop, transcribed instruction by instruction
/// (addresses on the right).
fn bilinear_pixel(e: &mut Eapp, t: &mut State) -> Option<(u64, Option<(u32, u16)>)> {
    let mut r = t.r;
    // 18093204 asrs r2, r8, #16
    r[2] = ((r[8] as i32) >> 16) as u32;
    t.logic_flags(r[2], (r[8] >> 15) & 1);
    r[0] = t.ld(0x54); // 08
    r[3] = 0; // 0c
    if t.n() {
        r[3] = 1; // 10 movmi
        r[2] = 0; // 14 movmi
    }
    t.sub_flags(r[2], r[0]); // 18 cmp r2, r0
    if t.ge() {
        r[0] = t.ld(0x40); // 1c
        r[3] = 1; // 20
        r[2] = r[0].wrapping_sub(1); // 24
    }
    r[0] = t.ld(0x38); // 28
    r[4] = t.ld(0x50); // 2c
    // 30 asrs r0, r0, #16
    let c = (r[0] >> 15) & 1;
    r[0] = ((r[0] as i32) >> 16) as u32;
    t.logic_flags(r[0], c);
    r[12] = 0; // 34
    if t.n() {
        r[12] = 1; // 38
        r[0] = 0; // 3c
    }
    t.sub_flags(r[0], r[4]); // 40 cmp r0, r4
    if t.ge() {
        r[4] = t.ld(0x44); // 44
    }
    r[5] = t.ld(0x48); // 48
    if t.ge() {
        r[0] = r[4].wrapping_sub(1); // 4c
    }
    r[4] = t.ld(0x44); // 50
    if t.ge() {
        r[12] = 1; // 54
    }
    r[4] = smlabb(r[2], r[4], r[0], &mut t.q); // 58 smlabb r4, r2, r4, r0
    r[0] = t.ld(0x48); // 5c
    r[6] = t.ld(0x48); // 60
    r[2] = r[0].wrapping_add(r[4] << 1); // 64
    r[0] = r[4].wrapping_add(1); // 68
    r[0] = r[5].wrapping_add(r[0] << 1); // 6c
    r[5] = t.ld(0x44); // 70
    t.sub_flags(r[12], 0); // 74 cmp ip, #0
    r[5] = r[4].wrapping_add(r[5]); // 78
    r[4] = t.ld(0x48); // 7c
    if !t.z() {
        r[0] = r[2]; // 80
    }
    r[4] = r[4].wrapping_add(r[5] << 1); // 84
    r[5] = r[5].wrapping_add(1); // 88
    r[5] = r[6].wrapping_add(r[5] << 1); // 8c
    if !t.z() {
        r[5] = r[4]; // 90
    }
    t.sub_flags(r[3], 0); // 94 cmp r3, #0
    r[3] = e.bus.r16(r[2]).ok()? as u32; // 98
    if !t.z() {
        r[4] = r[2]; // 9c
        r[5] = r[0]; // a0
    }
    r[12] = e.bus.r16(r[0]).ok()? as u32; // a4
    // a8 ands r2, r3, #1 / ac movne r2, #0xff (C unchanged by an unrotated immediate)
    let c = (t.nzcv >> 1) & 1;
    r[2] = r[3] & 1;
    t.logic_flags(r[2], c);
    if !t.z() {
        r[2] = 0xff;
    }
    r[0] = r[12] & 1; // b0 ands
    t.logic_flags(r[0], c);
    if !t.z() {
        r[0] = 0xff; // b4
    }
    r[4] = e.bus.r16(r[4]).ok()? as u32; // b8
    r[14] = r[0].wrapping_sub(r[2]); // bc sub lr, r0, r2
    r[0] = t.ld(0x38); // c0
    r[5] = e.bus.r16(r[5]).ok()? as u32; // c4
    r[6] = r[4] & 1; // c8 ands
    t.logic_flags(r[6], c);
    if !t.z() {
        r[6] = 0xff; // cc
    }
    r[0] <<= 16; // d0
    r[7] = r[5] & 1; // d4 ands
    t.logic_flags(r[7], c);
    r[0] >>= 16; // d8
    if !t.z() {
        r[7] = 0xff; // dc
    }
    r[7] = r[7].wrapping_sub(r[6]); // e0
    r[7] = r[0].wrapping_mul(r[7]); // e4
    r[14] = r[0].wrapping_mul(r[14]); // e8
    r[6] = r[7].wrapping_add(r[6] << 16); // ec
    r[6] >>= 16; // f0
    r[2] = r[14].wrapping_add(r[2] << 16); // f4
    r[7] = r[6].wrapping_sub(r[2] >> 16); // f8
    r[6] = r[8] << 16; // fc
    r[6] >>= 16; // 300
    r[2] = r[6].wrapping_mul(r[7]).wrapping_add(r[2]); // 304 mla r2, r6, r7, r2
    r[2] <<= 8; // 308
    r[2] >>= 24; // 30c
    r[7] = r[2] << 8; // 310
    r[2] = t.ld(0x2c); // 314
    r[2] = ((r[2] as i32) >> 8) as u32; // 318
    r[7] = smulw(r[7], r[2], false); // 31c smulwb r7, r7, r2
    t.sub_flags(r[7], 0); // 320 cmp r7, #0
    let mut out = None;
    let cost;
    if t.z() {
        r[1] = r[1].wrapping_add(2); // 324 addeq
        cost = BIL_SKIP;
    } else {
        t.sub_flags(r[7], 0xfe); // 32c cmp r7, #0xfe
        if !t.ge() {
            // 18093334: blend with the destination.
            r[14] = e.bus.r16(r[1]).ok()? as u32; // 334
            t.st(0x4c, r[14]); // 338
            r[14] &= 0xf800; // 33c
            t.st(0x18, r[14]); // 340
            r[14] = r[12] & 0xf800; // 344
            t.st(0x4, r[14]); // 348
            r[14] = r[4] & 0xf800; // 34c
            t.st(0x8, r[14]); // 350
            r[14] = r[5] & 0xf800; // 354
            t.st(0xc, r[14]); // 358
            r[14] = t.ld(0x4); // 35c
            r[2] = r[3] & 0xf800; // 360
            r[14] = r[14].wrapping_sub(r[2]); // 364
            r[14] = r[0].wrapping_mul(r[14]); // 368
            r[2] = r[14].wrapping_add(r[2] << 16); // 36c
            t.st(0x0, r[2]); // 370
            r[2] = t.ld(0x8); // 374
            r[14] = t.ld(0xc); // 378
            r[2] = r[14].wrapping_sub(r[2]); // 37c
            r[14] = t.ld(0x8); // 380
            r[2] = r[0].wrapping_mul(r[2]); // 384
            r[2] = r[2].wrapping_add(r[14] << 16); // 388
            r[14] = r[2] >> 16; // 38c
            r[2] = t.ld(0x0); // 390
            r[14] = r[14].wrapping_sub(r[2] >> 16); // 394
            r[2] = r[6].wrapping_mul(r[14]).wrapping_add(r[2]); // 398 mla
            r[14] = 0xf800; // 39c
            r[2] = r[14] & (r[2] >> 16); // 3a0
            r[14] = r[2] << 8; // 3a4
            r[2] = ((r[9] as i32) >> 8) as u32; // 3a8
            r[2] = smulw(r[14], r[2], false); // 3ac
            r[14] = t.ld(0x18); // 3b0
            r[2] &= 0xf800; // 3b4
            r[2] <<= 8; // 3b8
            r[2] = r[2].wrapping_sub(r[14] << 8); // 3bc
            r[2] = smlaw(r[2], r[7], false, r[14], &mut t.q); // 3c0
            r[14] = t.ld(0x4c); // 3c4
            r[2] &= 0xf800; // 3c8
            t.st(0x14, r[2]); // 3cc
            r[2] = r[12] & 0x7c0; // 3d0
            t.st(0x4, r[2]); // 3d4
            r[14] &= 0x7e0; // 3d8
            r[2] = r[4] & 0x7c0; // 3dc
            t.st(0x10, r[14]); // 3e0
            t.st(0x8, r[2]); // 3e4
            r[14] = r[3] & 0x7c0; // 3e8
            r[2] = r[5] & 0x7c0; // 3ec
            t.st(0xc, r[2]); // 3f0
            r[2] = t.ld(0x4); // 3f4
            r[3] &= 0x3e; // 3f8
            r[2] = r[2].wrapping_sub(r[14]); // 3fc
            r[2] = r[0].wrapping_mul(r[2]); // 400
            r[3] >>= 1; // 404
            r[2] = r[2].wrapping_add(r[14] << 16); // 408
            t.st(0x0, r[2]); // 40c
            r[2] = t.ld(0xc); // 410
            r[14] = t.ld(0x8); // 414
            r[12] &= 0x3e; // 418
            r[2] = r[2].wrapping_sub(r[14]); // 41c
            r[2] = r[0].wrapping_mul(r[2]); // 420
            r[12] = (r[12] >> 1).wrapping_sub(r[3]); // 424 rsb ip, r3, ip, lsr #1
            r[2] = r[2].wrapping_add(r[14] << 16); // 428
            r[12] = r[0].wrapping_mul(r[12]); // 42c
            r[14] = r[2] >> 16; // 430
            r[4] &= 0x3e; // 434
            r[2] = t.ld(0x0); // 438
            r[4] >>= 1; // 43c
            r[5] &= 0x3e; // 440
            r[3] = r[12].wrapping_add(r[3] << 16); // 444
            r[12] = (r[5] >> 1).wrapping_sub(r[4]); // 448 rsb ip, r4, r5, lsr #1
            r[14] = r[14].wrapping_sub(r[2] >> 16); // 44c
            r[0] = r[12].wrapping_mul(r[0]); // 450
            r[2] = r[6].wrapping_mul(r[14]).wrapping_add(r[2]); // 454 mla
            r[14] = 0x7e0; // 458
            r[0] = r[0].wrapping_add(r[4] << 16); // 45c
            r[0] >>= 16; // 460
            r[2] = r[14] & (r[2] >> 16); // 464
            r[14] = r[2] << 8; // 468
            r[0] = r[0].wrapping_sub(r[3] >> 16); // 46c
            r[2] = ((r[10] as i32) >> 8) as u32; // 470
            r[2] = smulw(r[14], r[2], false); // 474
            r[0] = r[6].wrapping_mul(r[0]).wrapping_add(r[3]); // 478 mla r0, r6, r0, r3
            r[14] = t.ld(0x10); // 47c
            r[2] &= 0x7e0; // 480
            r[0] <<= 11; // 484
            r[0] >>= 27; // 488
            r[2] <<= 8; // 48c
            r[2] = r[2].wrapping_sub(r[14] << 8); // 490
            r[3] = r[0] << 8; // 494
            r[0] = ((r[11] as i32) >> 8) as u32; // 498
            r[0] = smulw(r[3], r[0], false); // 49c
            r[2] = smlaw(r[2], r[7], false, r[14], &mut t.q); // 4a0
            r[14] = t.ld(0x4c); // 4a4
            r[0] <<= 27; // 4a8
            r[0] >>= 19; // 4ac
            r[14] &= 0x1f; // 4b0
            r[0] = r[0].wrapping_sub(r[14] << 8); // 4b4
            r[3] = t.ld(0x14); // 4b8
            r[0] = smlaw(r[0], r[7], false, r[14], &mut t.q); // 4bc
            r[2] &= 0x7e0; // 4c0
            r[2] |= r[3]; // 4c4
            r[0] &= 0x1f; // 4c8
            r[0] |= r[2]; // 4cc
            out = Some((r[1], r[0] as u16)); // 4d0
            r[1] = r[1].wrapping_add(2);
            cost = BIL_BLEND;
        } else {
            // 180934d8: opaque.
            r[14] = r[12] & 0xf800; // 4d8
            t.st(0x10, r[14]); // 4dc
            r[14] = r[5] & 0xf800; // 4e0
            t.st(0x14, r[14]); // 4e4
            r[14] = t.ld(0x10); // 4e8
            r[2] = r[3] & 0xf800; // 4ec
            r[14] = r[14].wrapping_sub(r[2]); // 4f0
            r[14] = r[0].wrapping_mul(r[14]); // 4f4
            r[7] = r[4] & 0xf800; // 4f8
            r[2] = r[14].wrapping_add(r[2] << 16); // 4fc
            r[14] = t.ld(0x14); // 500
            r[14] = r[14].wrapping_sub(r[7]); // 504
            r[14] = r[0].wrapping_mul(r[14]); // 508
            r[7] = r[14].wrapping_add(r[7] << 16); // 50c
            r[7] >>= 16; // 510
            r[7] = r[7].wrapping_sub(r[2] >> 16); // 514
            r[2] = r[6].wrapping_mul(r[7]).wrapping_add(r[2]); // 518 mla
            r[14] = 0xf800; // 51c
            r[2] = r[14] & (r[2] >> 16); // 520
            r[7] = r[2] << 8; // 524
            r[2] = ((r[9] as i32) >> 8) as u32; // 528
            r[2] = smulw(r[7], r[2], false); // 52c
            r[14] = r[12] & 0x7c0; // 530
            r[2] &= 0xf800; // 534
            t.st(0x18, r[2]); // 538
            t.st(0x10, r[14]); // 53c
            r[2] = r[3] & 0x7c0; // 540
            r[14] = r[5] & 0x7c0; // 544
            t.st(0x14, r[14]); // 548
            r[14] = t.ld(0x10); // 54c
            r[7] = r[4] & 0x7c0; // 550
            r[14] = r[14].wrapping_sub(r[2]); // 554
            r[14] = r[0].wrapping_mul(r[14]); // 558
            r[3] &= 0x3e; // 55c
            r[2] = r[14].wrapping_add(r[2] << 16); // 560
            r[14] = t.ld(0x14); // 564
            r[3] >>= 1; // 568
            r[14] = r[14].wrapping_sub(r[7]); // 56c
            r[14] = r[0].wrapping_mul(r[14]); // 570
            r[12] &= 0x3e; // 574
            r[12] = (r[12] >> 1).wrapping_sub(r[3]); // 578
            r[12] = r[0].wrapping_mul(r[12]); // 57c
            r[4] &= 0x3e; // 580
            r[4] >>= 1; // 584
            r[5] &= 0x3e; // 588
            r[3] = r[12].wrapping_add(r[3] << 16); // 58c
            r[12] = (r[5] >> 1).wrapping_sub(r[4]); // 590
            r[0] = r[12].wrapping_mul(r[0]); // 594
            r[7] = r[14].wrapping_add(r[7] << 16); // 598
            r[0] = r[0].wrapping_add(r[4] << 16); // 59c
            r[0] >>= 16; // 5a0
            r[0] = r[0].wrapping_sub(r[3] >> 16); // 5a4
            r[7] >>= 16; // 5a8
            r[7] = r[7].wrapping_sub(r[2] >> 16); // 5ac
            r[0] = r[6].wrapping_mul(r[0]).wrapping_add(r[3]); // 5b0
            r[2] = r[6].wrapping_mul(r[7]).wrapping_add(r[2]); // 5b4
            r[14] = 0x7e0; // 5b8
            r[0] <<= 11; // 5bc
            r[0] >>= 27; // 5c0
            r[2] = r[14] & (r[2] >> 16); // 5c4
            r[7] = r[2] << 8; // 5c8
            r[3] = r[0] << 8; // 5cc
            r[0] = ((r[11] as i32) >> 8) as u32; // 5d0
            r[2] = ((r[10] as i32) >> 8) as u32; // 5d4
            r[2] = smulw(r[7], r[2], false); // 5d8
            r[0] = smulw(r[3], r[0], false); // 5dc
            r[3] = t.ld(0x18); // 5e0
            r[2] &= 0x7e0; // 5e4
            r[2] |= r[3]; // 5e8
            r[0] &= 0x1f; // 5ec
            r[0] |= r[2]; // 5f0
            out = Some((r[1], r[0] as u16)); // 5f4
            r[1] = r[1].wrapping_add(2);
            cost = BIL_OPAQUE;
        }
    }
    // 180935f8: step the interpolants.
    r[0] = t.ld(0x38);
    r[2] = t.ld(0x34);
    r[0] = r[0].wrapping_add(r[2]);
    t.st(0x38, r[0]);
    r[0] = t.ld(0x30);
    r[2] = t.ld(0x2c);
    r[8] = r[8].wrapping_add(r[0]);
    r[0] = t.ld(0x28);
    r[9] = r[9].wrapping_add(r[0]);
    r[0] = t.ld(0x24);
    r[10] = r[10].wrapping_add(r[0]);
    r[0] = t.ld(0x20);
    r[11] = r[11].wrapping_add(r[0]);
    r[0] = t.ld(0x1c);
    r[2] = r[2].wrapping_add(r[0]);
    r[0] = t.ld(0x3c);
    t.st(0x2c, r[2]);
    r[0] = t.sub_flags(r[0], 1); // subs r0, r0, #1
    t.st(0x3c, r[0]);
    let _ = LR;
    t.r = r;
    Some((cost, out))
}
