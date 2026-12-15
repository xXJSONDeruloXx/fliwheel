//! The S5L8702 I2C master (0x3C600000) and what hangs off it: the PCF50635-class power
//! management unit at 0x73 (written 0xE6), whose battery, charger, hold switch and clock the
//! firmware reads. Register semantics follow qemu-ipod-classic's I2C and PMU models.

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
pub struct Pmu {
    pub reg: [u8; 256],
    addr: u8,
    addr_pending: bool,
    /// Battery ADC reading, 10 bits.
    pub battery: u32,
    /// Charger present (USB power).
    pub charging: bool,
    /// The hold switch is on.
    pub hold: bool,
    /// Seconds added to the host clock.
    pub clock_offset: i64,
}

fn civil(days: i64) -> (i64, u32, u32) {
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

impl Pmu {
    pub fn new() -> Self {
        let mut p = Pmu { reg: [0; 256], addr: 0, addr_pending: false, battery: 844, charging: false, hold: false, clock_offset: 0 };
        p.adc();
        p
    }

    fn adc(&mut self) {
        let raw = self.battery.min(1023);
        self.reg[0x55] = (raw >> 2) as u8;
        self.reg[0x56] = 0;
        self.reg[0x57] = 0x80 | (raw & 3) as u8;
    }

    fn adc_channel(&self, _ch: u8) -> u32 {
        self.battery.min(1023)
    }

    fn rtc(&self, i: u8) -> u8 {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + self.clock_offset;
        let days = t.div_euclid(86_400);
        let s = t.rem_euclid(86_400);
        let (y, m, d) = civil(days);
        let wday = (days + 4).rem_euclid(7);
        let v = match i {
            0 => s % 60,
            1 => s / 60 % 60,
            2 => s / 3600,
            3 => wday,
            4 => d as i64,
            5 => m as i64,
            _ => y % 100,
        } as u8;
        ((v / 10) << 4) | (v % 10)
    }

    fn read_reg(&mut self, a: u8) -> u8 {
        log::debug!("pmu read {:#04x}", a);
        match a {
            0x02..=0x06 | 0x85 => {
                let v = self.reg[a as usize];
                self.reg[a as usize] = 0;
                v
            }
            0x87 => if self.hold { 0 } else { 0x02 },
            0x12 => 0xe1,
            0x4b => if self.charging { 0x03 } else { 0 },
            0x59..=0x5f => self.rtc(a - 0x59),
            _ => self.reg[a as usize],
        }
    }

    fn write_reg(&mut self, a: u8, v: u8) {
        log::debug!("pmu write {:#04x} = {:#04x}", a, v);
        match a {
            0x02..=0x06 | 0x85 => {}
            0x54 => {
                self.reg[a as usize] = v;
                if v & 1 != 0 {
                    self.adc();
                }
            }
            // The nano 3G PMU's manual ADC: the channel in the low bits, bit 3 starts a
            // conversion and clears when it is done, the 10-bit result in 0x32 (high 8) and 0x31.
            0x30 => {
                let raw = self.adc_channel(v & 0x37);
                log::debug!("pmu adc {:#04x} -> {}", v, raw);
                self.reg[0x30] = v & !8;
                self.reg[0x32] = (raw >> 2) as u8;
                self.reg[0x31] = (raw & 3) as u8;
            }
            _ => self.reg[a as usize] = v,
        }
    }

    fn start_send(&mut self) {
        self.addr_pending = true;
    }

    fn send(&mut self, b: u8) {
        if self.addr_pending {
            self.addr = b;
            self.addr_pending = false;
        } else {
            self.write_reg(self.addr, b);
            self.addr = self.addr.wrapping_add(1);
        }
    }

    fn recv(&mut self) -> u8 {
        let v = self.read_reg(self.addr);
        self.addr = self.addr.wrapping_add(1);
        v
    }
}

#[derive(Clone)]
pub struct I2c {
    pub con: u32,
    pub stat: u32,
    pub add: u32,
    pub ds: u32,
    pub u14: u32,
    pub u18: u32,
    pub stat2: u32,
    byte_done: bool,
    /// When the byte on the wire finishes (ECLK), and whether it was a START.
    pub pending: Option<(f64, bool)>,
    now: f64,
    /// The 7-bit address of the slave in the current transfer.
    slave: Option<u8>,
    pub pmu: Pmu,
    pub log: Vec<String>,
}

pub const PMU_ADDR: u8 = 0x73;

impl I2c {
    pub fn new() -> Self {
        I2c { con: 0x184, stat: 0, add: 0, ds: 0, u14: 0, u18: 0, stat2: 0, byte_done: false, pending: None, now: 0.0, slave: None, pmu: Pmu::new(), log: Vec::new() }
    }

    pub fn irq(&self) -> bool {
        self.stat2 & self.con & 0x3f00 != 0
    }

    /// A byte takes about 25 us on the wire.
    fn done(&mut self, start: bool) {
        self.pending = Some((self.now + 300.0, start));
    }

    pub fn advance(&mut self, now: f64) {
        if let Some((t, start)) = self.pending {
            if now >= t {
                self.pending = None;
                self.finish(start);
            }
        }
    }

    pub fn next_event(&self) -> f64 {
        self.pending.map_or(f64::INFINITY, |p| p.0)
    }

    fn finish(&mut self, start: bool) {
        self.byte_done = true;
        self.stat2 |= 1 << 8;
        if start {
            self.stat2 |= 1 << 12;
        }
    }

    fn ack(&mut self, ok: bool) {
        if ok {
            self.stat &= !1
        } else {
            self.stat |= 1
        }
    }

    fn go(&mut self) {
        self.byte_done = false;
        match self.stat & 0xf0 {
            0xf0 => {
                let ok = self.slave == Some(PMU_ADDR);
                if ok {
                    self.pmu.send(self.ds as u8);
                }
                self.ack(ok);
                self.done(false);
            }
            0xb0 => {
                self.ds = if self.slave == Some(PMU_ADDR) { self.pmu.recv() as u32 } else { 0xff };
                self.done(false);
            }
            _ => {}
        }
    }

    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x00 => self.con | if self.byte_done { 1 << 4 } else { 0 },
            0x04 => self.stat,
            0x08 => self.add,
            0x0c => self.ds,
            0x14 => self.u14,
            0x18 => self.u18,
            0x20 => self.stat2,
            _ => 0,
        }
    }

    pub fn write(&mut self, off: u32, v: u32, now: f64) {
        self.now = now;
        log::trace!("i2c W {:02x} = {:08x} byte_done {}", off, v, self.byte_done);
        match off {
            0x00 => {
                self.con = v & !(1 << 4);
                if v & (1 << 4) != 0 && self.byte_done {
                    self.go();
                }
            }
            0x04 => {
                let mode = v & 0xf0;
                self.stat = (self.stat & !0xf0) | (v & 0xf0);
                if v & 0x10 == 0 {
                    self.stat &= !0x20;
                    self.slave = None;
                    return;
                }
                match mode {
                    0xf0 | 0xb0 => {
                        let a = ((self.ds & 0xff) >> 1) as u8;
                        self.slave = Some(a);
                        let ok = a == PMU_ADDR;
                        if ok && mode == 0xf0 {
                            self.pmu.start_send();
                        }
                        if !ok && self.log.len() < 50 {
                            self.log.push(format!("i2c: no slave at {:#04x}", a));
                        }
                        self.ack(ok);
                        self.stat |= 0x20;
                        self.done(true);
                    }
                    0xd0 | 0x90 => {
                        self.stat &= !0x20;
                        self.slave = None;
                        self.byte_done = false;
                        self.pending = None;
                        self.stat2 |= 1 << 13;
                    }
                    _ => {}
                }
            }
            0x08 => self.add = v,
            0x0c => self.ds = v,
            0x14 => self.u14 = v,
            0x18 => self.u18 = v,
            0x20 => self.stat2 &= !v,
            _ => {}
        }
    }
}
