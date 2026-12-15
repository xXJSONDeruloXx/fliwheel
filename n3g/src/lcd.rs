//! The LCD interface at 0x38300000: an MPU (8080) command port to the panel, which keeps its own
//! picture. Status bits and the panel commands follow qemu-ipod-classic's model of the same SoC
//! (`ipod_classic_lcd.c`); the panel's RAM is kept here so that pixels written through the data
//! port show up.

pub const W: usize = 320;
pub const H: usize = 240;

#[derive(Clone)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Lcd {
    pub regs: Vec<u32>,
    pub fb: Vec<u16>,
    cmd: u8,
    params: Vec<u8>,
    want: usize,
    pixels: bool,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    cx: usize,
    cy: usize,
    pub display_on: bool,
    pub pixel_writes: u64,
    pub commands: u64,
    dbuff_valid: bool,
    pub dbuff: u32,
    /// What the panel answers to a read command, by command.
    pub read_answers: Vec<(u8, u32)>,
    /// Read cycles since the last command.
    read_pos: usize,
}

/// The panel's answer to RDDID (0x04): a dummy byte, then the ID RetailOS 1.1.3 knows as its
/// first panel type (0x58 at 0x08089274).
const PANEL_ID: [u8; 4] = [0x00, 0x58, 0x00, 0x00];

impl Lcd {
    pub fn new() -> Self {
        Lcd {
            regs: vec![0; 0x40],
            fb: vec![0; W * H],
            cmd: 0,
            params: Vec::new(),
            want: 0,
            pixels: false,
            x0: 0,
            x1: W - 1,
            y0: 0,
            y1: H - 1,
            cx: 0,
            cy: 0,
            display_on: false,
            pixel_writes: 0,
            commands: 0,
            dbuff_valid: false,
            dbuff: 0,
            read_answers: Vec::new(),
            read_pos: 0,
        }
    }

    fn command(&mut self, c: u8) {
        self.cmd = c;
        self.read_pos = 0;
        self.params.clear();
        self.pixels = false;
        self.commands += 1;
        match c {
            0x2a | 0x2b => self.want = 4,
            0x2c => {
                self.pixels = true;
                self.cx = self.x0;
                self.cy = self.y0;
            }
            0x29 => self.display_on = true,
            0x28 => self.display_on = false,
            _ => self.want = 0,
        }
    }

    fn data(&mut self, v: u32) {
        if self.pixels {
            if self.cy < H && self.cx < W {
                self.fb[self.cy * W + self.cx] = v as u16;
            }
            self.pixel_writes += 1;
            if self.cx >= self.x1 {
                self.cx = self.x0;
                self.cy = if self.cy >= self.y1 { self.y0 } else { self.cy + 1 };
            } else {
                self.cx += 1;
            }
            return;
        }
        if self.params.len() < self.want {
            self.params.push(v as u8);
            if self.params.len() == self.want {
                let a = ((self.params[0] as usize) << 8) | self.params[1] as usize;
                let b = ((self.params[2] as usize) << 8) | self.params[3] as usize;
                let (a, b) = if a > b { (b, a) } else { (a, b) };
                if self.cmd == 0x2a {
                    self.x0 = a.min(W - 1);
                    self.x1 = b.min(W - 1);
                } else {
                    self.y0 = a.min(H - 1);
                    self.y1 = b.min(H - 1);
                }
            }
        }
    }

    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x1c => 0x0106 | self.dbuff_valid as u32,
            0x14 => {
                self.dbuff_valid = false;
                self.dbuff
            }
            0x70 | 0x8c => 0,
            _ => self.regs[(off / 4) as usize & 0x3f],
        }
    }

    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x04 => self.command(v as u8),
            0x40..=0x5c => self.data(v),
            0x10 => {
                // A read cycle: the panel answers into DBUFF.
                // The interface shifts the panel's byte up by one in DBUFF.
                self.dbuff = if self.cmd == 0x04 {
                    (PANEL_ID.get(self.read_pos).copied().unwrap_or(0) as u32) << 1
                } else {
                    let rc = self.regs[0x0c / 4] as u8;
                    self.read_answers.iter().find(|(c, _)| *c == rc).map_or(0, |a| a.1)
                };
                self.read_pos += 1;
                self.dbuff_valid = true;
            }
            _ => self.regs[(off / 4) as usize & 0x3f] = v,
        }
    }
}
