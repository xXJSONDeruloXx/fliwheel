//! Firmware mode: Apple's own iPod Video (5.5G) RetailOS, running on the machine from
//! siggifly/ipod-emulator (vendored under `vendor/ipod-emulator`).
//!
//! The boot follows ipod-emulator's window (`tools/ipod-gui/src/emu.rs`): a synthesised boot ROM
//! names the iPod, the OS is copied from the drive's firmware partition to SDRAM, the handoff block
//! a real boot ROM leaves is written, and both cores start at the OS entry. The drive is built once
//! from Apple's own `iPod_25.1.3.ipsw`, which is downloaded and checked against its SHA-256.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ipod_machine::{
    Ata, Bcm, ClickWheel, EApp, Machine, Nor, Pcf50605, Region, Stop, WheelEvent, WheelStep,
};

pub use ipod_machine::wheel_button;

pub const FB_W: usize = 320;
pub const FB_H: usize = 240;
const FB_FRONT: u32 = 0x000e_0000;
/// How long a title may go without presenting a frame before the screen is RetailOS's again.
const TITLE_IDLE_USEC: u32 = 500_000;
/// How long after a title's last frame a stop still counts as during the game.
const TITLE_GONE_USEC: u32 = 10_000_000;
/// Marks a park taken during a game (see [`park`]).
const TITLE_MARK: &[u8; 8] = b"TTLPARK1";
const RAM_BASE: u32 = 0x1100_0000;
const RAM_SIZE: usize = 0x0080_0000;
const SLICE: usize = 250_000;
/// The firmware every drive is built from: the last 5.5G release.
pub const IPSW: &str = "iPod_25.1.3.ipsw";
/// A button press is held at least this long in the iPod's own time, as on the hardware.
const MIN_BUTTON_HOLD_USEC: u64 = 300_000;
/// One rotation of backlog; deeper and a drag would arrive visibly late.
const MAX_QUEUE: usize = 96;
/// A finger that only turns (keys, a script) lifts this long after its last step.
const FINGER_IDLE: Duration = Duration::from_millis(250);
/// One the player rests on the wheel lifts when they say so, or after this if they never do.
const HELD_FINGER_IDLE: Duration = Duration::from_secs(10);

/// Where firmware mode keeps the IPSW and the drive.
pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("firmware")
}

pub fn drive_path(dir: &Path) -> PathBuf {
    dir.join("ipod-5.5g.img")
}

pub fn is_ready(dir: &Path) -> bool {
    drive_path(dir).is_file()
}

fn release() -> &'static ipod_machine::firmware::Release {
    ipod_machine::firmware::by_file(IPSW).expect("the 5.5G release is catalogued")
}

/// Fetch Apple's IPSW (unless it is already here and checks out) and build the drive from it.
pub fn prepare(dir: &Path, fetch: impl Fn(&str) -> Result<Vec<u8>, String>) -> Result<PathBuf, String> {
    let drive = drive_path(dir);
    if drive.is_file() {
        return Ok(drive);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let rel = release();
    let ipsw = dir.join(IPSW);
    let bytes = match std::fs::read(&ipsw) {
        Ok(b) if ipod_machine::firmware::verify(rel, &b).is_ok() => b,
        _ => {
            let b = fetch(rel.url)?;
            ipod_machine::firmware::verify(rel, &b)?;
            std::fs::write(&ipsw, &b).map_err(|e| format!("{}: {e}", ipsw.display()))?;
            b
        }
    };
    drop(bytes);
    let mut fw = match ipod_machine::ipsw::inspect(&ipsw) {
        ipod_machine::ipsw::Ipsw::Good(_, fw) => fw,
        ipod_machine::ipsw::Ipsw::Wrong(why) | ipod_machine::ipsw::Ipsw::Bad(why) => return Err(why),
    };
    // The first boot runs the OS, not Apple's flash updater (the state of an iPod after a restore).
    ipod_machine::ipsw::mark_aupd_applied(&mut fw);
    ipod_machine::ipsw::normalise_image_headers(&mut fw);
    let part = dir.join("ipod-5.5g.img.part");
    let _ = std::fs::remove_file(&part);
    make_sparse(&part)?;
    ipod_machine::ipsw::build_disk(&fw, &part, ipod_machine::ipsw::DEFAULT_SECTORS)?;
    std::fs::rename(&part, &drive).map_err(|e| format!("{}: {e}", drive.display()))?;
    Ok(drive)
}

/// Fetch a URL into memory (Apple's IPSW: about 6.5 MB).
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .timeout(Duration::from_secs(120))
        .call()
        .map_err(|e| format!("could not download Apple's firmware: {e}"))?;
    let mut bytes = Vec::new();
    use std::io::Read as _;
    resp.into_reader()
        .take(64 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("could not download Apple's firmware: {e}"))?;
    Ok(bytes)
}

