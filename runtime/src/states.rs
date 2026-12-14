//! Save states, rewind and fast-forward for the running game.
//!
//! The game thread owns the emulator, so everything here runs on it, between
//! batches of instructions: the page's requests arrive through a `GameCtl`.
//!
//! - Save slots are files under `<data>/states/<game>_<model>/`: `slotN.fws.z`
//!   (the state, zlib-compressed) and `slotN.png` (what the screen showed).
//!   Slot 0 is the quick slot.
//! - Rewind keeps a snapshot every few frames in memory, up to a byte budget;
//!   holding rewind steps back through them, showing each one's frame.
//! - Fast-forward lifts the frame-rate cap to a multiple of 30 (or removes it).

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, UNIX_EPOCH};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use fliwheel_core::sys::eapp::{encode_png, Eapp, EmuState};
use log::{info, warn};
use serde_json::{json, Value};

/// Save slots: the quick slot (0) and 1..=8.
pub const SLOTS: u32 = 9;

pub enum StateOp {
    Save(u32),
    Load(u32),
}

pub struct StateCmd {
    pub op: StateOp,
    pub reply: Sender<Result<String, String>>,
}

/// What the page asks of the game thread.
#[derive(Default)]
pub struct GameCtl {
    pub cmds: VecDeque<StateCmd>,
    /// Rewind is held.
    pub rewinding: bool,
    /// Frame-rate multiple while fast-forwarding (0 = as fast as possible);
    /// `None` at normal speed.
    pub fast: Option<u32>,
    /// Keep rewind snapshots at all.
    pub rewind_enabled: bool,
    /// The pause menu is open or the device is asleep: the game does not run.
    pub paused: bool,
}

pub fn slot_dir(data_dir: &Path, id: &str, platform: u32) -> PathBuf {
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    data_dir.join("states").join(format!("{}_{}", safe, platform))
}

fn slot_paths(dir: &Path, slot: u32) -> (PathBuf, PathBuf) {
    (dir.join(format!("slot{}.fws.z", slot)), dir.join(format!("slot{}.png", slot)))
}

/// The slots that hold a state: number and when it was saved (Unix seconds).
pub fn list_slots(dir: &Path) -> Vec<Value> {
    (0..SLOTS)
        .filter_map(|n| {
            let (state, _) = slot_paths(dir, n);
            let t = std::fs::metadata(&state).ok()?.modified().ok()?;
            let secs = t.duration_since(UNIX_EPOCH).ok()?.as_secs();
            Some(json!({"slot": n, "time": secs}))
        })
        .collect()
}

pub fn thumb(dir: &Path, slot: u32) -> Option<Vec<u8>> {
    std::fs::read(slot_paths(dir, slot).1).ok()
}

fn save_slot(system: &mut Eapp, dir: &Path, slot: u32) -> Result<String, String> {
    let t = Instant::now();
    let bytes = system.save_state_file()?;
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(&bytes).map_err(|e| e.to_string())?;
    let packed = z.finish().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (state, png) = slot_paths(dir, slot);
    // Write beside and rename, so a crash never leaves half a slot.
    let tmp = state.with_extension("tmp");
    std::fs::write(&tmp, &packed).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &state).map_err(|e| e.to_string())?;
    let frame = system.current_frame();
    if frame.len() >= 320 * 240 {
        let _ = std::fs::write(&png, encode_png(&frame, 320, 240));
    }
    info!("saved slot {} ({} KB) in {:?}", slot, packed.len() / 1024, t.elapsed());
    Ok(format!("Saved to {}", slot_name(slot)))
}

fn load_slot(system: &mut Eapp, dir: &Path, slot: u32) -> Result<String, String> {
    let (state, _) = slot_paths(dir, slot);
    let packed = std::fs::read(&state).map_err(|_| format!("{} is empty", slot_name(slot)))?;
    let mut bytes = Vec::new();
    ZlibDecoder::new(&packed[..]).read_to_end(&mut bytes).map_err(|_| "the saved state is damaged".to_string())?;
    let st = system.state_from_file(&bytes)?;
    system.load_state(&st)?;
    Ok(format!("Loaded {}", slot_name(slot)))
}

pub fn slot_name(slot: u32) -> String {
    if slot == 0 { "the quick slot".into() } else { format!("slot {}", slot) }
}

