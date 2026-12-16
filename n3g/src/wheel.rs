//! The click wheel controller at 0x3C200000 (IRQ 23).
//!
//! Same block and packet formats as on the classic 6G, after qemu-ipod-classic's study of it:
//! event packets `0x8000001a | buttons << 8 | down << 30 | position << 16`, the answers to the
//! firmware's buttons (0x8000023a) and position (0x8000063a) commands, a receive FIFO behind
//! STAT/PEND bit 0. Packets are paced one per tick so that RetailOS's scroll decoder sees the
//! arming packet of a gesture on its own.

use std::collections::VecDeque;

pub const SELECT: u32 = 0x01;
pub const RIGHT: u32 = 0x02;
pub const LEFT: u32 = 0x04;
pub const PLAY: u32 = 0x08;
pub const MENU: u32 = 0x10;

/// Positions in one turn of the wheel.
pub const POSITIONS: i32 = 96;

const EVENT_ID: u32 = 0x8000_001a;
const DOWN: u32 = 0x4000_0000;
const CMD_BUTTONS: u32 = 0x8000_023a;
const CMD_POSITION: u32 = 0x8000_063a;
const CMD_ACK: u32 = 0x8000_062a;
const FIFO_LEN: usize = 16;

/// ECLK ticks (12 MHz). RetailOS samples the wheel's latest packet every 5 ms (0x08083bfc), so
/// a packet every 10 ms is seen once each.
const TICK: f64 = 12e6 * 0.010;
/// Positions per packet at most, and per row of [`Wheel::scroll`]. RetailOS ignores the first
/// 4 positions after a touch (moves under 6 at a time go to a dead-zone count that is dropped
/// at 4, 0x08083bfc); after that the games move a letter or card per 4 positions.
const CHUNK: i32 = 4;
/// Positions each row of [`Wheel::scroll`] turns. A row is one press of fliwheel's wheel (8 of
/// its steps, 30 degrees of a dragged finger), and the app hands a 5G game 8 positions a press:
/// its Bejeweled moves the gem selector two gems. Measured on the nano's Bejeweled, 4 a row
/// moved one gem, 6 moves two and 8 moved three (the lead-in counts too). With 4, Bubble Bash's
/// menus, which want more travel a row than Bejeweled's selector, hardly moved at all; with 6
/// they move a row a press. RetailOS's own lists take their rows from [`Wheel::menu_rows`].
const ROW_POSITIONS: i32 = 6;
const UNTOUCH: f64 = 12e6 * 0.15;
/// A game counts a turn only once the finger has been down for two of its wheel reads (about
/// 35 ms apart), and then also ignores the first 4 positions, so [`Wheel::scroll`] turns its
/// 4-position lead-in this long after the finger lands.
const LEAD_IN: f64 = 12e6 * 0.1;
/// [`Wheel::scroll`] turns one row's worth at a time, this far apart.
const ROW_GAP: f64 = 12e6 * 0.1;
/// How much longer the next row waits for a menu to take the last one (a game never does).
const ROW_WAIT: f64 = 12e6 * 0.1;
/// A move read after the finger lifts is dropped, so the finger stays down this long after
/// the last row.
const ROW_LINGER: f64 = 12e6 * 0.4;
/// Rows [`Wheel::scroll`] holds back at most, so a held key stops soon after it is let go.
const MAX_ROWS: i32 = 5;
const BUTTON_REPEAT: f64 = 12e6 * 0.4;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Wheel {
    con: u32,
    go: u32,
    div: u32,
    mask: u32,
    pend: u32,
    tx: u32,
    fifo: VecDeque<u32>,
    pub buttons: u32,
    sent_buttons: u32,
    pub touched: bool,
    armed: bool,
    pub position: i32,
    pending_steps: i32,
    untouch_at: f64,
    repeat_until: f64,
    /// When the next packet may go out, if anything is owed.
    next_tick: Option<f64>,
    /// When the host drives the touch itself (absolute positions), it lifts the finger too.
    pub host_touch: bool,
    /// Rows [`Wheel::scroll`] still owes (signed), and when the next may go.
    rows: i32,
    row_at: f64,
    /// A [`Wheel::scroll`] gesture is under way (until its lift is sent), and the rows it has
    /// turned that no menu has been told of yet (see [`Wheel::menu_rows`]). Not parked: a
    /// gesture caught mid-way just ends.
    #[serde(skip)]
    scrolling: bool,
    #[serde(skip)]
    menu_rows: i32,
    /// The lead-in of a [`Wheel::scroll`] gesture is still to turn.
    #[serde(skip)]
    lead: bool,
}

