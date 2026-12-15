//! The S5L8702 timer block at 0x3C700000: four 16-bit timers (A..D, at 0x00) and four
//! 32-bit ones (E..H, at 0xA0), each CON/CMD/DATA0/DATA1/PRE/CNT, and TSTAT at 0x118 for the
//! 32-bit ones' interrupt status. Register layout and clocks as modelled by qemu-ipod-classic
//! (`hw/arm/ipod_classic/ipod_classic_timer.c`).
//!
//! Time is counted in ECLK ticks (12 MHz) by the machine; a channel is evaluated lazily.

pub const ECLK_HZ: f64 = 12_000_000.0;

#[derive(Clone, Default)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Chan {
    pub con: u32,
    pub cmd: u32,
    pub data0: u32,
    pub data1: u32,
    pub pre: u32,
    /// ECLK time the current period run started from.
    start: f64,
    /// ECLK ticks per channel tick.
    tick: f64,
    limit: u64,
    running: bool,
    /// The next ECLK time this channel wraps.
    pub next: f64,
}

#[derive(Clone)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Timer {
    pub ch: [Chan; 8],
    pub tstat: u32,
}

fn is32(i: usize) -> bool {
    i >= 4
}

impl Timer {
    pub fn new() -> Self {
        Timer { ch: Default::default(), tstat: 0 }
    }

    fn freq_tick(c: &Chan, i: usize) -> f64 {
        let cs = (c.con >> 8) & 7;
        let (base, div) = match cs {
            0 => (ECLK_HZ, 2.0),
            1 => (ECLK_HZ, 4.0),
            2 => (ECLK_HZ, 16.0),
            3 => (ECLK_HZ, 64.0),
            4 | 5 => (ECLK_HZ, 1.0),
            _ => (32768.0, 1.0),
        };
        let _ = i;
        let f = base / div / (c.pre as f64 + 1.0);
        ECLK_HZ / f
    }

    fn reload(&mut self, i: usize, now: f64) {
        let c = &mut self.ch[i];
        c.tick = Self::freq_tick(c, i);
        c.limit = if c.data0 == 0 { if is32(i) { 1 << 32 } else { 1 << 16 } } else { c.data0 as u64 };
        c.start = now;
        c.running = c.cmd & 1 != 0;
        c.next = if c.running { now + c.limit as f64 * c.tick } else { f64::INFINITY };
    }

    fn status(&self, i: usize) -> u32 {
        if is32(i) {
            (self.tstat >> (24 - 8 * (i - 4))) & 7
        } else {
            (self.ch[i].con >> 16) & 7
        }
    }

    fn set_int0(&mut self, i: usize) {
        if is32(i) {
            self.tstat |= 1 << (24 - 8 * (i - 4));
        } else {
            self.ch[i].con |= 1 << 16;
        }
    }

    /// Advance to `now`, raising the interrupts of every channel that wrapped.
    pub fn advance(&mut self, now: f64) {
        for i in 0..8 {
            if !self.ch[i].running {
                continue;
            }
            if now >= self.ch[i].next {
                let c = &mut self.ch[i];
                let per = c.limit as f64 * c.tick;
                let n = ((now - c.next) / per).floor() + 1.0;
                c.next += n * per;
                self.set_int0(i);
            }
        }
    }

    /// The earliest wrap of any running channel whose interrupt is enabled.
    pub fn next_event(&self) -> f64 {
        let mut t = f64::INFINITY;
        for c in &self.ch {
            if c.running && (c.con >> 12) & 7 != 0 && c.next < t {
                t = c.next;
            }
        }
        t
    }

    /// (16-bit line, 32-bit line).
    pub fn irq(&self) -> (bool, bool) {
        let (mut a, mut b) = (false, false);
        for i in 0..8 {
            if self.status(i) & (self.ch[i].con >> 12) & 7 != 0 {
                if is32(i) {
                    b = true
                } else {
                    a = true
                }
            }
        }
        (a, b)
    }

    fn decode(off: u32) -> Option<(usize, u32)> {
        if off < 0x80 {
            return Some(((off / 0x20) as usize, off % 0x20));
        }
        if (0xa0..0x120).contains(&off) && off != 0x118 {
            return Some((4 + ((off - 0xa0) / 0x20) as usize, (off - 0xa0) % 0x20));
        }
        None
    }

    pub fn read(&self, off: u32, now: f64) -> u32 {
        if off == 0x118 {
            return self.tstat;
        }
        let Some((i, r)) = Self::decode(off) else { return 0 };
        let c = &self.ch[i];
        match r {
            0x00 => c.con,
            0x04 => c.cmd,
            0x08 => c.data0,
            0x0c => c.data1,
            0x10 => c.pre,
            0x14 => {
                if !c.running || c.tick == 0.0 {
                    return 0;
                }
                let ticks = ((now - c.start) / c.tick) as u64;
                (ticks % c.limit) as u32
            }
            _ => 0,
        }
    }

    pub fn write(&mut self, off: u32, v: u32, now: f64) {
        if off == 0x118 {
            self.tstat &= !v;
            return;
        }
        let Some((i, r)) = Self::decode(off) else { return };
        match r {
            0x00 => {
                let st = 7 << 16;
                let kept = self.ch[i].con & st & !v;
                let old = self.ch[i].con & !st;
                let new = v & !st;
                self.ch[i].con = new | if is32(i) { 0 } else { kept };
                if new != old {
                    self.reload(i, now);
                }
            }
            0x04 => {
                self.ch[i].cmd = v;
                if v & 2 != 0 {
                    self.reload(i, now);
                } else {
                    let was = self.ch[i].running;
                    let run = v & 1 != 0;
                    if run && !was {
                        self.reload(i, now);
                    } else if !run {
                        self.ch[i].running = false;
                        self.ch[i].next = f64::INFINITY;
                    }
                }
            }
            0x08 => {
                self.ch[i].data0 = v;
                self.reload(i, now);
            }
            0x0c => self.ch[i].data1 = v,
            0x10 => {
                self.ch[i].pre = v;
                self.reload(i, now);
            }
            _ => {}
        }
    }
}