/// Snapshots for rewinding, newest last, within a byte budget.
pub struct Rewind {
    states: VecDeque<(EmuState, usize)>,
    bytes: usize,
    budget: usize,
    /// Guest frames between snapshots.
    every: u64,
    next_at: u64,
    last_step: Instant,
    /// Set while rewinding: the state now shown.
    shown: bool,
}

impl Rewind {
    pub fn new() -> Rewind {
        // Phones have less memory to spare.
        let budget = if cfg!(any(target_os = "android", target_os = "ios")) { 96 << 20 } else { 256 << 20 };
        Rewind {
            states: VecDeque::new(),
            bytes: 0,
            budget,
            every: 4,
            next_at: 0,
            last_step: Instant::now(),
            shown: false,
        }
    }

    pub fn clear(&mut self) {
        self.states.clear();
        self.bytes = 0;
        self.shown = false;
    }

    /// Seconds of play that can be rewound.
    pub fn seconds(&self) -> f64 {
        match (self.states.front(), self.states.back()) {
            (Some(a), Some(b)) => (b.0.frame_count.saturating_sub(a.0.frame_count)) as f64 / 30.0,
            _ => 0.0,
        }
    }

    fn record(&mut self, system: &mut Eapp) {
        let frame = system.frame_count();
        if frame < self.next_at {
            return;
        }
        self.next_at = frame + self.every;
        match system.save_state() {
            Ok(st) => {
                let n = st.bytes_beyond(self.states.back().map(|s| &s.0));
                self.bytes += n;
                self.states.push_back((st, n));
                // Each snapshot is charged for what it holds beyond the one before;
                // pages the oldest passes on are mostly the RAM's own baseline.
                while self.bytes > self.budget && self.states.len() > 2 {
                    let (_, gone) = self.states.pop_front().unwrap();
                    self.bytes -= gone;
                }
            }
            Err(e) => warn!("rewind snapshot: {}", e),
        }
    }

    /// One step back, at twice the speed the game ran. Returns whether the
    /// shown state changed.
    fn step_back(&mut self, system: &mut Eapp) -> bool {
        if self.last_step.elapsed() < Duration::from_millis(66) {
            return false;
        }
        self.last_step = Instant::now();
        // The newest snapshot is where play stood; the first step goes one before it.
        if !self.shown && self.states.len() > 1 {
            self.drop_newest();
        }
        self.shown = true;
        let Some((st, _)) = self.states.back() else { return false };
        let st = st.clone();
        if let Err(e) = system.load_state(&st) {
            warn!("rewind: {}", e);
            self.clear();
            return false;
        }
        if self.states.len() > 1 {
            self.drop_newest();
        }
        true
    }

    fn drop_newest(&mut self) {
        if let Some((_, n)) = self.states.pop_back() {
            self.bytes -= n;
        }
    }

    fn resume(&mut self, system: &Eapp) {
        self.shown = false;
        self.next_at = system.frame_count() + self.every;
    }
}

/// What the game thread does between batches. Returns false while the game
/// should not run (rewinding).
pub fn service(
    system: &mut Eapp,
    ctl: &std::sync::Mutex<GameCtl>,
    rewind: &mut Rewind,
    speed: &mut Option<u32>,
    dir: &Path,
    events: &dyn Fn(Value),
) -> bool {
    let (cmds, rewinding, fast, enabled, paused) = {
        let mut c = ctl.lock().unwrap();
        (c.cmds.drain(..).collect::<Vec<_>>(), c.rewinding, c.fast, c.rewind_enabled, c.paused)
    };
    for cmd in cmds {
        let r = match cmd.op {
            StateOp::Save(n) => save_slot(system, dir, n),
            StateOp::Load(n) => {
                let r = load_slot(system, dir, n);
                if r.is_ok() {
                    rewind.clear();
                    rewind.resume(system);
                    events(json!({"a": "stop"}));
                }
                r
            }
        };
        let _ = cmd.reply.send(r);
    }
    // Paused: save and load still answer above; the game itself stands still.
    if paused {
        return false;
    }
    if fast != *speed {
        *speed = fast;
        system.set_frame_rate(match fast {
            None => Some(30.0),
            Some(0) => None,
            Some(k) => Some(30.0 * k as f64),
        });
    }
    if rewinding && enabled {
        if rewind.step_back(system) {
            events(json!({"a": "rw", "s": (rewind.seconds() * 10.0).round() / 10.0}));
        }
        return false;
    }
    if rewind.shown {
        rewind.resume(system);
    }
    if enabled {
        rewind.record(system);
    } else if !rewind.states.is_empty() {
        rewind.clear();
    }
    true
}