/// The 8 GiB drive is almost all holes. ext4 and f2fs leave a `set_len` sparse by themselves;
/// NTFS needs the file flagged first or it reserves all 8 GiB.
pub(crate) fn make_sparse(path: &Path) -> Result<(), String> {
    std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let ok = std::process::Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(path)
            .creation_flags(0x0800_0000)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !ok {
            return Err("could not mark the drive image sparse (fsutil sparse setflag)".into());
        }
    }
    Ok(())
}

fn placeholder_app() -> EApp {
    EApp { load_base: 0x1800_0000, entry: 0, vectors: Vec::new(), image: Vec::new(), frameworks: Vec::new() }
}

/// Build a 5.5G with a synthesised boot ROM, ready to enter RetailOS. Mirrors ipod-gui's
/// `emu::build` for `BootTarget::Os` with a synthetic NOR.
/// Held by a running machine until it has parked, so the next one opens the drive after it.
static RUNNING: Mutex<()> = Mutex::new(());

/// A computer has the drive (USB disk mode); see [`lend_to_usb`].
static ON_USB: AtomicBool = AtomicBool::new(false);

/// Hand the drive to a computer, as a real iPod does when it is plugged in: `false` if one has
/// it already. From here no iPod starts; `stop` stops one that is running, this waits until it
/// has parked, then forgets the parked session: the computer is about to change the drive under
/// it, and RetailOS reads a synced iTunesDB and its game keys only as it boots.
pub fn lend_to_usb(dir: &Path, stop: impl FnOnce()) -> bool {
    if ON_USB.swap(true, Ordering::SeqCst) {
        return false;
    }
    stop();
    drop(RUNNING.lock().unwrap_or_else(|e| e.into_inner()));
    forget_parked(&drive_path(dir));
    true
}

/// The computer has let go of the drive.
pub fn back_from_usb() {
    ON_USB.store(false, Ordering::SeqCst);
}

pub fn on_usb() -> bool {
    ON_USB.load(Ordering::SeqCst)
}

/// The FireWire GUID and serial number this iPod presents: its boot ROM's identity, which
/// RetailOS binds synced game keys to.
pub fn identity() -> Result<([u8; 8], String), String> {
    let id = ipod_machine::nor::Source::default().identity()?;
    Ok((id.guid.to_be_bytes(), id.serial.unwrap_or_default()))
}

