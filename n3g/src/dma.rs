//! The S5L8702's two ARM PL080 DMA controllers (DMAC0 at 0x38200000, DMAC1 at 0x39900000).
//!
//! Memory-to-memory transfers, the only kind RetailOS starts without a peripheral behind them,
//! are carried out by the bus when they complete; a channel that waits on a peripheral is left
//! for the peripheral's model to drain.

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Chan {
    pub src: u32,
    pub dst: u32,
    pub lli: u32,
    pub control: u32,
    pub config: u32,
    /// When a started memory-to-memory transfer finishes (ECLK).
    pub due: Option<f64>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Dmac {
    pub chans: [Chan; 8],
    pub tc: u8,
    pub err: u8,
    pub config: u32,
    pub sync: u32,
}

impl Dmac {
    pub fn new() -> Self {
        Dmac {
            chans: std::array::from_fn(|_| Chan { src: 0, dst: 0, lli: 0, control: 0, config: 0, due: None }),
            tc: 0,
            err: 0,
            config: 0,
            sync: 0,
        }
    }

    /// How long (ECLK) a transfer of `bytes` to `dst` takes: the I2S FIFO drains at the
    /// audio rate (44.1 kHz, 16-bit stereo), everything else moves at about 100 MB/s.
    pub fn duration(dst: u32, bytes: u32) -> f64 {
        if dst & 0xfff0_0000 == 0x3ca0_0000 {
            bytes as f64 * 12e6 / 176_400.0
        } else {
            12.0 + bytes as f64 * 0.12
        }
    }

    pub fn irq(&self) -> bool {
        let mask: u8 = self
            .chans
            .iter()
            .enumerate()
            .map(|(i, c)| if c.config & (1 << 15) != 0 { 1u8 << i } else { 0 })
            .fold(0, |a, b| a | b);
        self.tc & mask != 0 || self.err != 0
    }

    pub fn next_event(&self) -> f64 {
        self.chans.iter().filter_map(|c| c.due).fold(f64::INFINITY, f64::min)
    }

    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x000 => {
                let mask: u8 = self
                    .chans
                    .iter()
                    .enumerate()
                    .map(|(i, c)| if c.config & (1 << 15) != 0 { 1u8 << i } else { 0 })
                    .fold(0, |a, b| a | b);
                ((self.tc & mask) | self.err) as u32
            }
            0x004 => {
                let mask: u8 = self
                    .chans
                    .iter()
                    .enumerate()
                    .map(|(i, c)| if c.config & (1 << 15) != 0 { 1u8 << i } else { 0 })
                    .fold(0, |a, b| a | b);
                (self.tc & mask) as u32
            }
            0x00c => self.err as u32,
            0x014 => self.tc as u32,
            0x018 => self.err as u32,
            0x01c => self.chans.iter().enumerate().map(|(i, c)| ((c.config & 1) << i)).fold(0, |a, b| a | b),
            0x030 => self.config,
            0x034 => self.sync,
            0x100..=0x1ff => {
                let c = &self.chans[((off - 0x100) >> 5) as usize];
                match off & 0x1f {
                    0x00 => c.src,
                    0x04 => c.dst,
                    0x08 => c.lli,
                    0x0c => c.control,
                    0x10 => c.config | if c.config & 1 != 0 { 1 << 17 } else { 0 },
                    _ => 0,
                }
            }
            0xfe0 => 0x80,
            0xfe4 => 0x10,
            0xfe8 => 0x04,
            0xfec => 0x0a,
            0xff0 => 0x0d,
            0xff4 => 0xf0,
            0xff8 => 0x05,
            0xffc => 0xb1,
            _ => 0,
        }
    }

    /// Returns the channel to start, if this write enabled one.
    pub fn write(&mut self, off: u32, v: u32, now: f64) -> Option<usize> {
        match off {
            0x008 => self.tc &= !(v as u8),
            0x010 => self.err &= !(v as u8),
            0x030 => self.config = v,
            0x034 => self.sync = v,
            0x100..=0x1ff => {
                let n = ((off - 0x100) >> 5) as usize;
                let c = &mut self.chans[n];
                match off & 0x1f {
                    0x00 => c.src = v,
                    0x04 => c.dst = v,
                    0x08 => c.lli = v,
                    0x0c => c.control = v,
                    0x10 => {
                        let was = c.config & 1;
                        c.config = v;
                        if v & 1 == 0 {
                            c.due = None;
                        } else if was == 0 {
                            let bytes = (c.control & 0xfff) << ((c.control >> 18) & 7);
                            c.due = Some(now + Self::duration(c.dst, bytes));
                            return Some(n);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        None
    }
}
