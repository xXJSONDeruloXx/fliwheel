//! An iPod nano (3rd generation) machine: Samsung S5L8702 (ARM926EJ-S), 32 MB of SDRAM and
//! 256 KB of IRAM, running Apple's own RetailOS.
//!
//! The hardware the firmware touches is modelled from the S5L8702 registers documented by
//! Rockbox and freemyipod and by the iPod classic 6G machine of qemu-ipod-classic (the classic is
//! the same SoC), with the nano 3G's own differences on top. Storage is the exception: the nano
//! keeps its disk in NAND behind Apple's FTL, and the machine serves the FTL's logical sectors
//! from a disk image instead of emulating the flash chips.

pub mod aes;
pub mod disk;
pub mod disp;
pub mod dma;
pub mod i2c;
pub mod lcd;
pub mod mkdisk;
pub mod sha1;
pub mod sm1;
pub mod timer;
pub mod vic;
pub mod wheel;

use std::collections::BTreeMap;

use armv4t_emu::{reg, Cpu, Exception, Memory, Mode};

pub const SDRAM_BASE: u32 = 0x0800_0000;
pub const SDRAM_SIZE: usize = 32 << 20;
pub const IRAM_BASE: u32 = 0x2200_0000;
pub const IRAM_SIZE: usize = 256 << 10;

/// Instructions per ECLK (12 MHz) tick: the machine's notion of CPU speed.
pub const INSN_PER_ECLK: f64 = 8.0;

pub const IRQ_TIMER32: u32 = 7;
pub const IRQ_TIMER: u32 = 8;
pub const IRQ_I2C0: u32 = 21;
pub const IRQ_DMAC0: u32 = 16;
pub const IRQ_DMAC1: u32 = 17;
pub const IRQ_WHEEL: u32 = 23;

#[derive(Default, Clone)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Cp15 {
    pub control: u32,
    pub ttb: u32,
    pub dacr: u32,
    pub fsr: u32,
    pub far: u32,
    pub pid: u32,
    pub other: BTreeMap<(u32, u32, u32, u32), u32>,
}

/// What the floor saw at an address it does not model.
#[derive(Default, Clone, Copy)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Touch {
    pub reads: u64,
    pub writes: u64,
    pub last_pc: u32,
    pub last_val: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Bus {
    pub sdram: Vec<u8>,
    pub iram: Vec<u8>,
    pub cp15: Cp15,
    pub vics: vic::Vics,
    pub timer: timer::Timer,
    pub clk: [u32; 0x80 / 4],
    pub lcd: lcd::Lcd,
    pub i2c: i2c::I2c,
    pub dmac: [dma::Dmac; 2],
    pub disp: disp::Disp,
    pub wheel: wheel::Wheel,
    pub sha1: sha1::Sha1,
    pub aes: aes::Aes,
    pub sm1: sm1::Sm1,
    /// Translations of pages the MMU maps away from their own address.
    #[serde(skip)]
    pub tlb: Tlb,
    pub rng: u32,
    /// Samples sent to the I2S FIFO (16-bit stereo, 44.1 kHz), when `audio_on`.
    #[serde(skip)]
    pub audio: Vec<i16>,
    pub audio_on: bool,
    /// Executed instructions.
    pub insns: u64,
    /// Waiting for an interrupt (CP15 c7,c0,4).
    pub wfi: bool,
    pub pc: u32,
    /// Plain registers of blocks not modelled yet: they read back what was written.
    pub regs: BTreeMap<u32, u32>,
    pub floor: BTreeMap<u32, Touch>,
    pub log_floor: bool,
    pub reset_requested: bool,
}


/// A direct-mapped cache of page translations: (virtual page, physical page) per slot.
pub struct Tlb(Vec<(u32, u32)>);

const TLB_SLOTS: usize = 1024;
const TLB_EMPTY: u32 = u32::MAX;

impl Default for Tlb {
    fn default() -> Self {
        Tlb(vec![(TLB_EMPTY, 0); TLB_SLOTS])
    }
}

impl Tlb {
    #[inline(always)]
    fn get(&self, vpn: u32) -> Option<u32> {
        let (tag, pa) = self.0[vpn as usize % TLB_SLOTS];
        (tag == vpn).then_some(pa)
    }

    fn insert(&mut self, vpn: u32, pa: u32) {
        self.0[vpn as usize % TLB_SLOTS] = (vpn, pa);
    }

    fn clear(&mut self) {
        self.0.iter_mut().for_each(|e| e.0 = TLB_EMPTY);
    }
}