pub fn build(drive: &Path, games: &[crate::library::Game]) -> Result<Booted, String> {
    drop(RUNNING.lock().unwrap_or_else(|e| e.into_inner()));
    if on_usb() {
        return Err("The iPod is connected to a computer. Eject it there first.".into());
    }
    // With no machine on the drive: a game added now is listed only by a fresh boot.
    match crate::drive_games::install(drive, 512, 1, games) {
        Ok(added) if !added.is_empty() => {
            info!("firmware: added {} to the drive; booting afresh", added.join(", "));
            forget_parked(drive);
        }
        Ok(_) => {}
        Err(e) => warn!("firmware: could not copy the library to the drive: {e}"),
    }
    let app = placeholder_app();
    let mut m = Machine::new(&app, RAM_BASE, RAM_SIZE);
    m.mem.second_core = true;
    // Titles from the library are installed already decrypted; ones a computer synced are
    // decrypted by RetailOS's own FairPlay, and both draw with the app's renderer.
    m.plain_eapp = Some(ipod_machine::PlainEapp::RETAIL_1_3_5_5G);
    m.reply_posted = Some(Machine::RETAIL_1_3_REPLY_POSTED);
    let bundles = games.iter().filter(|g| g.platforms.contains(&1) && !g.locked.contains(&1)).map(|g| g.dir.clone()).collect();
    m.title_hosts = Some(crate::title_host::hosts(drive, bundles));
    m.on_fp_decrypt = crate::unlocked::hook(drive);
    ipod_machine::map_hardware(&mut m, true);
    ipod_machine::seed_chip_id(&mut m);

    let nor = ipod_machine::nor::Source::default();
    let flash = nor.bytes()?;
    let (osos, load_at, entry) = ipod_machine::ipsw::osos_from_drive(drive)?;
    ipod_machine::place_image(&mut m, load_at, &osos);
    m.cpu.regs[15] = load_at + entry;
    hand_off(&mut m, &nor, &flash)?;

    let size = flash.len() as u32;
    m.mem.readonly.push("flash");
    m.mem.regions.push(Region { name: "flash", base: 0x2000_0000, data: flash });
    m.mem.nor = Some(Nor::sst39wf800a(vec![(0x2000_0000, size)], vec!["flash"]));

    let mut bcm = Bcm::new(0x3000_0000);
    bcm.registry = true;
    for (i, v) in nor.boot_screen(FB_W, FB_H).iter().enumerate() {
        bcm.mem.insert(FB_FRONT + (i as u32) * 2, *v);
    }
    bcm.bootstrap_for_warm_entry();
    m.mem.bcm = Some(bcm);

    let mut w = ClickWheel::new(0x7000_c000);
    w.irq_enabled = true;
    m.mem.clickwheel = Some(w);

    let d = Ata::open(drive, true).map_err(|e| format!("drive: {e}"))?;
    m.mem.ata = Some((0xc300_0000, d));
    m.mem.i2c_base = Some(0x7000_c000);
    m.mem.attach_pmu(Pcf50605::new());
    m.set_clock(ipod_machine::CLOCK);
    // Resume where the last session parked, then forget the restore point: from here on the
    // drive moves on, and a stale snapshot paired with a newer drive is what makes RetailOS say
    // its disk needs restoring.
    let parked = park_path(drive);
    let saved = std::fs::read(&parked).ok();
    let resumed = saved.as_ref().is_some_and(|b| unpark(&mut m, b));
    let _ = std::fs::remove_file(&parked);
    if saved.is_some() && !resumed {
        // The refusal may come after part of the machine was overwritten: start again clean.
        warn!("firmware: the parked iPod could not be resumed; booting afresh");
        return build(drive, games);
    }
    if resumed {
        info!("firmware: resumed the parked iPod");
        // A retune is this session's judgement of the host, not part of the iPod.
        if m.instr_per_usec != ipod_machine::CLOCK {
            m.set_clock(ipod_machine::CLOCK);
        }
    }
    seed_clock(&mut m);
    Ok(Booted { machine: m, resumed })
}

/// Artwork for the library: the screen the iPod last showed, else its boot screen.
pub fn art(dir: &Path) -> Vec<u8> {
    if let Ok(b) = std::fs::read(dir.join("screen.png")) {
        return b;
    }
    let px = ipod_machine::nor::Source::default().boot_screen(FB_W, FB_H);
    let rgb: Vec<u8> = px
        .iter()
        .flat_map(|&p| {
            let (r, g, b) = ((p >> 11) & 0x1f, (p >> 5) & 0x3f, p & 0x1f);
            [((r << 3) | (r >> 2)) as u8, ((g << 2) | (g >> 4)) as u8, ((b << 3) | (b >> 2)) as u8]
        })
        .collect();
    ipod_machine::png::encode(&rgb, FB_W, FB_H)
}

fn save_screen(m: &Machine, drive: &Path) {
    let Some(b) = m.mem.bcm.as_ref() else { return };
    let mut rgba = vec![0u8; FB_W * FB_H * 4];
    if read_framebuffer(b, FB_FRONT, &mut rgba) == 0 {
        return;
    }
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    if let Some(dir) = drive.parent() {
        let _ = std::fs::write(dir.join("screen.png"), ipod_machine::png::encode(&rgb, FB_W, FB_H));
    }
}