impl Wheel {
    pub fn new() -> Self {
        Wheel {
            con: 0,
            go: 0,
            div: 0,
            mask: 0,
            pend: 0,
            tx: 0,
            fifo: VecDeque::new(),
            buttons: 0,
            sent_buttons: 0,
            touched: false,
            armed: false,
            position: 0,
            pending_steps: 0,
            untouch_at: 0.0,
            repeat_until: 0.0,
            next_tick: None,
            host_touch: false,
            rows: 0,
            row_at: 0.0,
            scrolling: false,
            menu_rows: 0,
            lead: false,
        }
    }

    /// The rows a menu should move for the wheel read it is making, while a [`Wheel::scroll`]
    /// gesture is under way. RetailOS's lists turn wheel travel into rows through an
    /// accumulator (0x081ab050) that wants 4 positions a row in short-row lists and 6 in tall
    /// ones, carries remainders from one gesture to the next and speeds up after 350 ms of
    /// turning, so no fixed travel gives one row per host step; the machine answers its reads
    /// with this instead.
    /// A menu moves at most one row per read, so a row is handed over per read.
    pub fn menu_rows(&mut self) -> Option<i32> {
        if !self.scrolling && self.menu_rows == 0 {
            return None;
        }
        let r = self.menu_rows.signum();
        self.menu_rows -= r;
        Some(r)
    }

    fn pend_value(&self) -> u32 {
        self.pend | if self.fifo.is_empty() { 0 } else { 1 }
    }

    pub fn irq(&self) -> bool {
        self.pend_value() & self.mask & 7 != 0
    }

    pub fn next_event(&self) -> f64 {
        self.next_tick.unwrap_or(f64::INFINITY)
    }

    fn push(&mut self, w: u32) {
        if self.fifo.len() < FIFO_LEN {
            self.fifo.push_back(w);
        }
    }

    fn event(&mut self) -> u32 {
        let mut p = EVENT_ID | (self.buttons << 8);
        if self.touched {
            p |= DOWN | (((self.position as u32) & 0x3ff) << 16);
        }
        p
    }

    fn send_event(&mut self) {
        let e = self.event();
        self.push(e);
        self.sent_buttons = self.buttons;
    }

    fn kick(&mut self, now: f64) {
        if self.next_tick.is_none() {
            self.next_tick = Some(now + TICK);
        }
    }

    /// Press or release buttons (the `SELECT`..`MENU` bits).
    pub fn set_buttons(&mut self, b: u32, now: f64) {
        if b != self.buttons {
            self.buttons = b;
            self.repeat_until = now + BUTTON_REPEAT;
            self.kick(now);
        }
    }

    /// Turn the wheel by `steps` positions (clockwise positive), as a finger would.
    pub fn turn(&mut self, steps: i32, now: f64) {
        self.pending_steps += steps;
        // A finger the host put down stays down until the host lifts it.
        if !self.host_touch {
            self.touched = true;
            self.untouch_at = now + UNTOUCH;
        }
        self.kick(now);
    }

    /// Scroll a menu by `rows` (clockwise positive): the finger lands, turns the 4 positions
    /// RetailOS takes for jitter after [`LEAD_IN`], then [`ROW_POSITIONS`] (one row) every
    /// [`ROW_GAP`], and lifts [`ROW_LINGER`] after the last.
    pub fn scroll(&mut self, rows: i32, now: f64) {
        if rows == 0 || self.host_touch {
            return;
        }
        if self.rows.signum() == -rows.signum() {
            self.rows = 0;
        }
        self.rows = (self.rows + rows).clamp(-MAX_ROWS, MAX_ROWS);
        if !self.touched {
            self.touched = true;
            self.armed = false;
            self.lead = true;
            self.row_at = now + LEAD_IN;
        }
        self.scrolling = true;
        self.untouch_at = f64::INFINITY;
        self.kick(now);
    }