/// Physical RAM behind an address, as (in IRAM, offset).
#[inline(always)]
fn phys(a: u32) -> Option<(bool, usize)> {
    let s = a.wrapping_sub(SDRAM_BASE);
    if (s as usize) < SDRAM_SIZE {
        return Some((false, s as usize));
    }
    let u = a.wrapping_sub(0x8800_0000);
    if (u as usize) < SDRAM_SIZE {
        return Some((false, u as usize));
    }
    let i = a.wrapping_sub(IRAM_BASE);
    if (i as usize) < IRAM_SIZE {
        return Some((true, i as usize));
    }
    // IRAM0 also answers at 0, where the ARM926 takes its exceptions.
    if a < 0x2_0000 {
        return Some((true, a as usize));
    }
    None
}

#[inline(always)]
fn rd32(m: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([m[o], m[o + 1], m[o + 2], m[o + 3]])
}

#[inline(always)]
fn wr32(m: &mut [u8], o: usize, v: u32) {
    m[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

impl Bus {
    pub fn new() -> Self {
        let mut clk = [0u32; 0x20];
        clk[0x54 / 4] = 1; // RSTSR: power-on reset
        Bus {
            sdram: vec![0; SDRAM_SIZE],
            iram: vec![0; IRAM_SIZE],
            cp15: Cp15 { control: 0x0005_0078, ..Default::default() },
            vics: vic::Vics::new(),
            timer: timer::Timer::new(),
            clk,
            lcd: lcd::Lcd::new(),
            i2c: i2c::I2c::new(),
            dmac: [dma::Dmac::new(), dma::Dmac::new()],
            disp: disp::Disp::new(),
            wheel: wheel::Wheel::new(),
            sha1: sha1::Sha1::new(),
            aes: aes::Aes::new(),
            sm1: sm1::Sm1::new(),
            tlb: Tlb::default(),
            rng: 0x2545_f491,
            audio: Vec::new(),
            audio_on: false,
            insns: 0,
            wfi: false,
            pc: 0,
            regs: BTreeMap::new(),
            floor: BTreeMap::new(),
            log_floor: true,
            reset_requested: false,
        }
    }

    /// ECLK time now.
    #[inline]
    pub fn now(&self) -> f64 {
        self.insns as f64 / INSN_PER_ECLK
    }

    /// RAM behind an address: (which, offset).
    #[inline(always)]
    fn ram(&mut self, a: u32) -> Option<(&mut Vec<u8>, usize)> {
        let hit = match phys(a) {
            Some(p) => Some(p),
            // A game runs at 0x18000000: its pages hit the TLB on nearly every access, so look
            // there before the (cold) table walk.
            None if self.cp15.control & 1 != 0 && !(0x3800_0000..0x4000_0000).contains(&a) => match self.tlb.get(a >> 12) {
                Some(p) => phys(p | (a & 0xfff)),
                None => self.translate(a).and_then(phys),
            },
            None => None,
        };
        match hit {
            Some((false, o)) => Some((&mut self.sdram, o)),
            Some((true, o)) => Some((&mut self.iram, o)),
            None => None,
        }
    }

    /// Walk the page tables for an address that is not RAM as it stands. RetailOS maps nearly
    /// everything flat, which `phys` covers; what it maps elsewhere (a game at 0x18000000) is
    /// looked up here and cached by 4 KB page until the tables or the TLB change.
    #[cold]
    fn translate(&mut self, va: u32) -> Option<u32> {
        if self.cp15.control & 1 == 0 || (0x3800_0000..0x4000_0000).contains(&va) {
            return None;
        }
        if let Some(p) = self.tlb.get(va >> 12) {
            return Some(p | (va & 0xfff));
        }
        let rd = |bus: &Bus, pa: u32| -> Option<u32> {
            match phys(pa)? {
                (false, o) => Some(rd32(&bus.sdram, o)),
                (true, o) => Some(rd32(&bus.iram, o)),
            }
        };
        let l1 = rd(self, (self.cp15.ttb & 0xffff_c000) | ((va >> 20) << 2))?;
        let pa = match l1 & 3 {
            2 => (l1 & 0xfff0_0000) | (va & 0x000f_ffff),
            1 | 3 => {
                let l2a = if l1 & 3 == 1 {
                    (l1 & 0xffff_fc00) | (((va >> 12) & 0xff) << 2)
                } else {
                    (l1 & 0xffff_f000) | (((va >> 10) & 0x3ff) << 2)
                };
                let l2 = rd(self, l2a)?;
                match l2 & 3 {
                    1 => (l2 & 0xffff_0000) | (va & 0xffff),
                    2 => (l2 & 0xffff_f000) | (va & 0xfff),
                    3 => (l2 & 0xffff_fc00) | (va & 0x3ff),
                    _ => return None,
                }
            }
            _ => return None,
        };
        if l1 & 3 == 2 || l1 & 3 == 1 {
            self.tlb.insert(va >> 12, pa & !0xfff);
        }
        Some(pa)
    }

    pub fn peek32(&mut self, a: u32) -> u32 {
        match self.ram(a) {
            Some((m, o)) if o + 4 <= m.len() => rd32(m, o),
            _ => 0,
        }
    }

    pub fn poke32(&mut self, a: u32, v: u32) {
        if let Some((m, o)) = self.ram(a) {
            if o + 4 <= m.len() {
                wr32(m, o, v);
            }
        }
    }

    /// The picture the display pipe sends to the panel now, RGB565.
    pub fn screen(&mut self) -> Vec<u16> {
        let mut fb = vec![0u16; lcd::W * lcd::H];
        let d = std::mem::replace(&mut self.disp, disp::Disp { reg: Vec::new() });
        d.compose(&mut fb, lcd::W, lcd::H, &mut |a| self.peek8(a));
        self.disp = d;
        fb
    }

    pub fn peek8(&mut self, a: u32) -> u8 {
        match self.ram(a) {
            Some((m, o)) if o < m.len() => m[o],
            _ => 0,
        }
    }

    pub fn poke8(&mut self, a: u32, v: u8) {
        if let Some((m, o)) = self.ram(a) {
            if o < m.len() {
                m[o] = v;
            }
        }
    }

    pub fn load(&mut self, a: u32, data: &[u8]) {
        for (i, b) in data.iter().enumerate() {
            if let Some((m, o)) = self.ram(a + i as u32) {
                m[o] = *b;
            }
        }
    }

    fn touch(&mut self, a: u32, write: bool, v: u32) {
        let pc = self.pc;
        let t = self.floor.entry(a).or_default();
        if write {
            t.writes += 1
        } else {
            t.reads += 1
        }
        t.last_pc = pc;
        t.last_val = v;
        if self.log_floor && t.reads + t.writes <= 3 {
            log::debug!("io {} {:08x} = {:08x} pc {:08x}", if write { "W" } else { "R" }, a, v, pc);
        }
    }

    fn io_read(&mut self, a: u32) -> u32 {
        let now = self.now();
        match a & 0xfff0_0000 {
            0x38e0_0000 => {
                let n = ((a >> 12) & 0xf) as usize;
                if n < 2 {
                    return self.vics.read(n, a & 0xfff);
                }
            }
            0x3c70_0000 => return self.timer.read(a & 0xfff, now),
            0x3830_0000 => return self.lcd.read(a & 0xff),
            0x3c60_0000 => return self.i2c.read(a & 0xff),
            0x3890_0000 => return self.disp.read(a & 0xfff),
            0x3c20_0000 => {
                if a & 0xfff == 0x18 {
                    log::debug!("wheel fifo read pc {:08x}", self.pc);
                }
                return self.wheel.read(a & 0xfff);
            }
            0x3800_0000 => return self.sha1.read(a & 0xff),
            0x38c0_0000 => return self.aes.read(a & 0xff),
            0x3850_0000 => return self.sm1.read(a & 0xfffff),
            // RNG: always has a number ready.
            0x3c10_0000 => match a & 0xff {
                0x00 => return 1,
                0x04 => {
                    let mut x = self.rng;
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    self.rng = x;
                    return x;
                }
                _ => {}
            },
            // I2SCLKCON: bit 1 reports the I2S clock stopped once bit 0 has turned it off. The
            // audio driver waits for it when it shuts the I2S down, as a game does when it quits.
            0x3ca0_0000 if a & 0xfff == 0 => {
                let v = self.regs.get(&a).copied().unwrap_or(0);
                return (v & !2) | if v & 1 == 0 { 2 } else { 0 };
            }
            0x3820_0000 => return self.dmac[0].read(a & 0xfff),
            0x3990_0000 => return self.dmac[1].read(a & 0xfff),
            0x3c50_0000 => {
                let o = (a & 0xfff) as usize;
                if o == 0x40 {
                    // PLLLOCK: every PLL whose PLLMODE bit is set is locked.
                    let mode = self.clk[0x44 / 4];
                    let mut lock = 0;
                    for n in 0..3 {
                        if mode & (1 << n) != 0 {
                            lock |= (1 << n) | (1 << (4 + n));
                        }
                    }
                    return lock;
                }
                if o < 0x80 {
                    return self.clk[o / 4];
                }
            }
            _ => {}
        }
        let v = self.regs.get(&a).copied().unwrap_or(0);
        self.touch(a, false, v);
        v
    }

    fn io_write(&mut self, a: u32, v: u32) {
        let now = self.now();
        match a & 0xfff0_0000 {
            0x38e0_0000 => {
                let n = ((a >> 12) & 0xf) as usize;
                if n < 2 {
                    self.vics.write(n, a & 0xfff, v);
                    return;
                }
            }
            0x3c70_0000 => {
                self.timer.write(a & 0xfff, v, now);
                return;
            }
            0x3c60_0000 => {
                self.i2c.write(a & 0xff, v, now);
                return;
            }
            0x3830_0000 => {
                log::debug!("lcd W {:02x} = {:08x} pc {:08x}", a & 0xff, v, self.pc);
                self.lcd.write(a & 0xff, v);
                return;
            }
            0x3890_0000 => {
                let o = a & 0xfff;
                if o < 0x58 || (o - 0x58) % 0x18 == 4 {
                    if self.disp.reg[o as usize / 4] != v {
                        log::debug!("disp W {:03x} = {:08x} pc {:08x}", o, v, self.pc);
                    }
                }
                self.disp.write(a & 0xfff, v);
                return;
            }
            0x3c20_0000 => {
                self.wheel.write(a & 0xfff, v);
                return;
            }
            0x3850_0000 => {
                log::debug!("sm1 W {:05x} = {:08x} pc {:08x}", a & 0xfffff, v, self.pc);
                self.sm1.write(a & 0xfffff, v);
                return;
            }
            0x38c0_0000 => {
                if self.aes.write(a & 0xff, v) {
                    let mut e = std::mem::replace(&mut self.aes, aes::Aes::new());
                    let out = e.run(&mut |x| self.peek8(x));
                    self.aes = e;
                    if let Some((dst, data)) = out {
                        for (i, b) in data.iter().enumerate() {
                            self.poke8(dst.wrapping_add(i as u32), *b);
                        }
                    }
                }
                return;
            }
            0x3800_0000 => {
                if self.sha1.write(a & 0xff, v) {
                    let mut s = std::mem::replace(&mut self.sha1, sha1::Sha1::new());
                    s.run(&mut |x| self.peek8(x));
                    self.sha1 = s;
                }
                return;
            }
            0x3820_0000 | 0x3990_0000 => {
                let d = if a & 0xfff0_0000 == 0x3820_0000 { 0 } else { 1 };
                if let Some(ch) = self.dmac[d].write(a & 0xfff, v, now) {
                    let c = &self.dmac[d].chans[ch];
                    log::debug!(
                        "dmac{} ch{} start {:08x} -> {:08x} lli {:08x} ctl {:08x} cfg {:08x} pc {:08x}",
                        d, ch, c.src, c.dst, c.lli, c.control, c.config, self.pc
                    );
                }
                return;
            }
            0x3c50_0000 => {
                let o = (a & 0xfff) as usize;
                match o {
                    0x50 if v != 0 => {
                        log::warn!("software reset (SWRCON {:#x}) pc {:08x}", v, self.pc);
                        self.reset_requested = true;
                    }
                    0x54 => self.clk[o / 4] &= !v,
                    0x40 => {}
                    _ if o < 0x80 => self.clk[o / 4] = v,
                    _ => {}
                }
                return;
            }
            _ => {}
        }
        self.regs.insert(a, v);
        self.touch(a, true, v);
    }

    pub fn update_irqs(&mut self) {
        let (t16, t32) = self.timer.irq();
        self.vics.set_line(IRQ_TIMER, t16);
        self.vics.set_line(IRQ_TIMER32, t32);
        let i = self.i2c.irq();
        self.vics.set_line(IRQ_I2C0, i);
        let (d0, d1) = (self.dmac[0].irq(), self.dmac[1].irq());
        self.vics.set_line(IRQ_DMAC0, d0);
        self.vics.set_line(IRQ_DMAC1, d1);
        let w = self.wheel.irq();
        self.vics.set_line(IRQ_WHEEL, w);
    }

    /// The next time (ECLK) anything wants the CPU.
    pub fn next_event(&self) -> f64 {
        self.timer
            .next_event()
            .min(self.i2c.next_event())
            .min(self.dmac[0].next_event())
            .min(self.dmac[1].next_event())
            .min(self.wheel.next_event())
    }

    /// Finish the memory-to-memory DMA transfers that are due, following their linked lists.
    pub fn advance_dma(&mut self, now: f64) {
        for d in 0..2 {
            for ch in 0..8 {
                match self.dmac[d].chans[ch].due {
                    Some(t) if now >= t => {}
                    _ => continue,
                }
                self.dmac[d].chans[ch].due = None;
                // One linked-list item per event, so circular lists play out in time.
                {
                    let c = &self.dmac[d].chans[ch];
                    let (mut src, mut dst, ctl, lli) = (c.src, c.dst, c.control, c.lli);
                    let c_src_start = src;
                    let sw = 1u32 << ((ctl >> 18) & 7);
                    let dw = 1u32 << ((ctl >> 21) & 7);
                    let bytes = (ctl & 0xfff) * sw;
                    for i in 0..bytes {
                        let b = self.peek8(src);
                        self.poke8(dst, b);
                        let _ = i;
                        if ctl & (1 << 26) != 0 {
                            src = src.wrapping_add(1);
                        } else if (i + 1) % sw == 0 {
                            src = src.wrapping_sub(sw - 1);
                        } else {
                            src = src.wrapping_add(1);
                        }
                        if ctl & (1 << 27) != 0 {
                            dst = dst.wrapping_add(1);
                        } else if (i + 1) % dw == 0 {
                            dst = dst.wrapping_sub(dw - 1);
                        } else {
                            dst = dst.wrapping_add(1);
                        }
                    }
                    if ctl & (1 << 31) != 0 {
                        self.dmac[d].tc |= 1 << ch;
                    }
                    if dst & 0xfff0_0000 == 0x3ca0_0000 && self.audio_on {
                        let a = c_src_start;
                        for k in 0..bytes / 2 {
                            let v = self.peek8(a + 2 * k) as u16 | (self.peek8(a + 2 * k + 1) as u16) << 8;
                            self.audio.push(v as i16);
                        }
                    }
                    if lli & !3 == 0 {
                        let c = &mut self.dmac[d].chans[ch];
                        c.src = src;
                        c.dst = dst;
                        c.control &= !0xfff;
                        c.config &= !1;
                        continue;
                    }
                    let l = lli & !3;
                    let (s, t, n, k) = (self.peek32(l), self.peek32(l + 4), self.peek32(l + 8), self.peek32(l + 12));
                    let c = &mut self.dmac[d].chans[ch];
                    c.src = s;
                    c.dst = t;
                    c.lli = n;
                    c.control = k;
                    let bytes = (k & 0xfff) << ((k >> 18) & 7);
                    c.due = Some(now + dma::Dmac::duration(t, bytes));
                }
            }
        }
    }
}

impl Memory for Bus {
    #[inline(always)]
    fn r8(&mut self, a: u32) -> u8 {
        if let Some((m, o)) = self.ram(a) {
            return m[o];
        }
        (self.io_read(a & !3) >> ((a & 3) * 8)) as u8
    }
    #[inline(always)]
    fn r16(&mut self, a: u32) -> u16 {
        if let Some((m, o)) = self.ram(a) {
            return u16::from_le_bytes([m[o], m[o + 1]]);
        }
        (self.io_read(a & !3) >> ((a & 2) * 8)) as u16
    }
    #[inline(always)]
    fn r32(&mut self, a: u32) -> u32 {
        if let Some((m, o)) = self.ram(a) {
            return rd32(m, o);
        }
        self.io_read(a)
    }
    #[inline(always)]
    fn w8(&mut self, a: u32, v: u8) {
        if let Some((m, o)) = self.ram(a) {
            m[o] = v;
            return;
        }
        self.io_write(a, v as u32)
    }
    #[inline(always)]
    fn w16(&mut self, a: u32, v: u16) {
        if let Some((m, o)) = self.ram(a) {
            m[o..o + 2].copy_from_slice(&v.to_le_bytes());
            return;
        }
        self.io_write(a, v as u32)
    }
    #[inline(always)]
    fn w32(&mut self, a: u32, v: u32) {
        if let Some((m, o)) = self.ram(a) {
            wr32(m, o, v);
            return;
        }
        self.io_write(a, v)
    }

    fn coproc(&mut self, write: bool, cp: u32, op1: u32, crn: u32, crm: u32, op2: u32, val: u32) -> u32 {
        if cp != 15 {
            log::debug!("coprocessor p{} access pc {:08x}", cp, self.pc);
            return 0;
        }
        let c = &mut self.cp15;
        if write {
            match (crn, crm, op2) {
                (1, 0, 0) => {
                    if (val ^ c.control) & 1 != 0 {
                        log::info!("MMU {} (TTB {:08x}) pc {:08x}", if val & 1 != 0 { "on" } else { "off" }, c.ttb, self.pc);
                    }
                    c.control = val;
                }
                (2, 0, 0) => {
                    c.ttb = val;
                    self.tlb.clear();
                }
                (3, 0, 0) => c.dacr = val,
                (5, 0, 0) => c.fsr = val,
                (6, 0, 0) => c.far = val,
                (7, 0, 4) => self.wfi = true,
                (8, _, _) => self.tlb.clear(),
                (7, _, _) => {}
                (13, 0, 0) => c.pid = val,
                _ => {
                    c.other.insert((op1, crn, crm, op2), val);
                }
            }
            0
        } else {
            match (crn, crm, op2) {
                (0, 0, 0) => 0x4106_9265, // ARM926EJ-S r0p5
                (0, 0, 1) => 0x1d15_2152, // 16 KB I and D caches
                (0, 0, 2) => 0,           // no TCM
                (1, 0, 0) => c.control,
                (2, 0, 0) => c.ttb,
                (3, 0, 0) => c.dacr,
                (5, 0, 0) => c.fsr,
                (6, 0, 0) => c.far,
                // Test and clean the D cache: always clean.
                (7, 10, 3) | (7, 14, 3) => 1 << 30,
                (13, 0, 0) => c.pid,
                _ => c.other.get(&(op1, crn, crm, op2)).copied().unwrap_or(0),
            }
        }
    }
}

pub struct Machine {
    pub cpu: Cpu,
    pub bus: Bus,
    /// Program counter samples, for finding where the firmware spends its time.
    pub pc_hist: BTreeMap<u32, u64>,
    pub sample: bool,
    /// First time each 64-byte block of code ran (insn count), when set.
    pub first_seen: Option<BTreeMap<u32, u64>>,
    pub disk: Option<disk::Disk>,
    /// Program counters to log the registers at.
    pub watch: Vec<u32>,
}

/// Bumped whenever the machine's state changes shape, so an old snapshot is refused, not misread.
const SNAPSHOT_VERSION: u32 = 2;

/// RetailOS 1.1.3's ANDCall dispatcher (see disk.rs).
pub const AND_CALL: u32 = 0x0801_7ff8;
/// The return of RetailOS 1.1.3's wheel-to-rows accumulator (0x081ab050; r0 holds the rows,
/// r4 the accumulator), where [`wheel::Wheel::menu_rows`] answers instead.
const WHEEL_ROWS_RET: u32 = 0x081a_b07c;
/// FairPlay's eApp open and decrypt in RetailOS 1.1.3 (see [`Machine::plain_eapp`]).
const FP_EAPP_OPEN: u32 = 0x082b_7508;
const FP_DECRYPT: u32 = 0x0805_0bbc;
const FP_CLOSE: u32 = 0x0832_bf48;
/// The handle `plain_eapp` gives a decrypted executable: not an address the firmware allocates.
const PLAIN_HANDLE: u32 = 0x504c_4149;
/// The first eight bytes of every eApp: the magic and its load address.
const EAPP_MAGIC: [u8; 8] = [0x65, 0x61, 0x70, 0x70, 0x00, 0x10, 0x00, 0x10];
/// The accumulator's remainder of wheel travel short of a row.
const WHEEL_ROWS_REMAINDER: u32 = 0x14;

impl Machine {
    pub fn new() -> Self {
        Machine { cpu: Cpu::new(), bus: Bus::new(), pc_hist: BTreeMap::new(), sample: false, first_seen: None, disk: None, watch: Vec::new() }
    }

    /// Put the decrypted `osos` image where the bootloader leaves it and reproduce what the boot
    /// ROM and bootloader leave behind. `guid` is the player's FireWire GUID, which the boot ROM
    /// reads from the SysCfg and RetailOS takes as the device's identity: its USB serial and the
    /// key of FairPlay's keystore (`iPod_Control/iTunes/IC-Info.sidb`), so a keystore made for
    /// this GUID unlocks the games bought for it.
    pub fn boot_osos(&mut self, osos: &[u8], guid: [u8; 8]) {
        self.bus.load(SDRAM_BASE, osos);
        // The SYSINFO block the boot ROM leaves at the top of IRAM, found through the pointer
        // at 0x2203ff1c tagged 'IsyS' (as on the classic 6G).
        let bootinfo = 0x2203_ff00u32;
        let sysinfo = bootinfo - 0x120;
        for o in (0..0x220).step_by(4) {
            self.bus.poke32(sysinfo + o, 0);
        }
        // RetailOS copies the block (0x0835c250) and reads the GUID at +0x38 last byte first.
        for (i, b) in guid.iter().rev().enumerate() {
            self.bus.poke8(sysinfo + 0x38 + i as u32, *b);
        }
        self.bus.poke32(sysinfo + 0x84, 0x0014_0000); // hardware ID: the nano 3G is 0x14
        self.bus.poke32(sysinfo + 0xe0, SDRAM_SIZE as u32);
        self.bus.poke32(sysinfo + 0xe4, SDRAM_BASE);
        self.bus.poke32(bootinfo + 0x18, 0x5379_7349);
        self.bus.poke32(bootinfo + 0x1c, sysinfo);
        // Timer E at 1 MHz, free-running, as the bootloader leaves it.
        let now = self.bus.now();
        self.bus.timer.write(0xa0, (4 << 8) | (1 << 6), now);
        self.bus.timer.write(0xb0, 11, now);
        self.bus.timer.write(0xa8, 0xffff_ffff, now);
        self.bus.timer.write(0xa4, 3, now);
        self.cpu = Cpu::new();
        self.cpu.reg_set(Mode::Supervisor, reg::SP, IRAM_BASE + 0x2_0000);
        self.cpu.reg_set(Mode::Supervisor, reg::PC, SDRAM_BASE);
    }

    /// The whole machine but its disk, for parking a session: the disk image carries on as it
    /// is, so a snapshot only pairs with the disk it was taken beside.
    pub fn snapshot(&self) -> Vec<u8> {
        bincode::serialize(&(SNAPSHOT_VERSION, &self.cpu, &self.bus)).expect("the machine serialises")
    }

    /// Restore a [`Machine::snapshot`]; false (and nothing changed) if it does not read.
    pub fn restore(&mut self, b: &[u8]) -> bool {
        match bincode::deserialize::<(u32, Cpu, Bus)>(b) {
            Ok((SNAPSHOT_VERSION, cpu, bus)) => {
                self.cpu = cpu;
                self.bus = bus;
                true
            }
            _ => false,
        }
    }

    /// Run about `n` instructions.
    pub fn run(&mut self, n: u64) {
        let end = self.bus.insns + n;
        while self.bus.insns < end {
            if self.bus.wfi {
                // Sleep until the next event.
                let t = self.bus.next_event();
                if t.is_finite() {
                    let target = (t * INSN_PER_ECLK).ceil() as u64;
                    self.bus.insns = self.bus.insns.max(target.min(end));
                } else {
                    self.bus.insns = end;
                }
                self.tick();
                if self.bus.vics.irq() {
                    self.bus.wfi = false;
                    // The interrupt is taken with the PC after the WFI.
                    self.take_irq();
                }
                continue;
            }
            let batch = 64.min(end - self.bus.insns);
            for _ in 0..batch {
                self.bus.pc = self.cpu.pc();
                if !self.watch.is_empty() && self.watch.contains(&self.bus.pc) {
                    let md = self.cpu.mode();
                    let r: Vec<String> = (0..16).map(|i| format!("{:08x}", self.cpu.reg_get(md, i as u8))).collect();
                    // N3G_WATCH_MEM=ADDR also shows the eight words there.
                    let mem = std::env::var("N3G_WATCH_MEM")
                        .ok()
                        .and_then(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok())
                        .map(|a| (0..8).map(|i| format!("{:08x}", self.bus.peek32(a + 4 * i))).collect::<Vec<_>>().join(" "))
                        .unwrap_or_default();
                    log::warn!("@{:08x} [{:.3}s] {} | {}", self.bus.pc, self.bus.now() / 12e6, r.join(" "), mem);
                }
                if self.bus.pc == AND_CALL && !self.cpu.thumb_mode() {
                    self.and_call();
                    continue;
                }
                if self.bus.pc == WHEEL_ROWS_RET && !self.cpu.thumb_mode() {
                    self.wheel_rows();
                }
                if (self.bus.pc == FP_EAPP_OPEN || self.bus.pc == FP_DECRYPT || self.bus.pc == FP_CLOSE) && !self.cpu.thumb_mode() && self.plain_eapp() {
                    continue;
                }
                if let Some(f) = self.first_seen.as_mut() {
                    let n = self.bus.insns;
                    f.entry(self.bus.pc >> 6).or_insert(n);
                }
                self.cpu.step(&mut self.bus);
                if self.cpu.semihost {
                    self.cpu.semihost = false;
                    self.semihost();
                }
            }
            self.bus.insns += batch;
            if self.sample {
                *self.pc_hist.entry(self.cpu.pc()).or_default() += 1;
            }
            self.tick();
            if self.bus.vics.irq() {
                self.take_irq();
            }
        }
    }

    fn tick(&mut self) {
        let now = self.bus.now();
        self.bus.timer.advance(now);
        self.bus.i2c.advance(now);
        self.bus.advance_dma(now);
        self.bus.wheel.advance(now);
        self.bus.update_irqs();
        self.cpu.vector_base = if self.bus.cp15.control & (1 << 13) != 0 { 0xffff_0000 } else { 0 };
    }

    fn take_irq(&mut self) {
        if self.cpu.irq_enable() {
            self.cpu.exception(Exception::Interrupt);
            self.bus.wfi = false;
        }
    }

    /// While the wheel model scrolls a menu, report the rows it turned, and drop the travel the
    /// accumulator carried so it adds nothing later.
    fn wheel_rows(&mut self) {
        if let Some(rows) = self.bus.wheel.menu_rows() {
            let m = self.cpu.mode();
            let acc = self.cpu.reg_get(m, 4);
            log::debug!(target: "rows", "[{:.3}s] rows {} (accumulator said {})", self.bus.now() / 12e6, rows, self.cpu.reg_get(m, 0) as i32);
            self.cpu.reg_set(m, 0, rows as u32);
            self.bus.poke32(acc + WHEEL_ROWS_REMAINDER, 0);
        }
    }

    /// Let RetailOS launch a game whose executable is already decrypted.
    ///
    /// Before it runs a title, the launcher checks every manifest file marked `Verify` with
    /// FairPlay's `eapp_open(ctx, data, len, digest, sinf, sinf_len, &handle)` (no `.sinf` and no
    /// handle: only the keyed digest is compared), then opens the executable with its `.sinf`,
    /// decrypts it with `decrypt(handle, in, out, len)` and frees the handle with `close(handle)`.
    /// A decrypted eApp fails the digest (-42022) and has nothing to decrypt, so for data that
    /// already starts with the eApp header `eapp_open` succeeds with a marker handle, `decrypt`
    /// copies through and `close` does nothing. Anything else, including encrypted executables,
    /// goes to the firmware's own code.
    fn plain_eapp(&mut self) -> bool {
        let m = self.cpu.mode();
        let r = |c: &Cpu, i: u8| c.reg_get(m, i);
        let (r0, r1, r2, r3) = (r(&self.cpu, 0), r(&self.cpu, 1), r(&self.cpu, 2), r(&self.cpu, 3));
        if self.bus.pc == FP_EAPP_OPEN {
            let magic: Vec<u8> = (0..8).map(|i| self.bus.peek8(r1.wrapping_add(i))).collect();
            if r2 < 0x28 || magic != EAPP_MAGIC {
                return false;
            }
            let sp = r(&self.cpu, reg::SP);
            let handle = self.bus.peek32(sp + 8);
            if handle != 0 {
                self.bus.poke32(handle, PLAIN_HANDLE);
            }
            log::info!("plain eApp of {} bytes: {}", r2, if handle != 0 { "opened" } else { "digest accepted" });
        } else if r0 != PLAIN_HANDLE {
            return false;
        } else if self.bus.pc == FP_DECRYPT {
            if r1 != r2 {
                for i in 0..r3 {
                    let b = self.bus.peek8(r1.wrapping_add(i));
                    self.bus.poke8(r2.wrapping_add(i), b);
                }
            }
        }
        let lr = r(&self.cpu, reg::LR);
        self.cpu.reg_set(m, 0, 0);
        self.cpu.reg_set(m, reg::PC, lr);
        self.bus.insns += 1;
        true
    }

    /// Answer an ANDCall from the disk image and return to the caller.
    fn and_call(&mut self) {
        let m = self.cpu.mode();
        let op = self.cpu.reg_get(m, 0);
        let args = self.cpu.reg_get(m, 1);
        let arg = |bus: &mut Bus, i: u32| bus.peek32(args.wrapping_add(4 * i));
        let ok = match op {
            // FTL_Open: report the geometry.
            0x70 => {
                let (pn, psize) = (arg(&mut self.bus, 0), arg(&mut self.bus, 1));
                let n = self.disk.as_ref().map_or(0, |d| d.sectors);
                self.bus.poke32(pn, n);
                self.bus.poke32(psize, disk::SECTOR as u32);
                log::info!("ANDCall open: {} sectors of {}", n, disk::SECTOR);
                self.disk.is_some()
            }
            // FTL_Read(lba, count, buf) and FTL_Write(lba, count, buf).
            0x65 | 0x64 => {
                let (lba, n, buf) = (arg(&mut self.bus, 0), arg(&mut self.bus, 1), arg(&mut self.bus, 2));
                log::debug!("ANDCall {} lba {:#x} n {} buf {:08x}", if op == 0x65 { "read" } else { "write" }, lba, n, buf);
                let mut data = vec![0u8; n as usize * disk::SECTOR];
                match self.disk.as_mut() {
                    Some(d) if op == 0x65 => {
                        let ok = d.read(lba, &mut data);
                        for (i, b) in data.iter().enumerate() {
                            self.bus.poke8(buf.wrapping_add(i as u32), *b);
                        }
                        ok
                    }
                    Some(d) => {
                        for (i, b) in data.iter_mut().enumerate() {
                            *b = self.bus.peek8(buf.wrapping_add(i as u32));
                        }
                        d.write(lba, &data)
                    }
                    None => false,
                }
            }
            // Flush and the other housekeeping calls: nothing to do.
            0x74 | 0x71 | 0x73 => true,
            _ => {
                log::warn!(
                    "ANDCall {:#x} args {:08x} [{:08x} {:08x} {:08x}] from {:08x}",
                    op,
                    args,
                    arg(&mut self.bus, 0),
                    arg(&mut self.bus, 1),
                    arg(&mut self.bus, 2),
                    self.cpu.reg_get(m, reg::LR)
                );
                false
            }
        };
        log::debug!("ANDCall {:#x} -> {}", op, ok);
        let lr = self.cpu.reg_get(m, reg::LR);
        self.cpu.reg_set(m, 0, if ok { 0 } else { 1 });
        self.cpu.reg_set(m, reg::PC, lr);
        self.bus.insns += 1;
    }

    fn semihost(&mut self) {
        let op = self.cpu.reg_get(self.cpu.mode(), 0);
        let arg = self.cpu.reg_get(self.cpu.mode(), 1);
        match op {
            3 => print!("{}", self.bus.peek32(arg) as u8 as char),
            4 => {
                let mut s = Vec::new();
                for i in 0..4096 {
                    let b = (self.bus.peek32(arg + i) & 0xff) as u8;
                    if b == 0 {
                        break;
                    }
                    s.push(b);
                }
                print!("{}", String::from_utf8_lossy(&s));
            }
            _ => log::debug!("semihosting call {:#x} ({:#x})", op, arg),
        }
        self.cpu.reg_set(self.cpu.mode(), 0, 0);
    }
}