/// Restore a parked machine (see [`park`] for the layout).
fn unpark(m: &mut Machine, b: &[u8]) -> bool {
    let Some(mut tail) = b.len().checked_sub(8) else { return false };
    let n = u64::from_le_bytes(b[tail..].try_into().unwrap()) as usize;
    let mut title = None;
    if tail >= 16 && &b[tail - 8..tail] == TITLE_MARK {
        let len = u64::from_le_bytes(b[tail - 16..tail - 8].try_into().unwrap()) as usize;
        let Some(at) = (tail - 16).checked_sub(len) else { return false };
        let Some(t) = ipod_machine::pack::unpack(&b[at..tail - 16]).and_then(|r| ipod_machine::TitlePark::from_bytes(&r))
        else {
            return false;
        };
        title = Some(t);
        tail = at;
    }
    if n > tail {
        return false;
    }
    let Some(raw) = ipod_machine::pack::unpack(&b[..n]) else { return false };
    if !m.restore(&raw) {
        return false;
    }
    if let Some(t) = title {
        if !m.title_unpark(&t) {
            return false;
        }
        info!("firmware: resuming during a game");
    }
    let extra: serde_json::Value = serde_json::from_slice(&b[n..tail]).unwrap_or_default();
    let Some(bcm) = m.mem.bcm.as_mut() else { return false };
    bcm.registry = true;
    bcm.settle_restored();
    let num = |k: &str| extra.get(k).and_then(|v| v.as_u64()).map(|v| v as u32);
    if let (Some(h), Some(s)) = (num("next_handle"), num("next_surface")) {
        bcm.next_handle = h;
        bcm.next_surface = s;
    }
    for s in extra.get("surfaces").and_then(|v| v.as_array()).into_iter().flatten() {
        let w: Vec<u32> = s.as_array().into_iter().flatten().filter_map(|v| v.as_u64()).map(|v| v as u32).collect();
        if let [h, a, sw, sh, p] = w[..] {
            bcm.surfaces.insert(h, (a, sw, sh, p));
        }
    }
    true
}

pub struct Booted {
    pub machine: Machine,
    /// Restored from a parked session rather than started from the OS entry.
    pub resumed: bool,
}

fn park_path(drive: &Path) -> PathBuf {
    drive.with_extension("parked")
}

/// Drop the parked iPod so the next start boots it from the OS entry (a restart).
pub fn forget_parked(drive: &Path) {
    let _ = std::fs::remove_file(park_path(drive));
}

/// The PMU's real-time clock from the host's local time.
fn seed_clock(m: &mut Machine) {
    use chrono::{Datelike, Local, Timelike};
    let t = Local::now();
    let tm = [
        t.second() as u8,
        t.minute() as u8,
        t.hour() as u8,
        t.weekday().num_days_from_sunday() as u8,
        t.day() as u8,
        t.month() as u8,
        (t.year() % 100) as u8,
    ];
    if let Some(p) = m.mem.pmu.as_mut() {
        p.set_clock(tm);
    }
}

/// Save the machine so the next session resumes it: RetailOS keeps its settings in RAM and
/// writes them out only at sleep, so without this every start would be a first start.
///
/// The file is the packed snapshot, then the video chip's surface table as JSON, then the
/// snapshot's length (8 bytes LE). A snapshot rebuilds the chip from its memory alone, so without
/// the table every RetailOS flip after a resume names a surface the chip no longer knows and the
/// panel never changes again.
///
/// Parked during a game, the game's host side follows the table: the packed
/// [`ipod_machine::TitlePark`], its length (8 bytes LE) and [`TITLE_MARK`], before the snapshot's
/// length.
fn park(m: &Machine, drive: &Path, title: Option<&ipod_machine::TitlePark>) {
    let mut img = ipod_machine::pack::pack(&m.snapshot());
    let n = img.len() as u64;
    if let Some(b) = m.mem.bcm.as_ref() {
        let extra = serde_json::json!({
            "surfaces": b.surfaces.iter().map(|(h, s)| [*h, s.0, s.1, s.2, s.3]).collect::<Vec<_>>(),
            "next_handle": b.next_handle,
            "next_surface": b.next_surface,
        });
        img.extend_from_slice(extra.to_string().as_bytes());
    }
    if let Some(t) = title {
        let packed = ipod_machine::pack::pack(&t.to_bytes());
        img.extend_from_slice(&packed);
        img.extend_from_slice(&(packed.len() as u64).to_le_bytes());
        img.extend_from_slice(TITLE_MARK);
    }
    img.extend_from_slice(&n.to_le_bytes());
    let path = park_path(drive);
    let tmp = path.with_extension("parked.part");
    if std::fs::write(&tmp, &img).and_then(|_| std::fs::rename(&tmp, &path)).is_err() {
        let _ = std::fs::remove_file(&tmp);
    } else {
        info!("firmware: parked ({} bytes)", img.len());
    }
}

