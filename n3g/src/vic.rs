//! The two ARM PL192 vectored interrupt controllers at 0x38E00000 (sources 0..31) and
//! 0x38E01000 (sources 32..63). VIC1 is daisy-chained into VIC0, as on the S5L8702.

#[derive(Clone, Default)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Vic {
    pub raw: u32,
    pub soft: u32,
    pub enable: u32,
    pub select: u32,
    pub vect_addr: [u32; 32],
    pub vect_prio: [u32; 32],
    pub sw_prio_mask: u32,
    pub protection: u32,
    pub daisy_prio: u32,
    /// Sources being serviced (acknowledged by a VECTADDR read and not yet finished), innermost last.
    pub stack: Vec<u32>,
}

pub const DAISY: u32 = 32;

impl Vic {
    pub fn new() -> Self {
        Vic { sw_prio_mask: 0xffff, vect_prio: [0xf; 32], daisy_prio: 0xf, ..Default::default() }
    }

    pub fn irq_status(&self) -> u32 {
        (self.raw | self.soft) & self.enable & !self.select
    }

    pub fn fiq_status(&self) -> u32 {
        (self.raw | self.soft) & self.enable & self.select
    }

    fn prio_of(&self, src: u32) -> u32 {
        if src == DAISY { self.daisy_prio } else { self.vect_prio[src as usize] }
    }

    /// The highest-priority pending source (a lower number wins among equal priorities), with
    /// `daisy` saying whether the chained controller asks.
    pub fn highest(&self, daisy: bool) -> Option<u32> {
        let st = self.irq_status();
        let mut best: Option<(u32, u32)> = None;
        let mut consider = |src: u32, prio: u32| {
            if self.sw_prio_mask & (1 << prio) == 0 {
                return;
            }
            if best.map_or(true, |(_, p)| prio < p) {
                best = Some((src, prio));
            }
        };
        for i in 0..32 {
            if st & (1 << i) != 0 {
                consider(i, self.vect_prio[i as usize]);
            }
        }
        if daisy {
            consider(DAISY, self.daisy_prio);
        }
        let (src, prio) = best?;
        // Nested: only a higher priority than the one being serviced interrupts it.
        if let Some(&cur) = self.stack.last() {
            if prio >= self.prio_of(cur) {
                return None;
            }
        }
        Some(src)
    }

    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x000 => self.irq_status(),
            0x004 => self.fiq_status(),
            0x008 => self.raw,
            0x00c => self.select,
            0x010 => self.enable,
            0x018 => self.soft,
            0x020 => self.protection,
            0x024 => self.sw_prio_mask,
            0x028 => self.daisy_prio,
            0x100..=0x17c => self.vect_addr[((off - 0x100) / 4) as usize],
            0x200..=0x27c => self.vect_prio[((off - 0x200) / 4) as usize],
            0xfe0..=0xffc => [0x92, 0x11, 0x04, 0x00, 0x0d, 0xf0, 0x05, 0xb1][((off - 0xfe0) / 4) as usize],
            _ => 0,
        }
    }

    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x00c => self.select = v,
            0x010 => self.enable |= v,
            0x014 => self.enable &= !v,
            0x018 => self.soft |= v,
            0x01c => self.soft &= !v,
            0x020 => self.protection = v & 1,
            0x024 => self.sw_prio_mask = v & 0xffff,
            0x028 => self.daisy_prio = v & 0xf,
            0x100..=0x17c => self.vect_addr[((off - 0x100) / 4) as usize] = v,
            0x200..=0x27c => self.vect_prio[((off - 0x200) / 4) as usize] = v & 0xf,
            0xf00 => {
                self.stack.pop();
            }
            _ => {}
        }
    }
}

/// Both controllers, with VIC1 chained into VIC0.
#[derive(Clone)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Vics {
    pub v: [Vic; 2],
}

impl Vics {
    pub fn new() -> Self {
        Vics { v: [Vic::new(), Vic::new()] }
    }

    pub fn set_line(&mut self, src: u32, level: bool) {
        let (i, b) = ((src / 32) as usize, src % 32);
        if level {
            self.v[i].raw |= 1 << b;
        } else {
            self.v[i].raw &= !(1 << b);
        }
    }

    pub fn irq(&self) -> bool {
        let d = self.v[1].highest(false).is_some();
        self.v[0].highest(d).is_some()
    }

    pub fn fiq(&self) -> bool {
        self.v[0].fiq_status() != 0 || self.v[1].fiq_status() != 0
    }

    pub fn read(&mut self, n: usize, off: u32) -> u32 {
        if off == 0xf00 {
            // VECTADDR: acknowledge the highest source and return its handler.
            if n == 0 {
                let d1 = self.v[1].highest(false);
                match self.v[0].highest(d1.is_some()) {
                    Some(DAISY) => {
                        let s = d1.unwrap();
                        self.v[0].stack.push(DAISY);
                        self.v[1].stack.push(s);
                        return self.v[1].vect_addr[s as usize];
                    }
                    Some(s) => {
                        self.v[0].stack.push(s);
                        return self.v[0].vect_addr[s as usize];
                    }
                    None => return 0,
                }
            } else {
                return match self.v[1].highest(false) {
                    Some(s) => {
                        self.v[1].stack.push(s);
                        self.v[1].vect_addr[s as usize]
                    }
                    None => 0,
                };
            }
        }
        self.v[n].read(off)
    }

    pub fn write(&mut self, n: usize, off: u32, v: u32) {
        if off == 0xf00 && n == 0 {
            // Finishing a chained source finishes it in VIC1 too.
            if self.v[0].stack.last() == Some(&DAISY) {
                self.v[1].stack.pop();
            }
        }
        self.v[n].write(off, v);
    }
}