    /// Put the finger on the wheel at an absolute position, or lift it (`None`).
    pub fn touch(&mut self, pos: Option<i32>, now: f64) {
        match pos {
            Some(p) => {
                let p = p.rem_euclid(POSITIONS);
                if !self.touched {
                    self.touched = true;
                    self.armed = false;
                    self.position = p;
                } else {
                    let mut d = p - (self.position + self.pending_steps).rem_euclid(POSITIONS);
                    if d > POSITIONS / 2 {
                        d -= POSITIONS;
                    } else if d < -POSITIONS / 2 {
                        d += POSITIONS;
                    }
                    self.pending_steps += d;
                }
                self.host_touch = true;
                self.untouch_at = f64::INFINITY;
            }
            None => {
                self.host_touch = false;
                self.untouch_at = now;
            }
        }
        self.kick(now);
    }

    pub fn advance(&mut self, now: f64) {
        let Some(t) = self.next_tick else { return };
        if now < t {
            return;
        }
        self.next_tick = None;
        if self.fifo.len() >= FIFO_LEN / 2 {
            self.next_tick = Some(now + TICK);
            return;
        }
        if self.lead && now >= self.row_at {
            self.lead = false;
            self.pending_steps += CHUNK * self.rows.signum();
            self.row_at = now + ROW_GAP;
        } else if !self.lead
            && self.rows != 0
            && self.pending_steps == 0
            && now >= self.row_at
            && (self.menu_rows == 0 || now >= self.row_at + ROW_WAIT)
        {
            let dir = self.rows.signum();
            self.rows -= dir;
            self.menu_rows += dir;
            self.pending_steps += ROW_POSITIONS * dir;
            self.row_at = now + ROW_GAP;
            self.untouch_at = if self.rows == 0 { now + ROW_LINGER } else { f64::INFINITY };
        }
        if self.touched && !self.armed {
            self.armed = true;
            self.send_event();
        } else if self.pending_steps != 0 {
            let step = self.pending_steps.clamp(-CHUNK, CHUNK);
            self.position = (self.position + step).rem_euclid(POSITIONS);
            self.pending_steps -= step;
            self.send_event();
        } else if self.touched && now >= self.untouch_at {
            self.touched = false;
            self.armed = false;
            self.scrolling = false;
            self.menu_rows = 0;
            self.send_event();
        } else if self.buttons != self.sent_buttons || now < self.repeat_until {
            self.send_event();
        }
        let busy = (self.touched && (self.untouch_at.is_finite() || !self.armed))
            || self.pending_steps != 0
            || self.rows != 0
            || self.buttons != self.sent_buttons
            || now < self.repeat_until;
        if busy {
            self.next_tick = Some(now + TICK);
        }
    }

    fn command(&mut self) {
        log::debug!("wheel: command {:08x}", self.tx);
        let cmd = match self.tx & 0xffff {
            0x023a | 0x063a | 0x062a => self.tx,
            _ => (self.tx << 1) | 0x8000_0000,
        };
        match cmd {
            CMD_BUTTONS => self.push(CMD_BUTTONS | (self.buttons << 16)),
            CMD_POSITION => {
                let w = CMD_POSITION | (((self.position as u32) & 0x3ff) << 16) | if self.touched { DOWN } else { 0 };
                self.push(w)
            }
            CMD_ACK => {}
            _ => log::debug!("wheel: unknown command {:#010x}", cmd),
        }
    }

    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00 => self.con,
            0x04 => self.go,
            0x08 => self.div,
            0x0c => if self.fifo.is_empty() { 0 } else { 1 },
            0x10 => self.mask,
            0x14 => self.pend_value(),
            0x18 => {
                let w = self.fifo.pop_front().unwrap_or(0);
                log::debug!("wheel: read {:08x}", w);
                w
            }
            0x1c => self.tx,
            _ => 0,
        }
    }

    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x00 => self.con = v,
            0x04 => {
                self.go = v & !1;
                if v & 1 != 0 {
                    self.command();
                }
            }
            0x08 => self.div = v,
            0x10 => self.mask = v,
            0x14 => self.pend &= !v,
            0x1c => self.tx = v,
            _ => {}
        }
    }
}