/// What Apple's boot ROM leaves behind for the OS: the `sysinfo` block and its tag.
fn hand_off(m: &mut Machine, nor: &ipod_machine::nor::Source, flash: &[u8]) -> Result<(), String> {
    use arm7tdmi::Bus as _;
    use ipod_machine::nor::{HANDOFF_AT, HANDOFF_TAG_AT};
    let identity = nor.identity()?;
    let model = nor.model().ok_or("the synthesised ROM names an unknown model")?;
    let syscfg = match ipod_machine::inspect::syscfg(flash) {
        Some(c) => {
            let at = ipod_machine::inspect::SYSCFG_AT;
            let len = ipod_machine::inspect::SYSCFG_HEADER
                + c.records.len() * ipod_machine::inspect::SYSCFG_RECORD;
            flash.get(at..at + len).unwrap_or(&[]).to_vec()
        }
        None => Vec::new(),
    };
    let block = ipod_machine::nor::handoff(&identity, model, &syscfg);
    for (i, chunk) in block.chunks(4).enumerate() {
        let mut w = [0u8; 4];
        w[..chunk.len()].copy_from_slice(chunk);
        m.mem.write32(HANDOFF_AT + (i as u32) * 4, u32::from_le_bytes(w));
    }
    const SDRAM_WORD: u32 = 0x0400_0000;
    for (off, v) in [
        (0x60, u32::from_le_bytes(*b"Flsh")),
        (0x68, 0x2000_0000),
        (0x6c, 0x0010_0000),
        (0x74, u32::from_le_bytes(*b"Sdrm")),
        (0x7c, 0x1000_0000),
        (0x80, SDRAM_WORD),
        (0x88, u32::from_le_bytes(*b"Frwr")),
        // ipod-gui also writes an "Iram" record at 0x9c..0xab. That is where `nor::handoff` puts
        // the model number, and RetailOS's About then read "MA44IramLL". Without the record it
        // reads "MA444LL" and boots, resumes and runs the same.
        (0xe0, SDRAM_WORD),
        (0x128, 0x0005_0014),
    ] {
        m.mem.write32(HANDOFF_AT + off, v);
    }
    m.mem.write32(HANDOFF_TAG_AT, u32::from_le_bytes(*b"IsyS"));
    m.mem.write32(HANDOFF_TAG_AT + 4, HANDOFF_AT);
    Ok(())
}

/// Read the co-processor's RGB565 surface as RGBA8888.
fn read_framebuffer(bcm: &Bcm, addr: u32, out: &mut [u8]) -> u32 {
    for px in out.chunks_exact_mut(4) {
        px.copy_from_slice(&[0, 0, 0, 255]);
    }
    let mut lit = 0;
    let end = addr + (FB_W * FB_H * 2) as u32;
    for (&a, &px) in bcm.mem.range(addr..end) {
        let i = ((a - addr) / 2) as usize;
        if px == 0 || i >= FB_W * FB_H {
            continue;
        }
        lit += 1;
        let (r, g, b) = ((px >> 11) & 0x1f, (px >> 5) & 0x3f, px & 0x1f);
        out[i * 4] = ((r << 3) | (r >> 2)) as u8;
        out[i * 4 + 1] = ((g << 2) | (g >> 4)) as u8;
        out[i * 4 + 2] = ((b << 3) | (b >> 2)) as u8;
    }
    lit
}

/// The shared state between the machine thread and whoever shows it.
pub struct Link {
    events: Mutex<VecDeque<WheelEvent>>,
    frame: Mutex<Frame>,
    pub quit: AtomicBool,
    pub paused: AtomicBool,
    /// Set once the machine has stopped and parked.
    pub done: AtomicBool,
    /// Simulated microseconds per wall second over the last second, times 100 (100 = real time).
    pub speed: AtomicU64,
    /// The iPod's clock in force, in MHz (75 is the part's own; lower after a retune).
    pub clock: AtomicU64,
    pub error: Mutex<Option<String>>,
    touch: Mutex<Finger>,
}

pub struct Frame {
    pub rgba: Vec<u8>,
    pub seq: u64,
    pub backlight: u8,
}

impl Link {
    pub fn new() -> Arc<Link> {
        Arc::new(Link {
            events: Mutex::new(VecDeque::new()),
            frame: Mutex::new(Frame { rgba: vec![0; FB_W * FB_H * 4], seq: 0, backlight: 32 }),
            quit: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            done: AtomicBool::new(false),
            speed: AtomicU64::new(0),
            clock: AtomicU64::new(ipod_machine::CLOCK as u64),
            error: Mutex::new(None),
            touch: Mutex::new(Finger::default()),
        })
    }

    pub fn push(&self, ev: WheelEvent) {
        let mut q = self.events.lock().unwrap();
        if matches!(ev, WheelEvent::Step(_)) && q.len() >= MAX_QUEUE {
            return;
        }
        q.push_back(ev);
    }

    /// A copy of the newest frame if it is newer than `seen`.
    pub fn frame_since(&self, seen: u64) -> Option<(u64, Vec<u8>)> {
        let f = self.frame.lock().unwrap();
        (f.seq != seen).then(|| (f.seq, f.rgba.clone()))
    }

    pub fn backlight(&self) -> u8 {
        self.frame.lock().unwrap().backlight
    }

    /// A button by fliwheel's name for it: action, menu, left, right, play.
    pub fn button(&self, name: &str, down: bool) {
        let mask = match name {
            "action" => ipod_machine::WHEEL_SELECT,
            "menu" | "up" => ipod_machine::WHEEL_MENU,
            "left" => ipod_machine::WHEEL_LEFT,
            "right" => ipod_machine::WHEEL_RIGHT,
            "play" => ipod_machine::WHEEL_PLAY,
            _ => return,
        };
        self.push(WheelEvent::Button(mask, down));
    }

    /// Turn the wheel by `units` of 7.5 degrees (fliwheel's page unit; the iPod counts 96
    /// detents a turn, two per unit). Clockwise is positive. A finger lands on the wheel with
    /// the first step and lifts once the turning stops (see [`Link::lift_idle_finger`]).
    pub fn turn(&self, units: f64) {
        self.turn_finger(units, false);
    }

    /// [`Link::turn`] by a finger that stays on the wheel until [`Link::lift`]: a drag on the
    /// screen's wheel or a held stick. RetailOS only scrolls once a touch has moved about four
    /// detents, and again after each change of direction, so a finger lifted at every pause
    /// would lose that much of each small turn (a Tetris piece moved one column, a menu moved
    /// one row) where the real iPod's resting finger loses it once.
    pub fn turn_finger(&self, units: f64, held: bool) {
        let steps = {
            let mut t = self.touch.lock().unwrap();
            t.held |= held;
            t.acc += units * 2.0;
            let n = t.acc.trunc();
            t.acc -= n;
            if n != 0.0 && t.since.is_none() {
                drop(t);
                self.push(WheelEvent::Touch);
                t = self.touch.lock().unwrap();
            }
            if n != 0.0 {
                t.since = Some(Instant::now());
            }
            n as i32
        };
        for _ in 0..steps.abs() {
            self.push(WheelEvent::Step(steps.signum() as i8));
        }
    }

    /// Every wheel event queued so far, for a machine that schedules them itself (the nano 3G).
    pub(crate) fn take_events(&self) -> Vec<WheelEvent> {
        self.events.lock().unwrap().drain(..).collect()
    }

    /// Show a new RGBA frame.
    pub(crate) fn publish(&self, rgba: &[u8], backlight: u8) {
        let mut f = self.frame.lock().unwrap();
        f.rgba.copy_from_slice(rgba);
        f.seq += 1;
        f.backlight = backlight;
    }

    /// Lift a finger that has not turned the wheel for a moment. One that the player is still
    /// resting on the wheel waits for [`Link::lift`], or a long while if that never comes.
    pub(crate) fn lift_idle_finger(&self) {
        let idle = if self.touch.lock().unwrap().held { HELD_FINGER_IDLE } else { FINGER_IDLE };
        self.lift_after(idle);
    }

    /// The finger left the wheel.
    pub fn lift(&self) {
        self.lift_after(Duration::ZERO);
    }

    fn lift_after(&self, idle: Duration) {
        let mut t = self.touch.lock().unwrap();
        if t.since.is_some_and(|s| s.elapsed() >= idle) {
            *t = Finger::default();
            drop(t);
            self.push(WheelEvent::Release);
        }
    }
}

#[derive(Default)]
struct Finger {
    acc: f64,
    /// When it last moved; `None` while no finger is on the wheel.
    since: Option<Instant>,
    /// It stays until [`Link::lift`].
    held: bool,
}

/// Queue the wheel events that are due into the wheel's script, keeping each button held for
/// the hardware's minimum and spacing rotation steps by the firmware's poll interval.
fn drain(m: &mut Machine, link: &Link, next_at: &mut u64, gap: u64) {
    let now = u64::from(m.mem.usec);
    let gap = (gap / m.instr_per_usec.max(1) as u64).max(1);
    let horizon = MIN_BUTTON_HOLD_USEC + gap * 8;
    let Some(w) = m.mem.clickwheel.as_mut() else { return };
    if *next_at > now + horizon {
        *next_at = now;
    }
    let mut q = link.events.lock().unwrap();
    while let Some(&ev) = q.front() {
        let mut at = (*next_at).max(now);
        if let WheelEvent::Button(mask, false) = ev {
            if let Some(down) = w
                .script
                .iter()
                .rev()
                .find(|s| matches!(s.event, WheelEvent::Button(m2, true) if m2 == mask))
            {
                at = at.max(down.at + MIN_BUTTON_HOLD_USEC);
            }
        }
        if at > now + gap * 8 && !matches!(ev, WheelEvent::Button(_, false)) {
            break;
        }
        q.pop_front();
        w.script.push(WheelStep::usec(at, ev));
        *next_at = at.max(*next_at) + gap;
    }
}

/// Run the machine until `link.quit`, paced to real time and publishing frames at up to 60 Hz,
/// then park it beside `drive` for the next session.
pub fn run(booted: Booted, drive: &Path, link: Arc<Link>) {
    let _running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = booted.machine;
    let mut entered = booted.resumed;
    let mut failed = false;
    let mut next_at = 0u64;
    let mut gap = ipod_machine::pace::wheel_click_gap(m.instr_per_usec);
    let mut fb = vec![0u8; FB_W * FB_H * 4];
    let mut last_fb = Instant::now() - Duration::from_secs(1);
    let mut seq = 0u64;
    // Wall-clock pacing: simulated time may not run ahead of wall time.
    let mut wall0 = Instant::now();
    let mut sim0 = m.mem.usec;
    let mut win = (Instant::now(), m.steps(), m.mem.usec);
    let mut retuned = false;
    let started = Instant::now();
    link.clock.store(m.instr_per_usec as u64, Ordering::Relaxed);
    let mut slow_windows = 0;
    let mut slow_steps: Vec<usize> = Vec::new();
    // The title renderer's swap count, and the emulated time it last changed.
    let mut swaps = (m.frames_presented, m.mem.usec.wrapping_sub(TITLE_IDLE_USEC));
    while !link.quit.load(Ordering::Relaxed) {
        if link.paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(30));
            wall0 = Instant::now();
            sim0 = m.mem.usec;
            continue;
        }
        link.lift_idle_finger();
        drain(&mut m, &link, &mut next_at, gap);
        let stop = if entered {
            m.run(SLICE)
        } else {
            entered = true;
            let pc = m.cpu.regs[15];
            m.cop.regs[15] = pc;
            m.call_with(pc, &[0, 0, 0, 0], SLICE)
        };
        if stop != Stop::BudgetExhausted && stop != Stop::Idle {
            *link.error.lock().unwrap() =
                Some(format!("the iPod stopped: {stop:?} after {} instructions", m.executed));
            failed = true;
            break;
        }
        if m.frames_presented != swaps.0 {
            swaps = (m.frames_presented, m.mem.usec);
        }
        if last_fb.elapsed() >= Duration::from_micros(16_600) {
            last_fb = Instant::now();
            if let Some(b) = m.mem.bcm.as_ref() {
                // A title RetailOS launched draws with the machine's own GL renderer: show its
                // frames while it is presenting them, and the BCM's again once it stops.
                if m.title_gl && m.mem.usec.wrapping_sub(swaps.1) < TITLE_IDLE_USEC {
                    for (px, rgb) in fb.chunks_exact_mut(4).zip(m.framebuffer.chunks_exact(3)) {
                        px.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                    }
                } else {
                    read_framebuffer(b, FB_FRONT, &mut fb);
                }
                seq += 1;
                let mut f = link.frame.lock().unwrap();
                f.rgba.copy_from_slice(&fb);
                f.seq = seq;
                f.backlight = m.mem.backlight.level;
            }
        }
        // Speed window, and one retune if the host cannot hold the part's own clock. A busy
        // stretch (the boot, a big redraw) runs slow for a few seconds on any host and catches
        // up after; only slowness that lasts means the host is too slow for 75 MHz.
        let el = win.0.elapsed().as_secs_f64();
        if el >= 1.0 {
            let sim = m.mem.usec.wrapping_sub(win.2) as f64;
            let pct = (sim / 1e6 / el * 100.0) as u64;
            link.speed.store(pct, Ordering::Relaxed);
            // A cold boot is busy for its first half minute or so (the Duo boots at about 20 %
            // of real time and then holds 100 % in the menus), so it says nothing about the host.
            let booting = !booted.resumed && started.elapsed() < Duration::from_secs(60);
            if pct < 85 && !booting {
                slow_windows += 1;
                slow_steps.push(ipod_machine::pace::sustainable(m.steps() - win.1, el).unwrap_or(1));
            } else {
                slow_windows = 0;
                slow_steps.clear();
            }
            if !retuned && slow_windows >= 8 {
                slow_steps.sort_unstable();
                let c = slow_steps[slow_steps.len() / 2].clamp(1, ipod_machine::CLOCK);
                log::info!("firmware: host sustains {c} steps/us; retuning from {}", m.instr_per_usec);
                m.set_clock(c);
                link.clock.store(c as u64, Ordering::Relaxed);
                gap = ipod_machine::pace::wheel_click_gap(c);
                retuned = true;
            }
            win = (Instant::now(), m.steps(), m.mem.usec);
        }
        let sim = u64::from(m.mem.usec.wrapping_sub(sim0));
        let wall = wall0.elapsed().as_micros() as u64;
        if sim > wall + 2_000 {
            std::thread::sleep(Duration::from_micros((sim - wall).min(50_000)));
        } else if wall > sim + 500_000 {
            // Behind by more than half a second: stop owing it, or a slow host races forever.
            wall0 = Instant::now();
            sim0 = m.mem.usec;
        }
    }
    // Either sign of a game is enough: a game drawn lately may still be loaded even if RetailOS
    // has already reloaded the co-processor, and a resume into a game that is gone only costs a
    // boot, where one into a game that is still there stops the iPod.
    let drawing = m.title_gl && m.mem.usec.wrapping_sub(swaps.1) < TITLE_GONE_USEC;
    // A game's drawing state is the host's and the snapshot does not carry it, so a park during
    // one carries it beside (see `Machine::title_park`).
    let in_game = m.title_running() || drawing || m.title_loading();
    let title = if in_game { m.title_park() } else { None };
    if !failed && in_game && title.is_none() {
        info!("firmware: stopped during a game it cannot keep; the next start boots afresh");
        forget_parked(drive);
    } else if !failed {
        park(&m, drive, title.as_ref());
        save_screen(&m, drive);
    }
    link.done.store(true, Ordering::SeqCst);
}
