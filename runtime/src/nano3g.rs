//! Firmware mode for the iPod nano (3rd generation): Apple's RetailOS 1.1.3 on fliwheel's own
//! Samsung S5L8702 machine (the `n3g` crate).
//!
//! Two inputs make the iPod. The disk is built once from Apple's `iPod_26.1.1.3.ipsw`, downloaded
//! and checked against its SHA-256: its firmware partition goes on the disk as iTunes writes it,
//! beside an empty FAT32 data volume. The OS itself cannot come from Apple: the `osos` in that
//! partition is encrypted with a key inside the iPod's own chip, so it is the player's decrypted
//! `osos-1.1.3.bin`, from their own nano, checked against its SHA-256.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ipod_machine::WheelEvent;
use n3g::Machine;

use crate::firmware::Link;

pub const FB_W: usize = n3g::lcd::W;
pub const FB_H: usize = n3g::lcd::H;
/// The firmware the disk is built from: the last nano 3G release.
pub const IPSW: &str = "iPod_26.1.1.3.ipsw";
/// The player's own decrypted OS.
pub const OSOS: &str = "osos-1.1.3.bin";
const OSOS_SHA256: &str = "ff5980009c6720742f5b85f3e80a5c853bd0e3caa433d015e6836c209e08081a";
const OSOS_BYTES: u64 = 10_790_256;
/// The machine's clock: ECLK ticks (12 MHz) and instructions per second.
const ECLK: f64 = 12e6;
const INSNS_PER_SEC: f64 = ECLK * n3g::INSN_PER_ECLK;
/// About 10 ms of the iPod's time per slice.
const SLICE: u64 = (INSNS_PER_SEC / 100.0) as u64;
/// A button is held at least this long (in the iPod's time), so a quick tap still reaches it.
const MIN_HOLD_SECS: f64 = 0.1;
/// fliwheel wheel detents per nano menu row.
const STEPS_PER_ROW: i32 = 8;
/// A cold boot runs unpaced until the player first touches the wheel or the iPod has been up
/// this long: Apple's boot is a long logo, and nobody needs to watch it in real time.
const BOOT_TURBO_SECS: f64 = 20.0;
/// The data volume's size: about what the 8 GB nano 3G offers, enough for the whole game catalogue.
const DATA_MB: u32 = 7_600;

/// Where nano 3G firmware mode keeps the IPSW, the OS and the drive.
pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("firmware-nano3g")
}

pub fn drive_path(dir: &Path) -> PathBuf {
    dir.join("ipod-nano3g.img")
}

fn osos_path(dir: &Path) -> PathBuf {
    dir.join(OSOS)
}

fn park_path(drive: &Path) -> PathBuf {
    drive.with_extension("parked")
}

/// The drive is built and the player's OS is in place.
pub fn is_ready(dir: &Path) -> bool {
    drive_path(dir).is_file() && osos_path(dir).is_file()
}

/// The player's OS is in place (it cannot be downloaded).
pub fn has_osos(dir: &Path) -> bool {
    osos_path(dir).is_file()
}

/// Drop the parked iPod so the next start boots it from the OS entry (a restart).
pub fn forget_parked(dir: &Path) {
    let _ = std::fs::remove_file(park_path(&drive_path(dir)));
}

fn release() -> &'static ipod_machine::firmware::Release {
    ipod_machine::firmware::by_file(IPSW).expect("the nano 3G release is catalogued")
}

fn read_osos(path: &Path) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() != OSOS_BYTES {
        return None;
    }
    let b = std::fs::read(path).ok()?;
    (ipod_machine::firmware::sha256(&b) == OSOS_SHA256).then_some(b)
}

/// The player's OS: the copy in `dir`, else the first good one in `folders` (searched two levels
/// deep), which is copied into `dir`.
fn find_osos(dir: &Path, folders: &[PathBuf]) -> Result<Vec<u8>, String> {
    let mine = osos_path(dir);
    if let Some(b) = read_osos(&mine) {
        return Ok(b);
    }
    let mut seen = 0;
    let mut look = |p: &Path| -> Option<Vec<u8>> {
        let name = p.file_name()?.to_string_lossy().to_lowercase();
        if !name.ends_with(".bin") || std::fs::metadata(p).ok()?.len() != OSOS_BYTES {
            return None;
        }
        seen += 1;
        read_osos(p)
    };
    for f in folders {
        let mut dirs = vec![(f.clone(), 0)];
        while let Some((d, depth)) = dirs.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if depth < 2 {
                        dirs.push((p, depth + 1));
                    }
                } else if let Some(b) = look(&p) {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                    std::fs::write(&mine, &b).map_err(|e| format!("{}: {e}", mine.display()))?;
                    info!("nano 3G: took RetailOS from {}", p.display());
                    return Ok(b);
                }
            }
        }
    }
    let _ = std::fs::create_dir_all(dir);
    Err(format!(
        "The iPod nano 3G needs its own RetailOS 1.1.3, which Apple only ships encrypted with a key \
         inside the iPod. Put the decrypted {OSOS} from your own nano 3G in {}{}.",
        dir.display(),
        if seen > 0 { " (a file of the right size was found, but it is not RetailOS 1.1.3)" } else { "" }
    ))
}

/// Find the player's OS and, the first time, fetch Apple's IPSW and build the drive from it.
pub fn prepare(
    dir: &Path,
    folders: &[PathBuf],
    fetch: impl Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<(PathBuf, Vec<u8>), String> {
    let osos = find_osos(dir, folders)?;
    let drive = drive_path(dir);
    if drive.is_file() {
        return Ok((drive, osos));
    }
    let rel = release();
    let ipsw = dir.join(IPSW);
    let good = std::fs::read(&ipsw).ok().is_some_and(|b| ipod_machine::firmware::verify(rel, &b).is_ok());
    if !good {
        let b = fetch(rel.url)?;
        ipod_machine::firmware::verify(rel, &b)?;
        std::fs::write(&ipsw, &b).map_err(|e| format!("{}: {e}", ipsw.display()))?;
    }
    let (_, fw) = ipod_machine::ipsw::Zip::open(&ipsw)?.firmware()?;
    let part = dir.join("ipod-nano3g.img.part");
    let _ = std::fs::remove_file(&part);
    crate::firmware::make_sparse(&part)?;
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0x1234_5678);
    n3g::mkdisk::build(&part, &fw, DATA_MB, serial).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, &drive).map_err(|e| format!("{}: {e}", drive.display()))?;
    Ok((drive, osos))
}

/// Fetch Apple's IPSW (61 MB) into memory.
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .timeout(Duration::from_secs(600))
        .call()
        .map_err(|e| format!("could not download Apple's firmware: {e}"))?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(96 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("could not download Apple's firmware: {e}"))?;
    Ok(bytes)
}

/// Held by a running machine until it has parked, so the next one opens the drive after it.
static RUNNING: Mutex<()> = Mutex::new(());
/// A computer has the drive over USB (disk mode): the nano cannot start until it lets go.
static ON_USB: AtomicBool = AtomicBool::new(false);

/// Hand the drive to a computer, as a real nano does when it is plugged in: `false` if one has
/// it already. From here no nano starts; `stop` stops one that is running, this waits until it
/// has parked, then forgets the parked session, since the computer is about to change the drive
/// under it, and RetailOS boots afresh afterwards, as it does after disk mode.
pub fn lend_to_usb(dir: &Path, stop: impl FnOnce()) -> bool {
    if ON_USB.swap(true, Ordering::SeqCst) {
        return false;
    }
    stop();
    drop(RUNNING.lock().unwrap_or_else(|e| e.into_inner()));
    forget_parked(dir);
    true
}

/// The computer has let go of the drive.
pub fn back_from_usb() {
    ON_USB.store(false, Ordering::SeqCst);
}

pub fn on_usb() -> bool {
    ON_USB.load(Ordering::SeqCst)
}

pub struct Booted {
    pub machine: Machine,
    /// Restored from a parked session rather than started from the OS entry.
    pub resumed: bool,
    /// The OS, for when RetailOS resets the chip and has to be booted again.
    osos: Vec<u8>,
}

/// A nano at its OS entry with the drive attached, as the boot ROM leaves it.
fn cold(drive: &Path, osos: &[u8]) -> Result<Machine, String> {
    let mut m = Machine::new();
    let guid = n3g::mkdisk::guid(drive).map_err(|e| format!("drive: {e}"))?;
    m.boot_osos(osos, guid);
    m.bus.log_floor = false;
    m.disk = Some(n3g::disk::Disk::open(drive).map_err(|e| format!("drive: {e}"))?);
    set_clock(&mut m);
    Ok(m)
}

/// The PMU's clock reads the host's UTC and RetailOS shows it as it is: offset it to local time.
fn set_clock(m: &mut Machine) {
    m.bus.i2c.pmu.clock_offset = chrono::Local::now().offset().local_minus_utc() as i64;
}

/// Build the nano and either resume the parked session or boot RetailOS from its entry.
pub fn build(drive: &Path, osos: Vec<u8>, games: &[crate::library::Game]) -> Result<Booted, String> {
    drop(RUNNING.lock().unwrap_or_else(|e| e.into_inner()));
    if on_usb() {
        return Err("The iPod nano is connected to a computer. Eject it there first.".into());
    }
    // With no machine on the drive: a game added now is listed only by a fresh boot.
    match crate::drive_games::install(drive, n3g::mkdisk::BLOCK as u64, 2, games) {
        Ok(added) if !added.is_empty() => {
            info!("nano 3G: added {} to the drive; booting afresh", added.join(", "));
            let _ = std::fs::remove_file(park_path(drive));
        }
        Ok(_) => {}
        Err(e) => warn!("nano 3G: could not copy the library to the drive: {e}"),
    }
    let mut m = cold(drive, &osos)?;
    // Resume where the last session parked, then forget the restore point: from here on the
    // drive moves on, and a stale snapshot must never be paired with a newer drive.
    let parked = park_path(drive);
    let resumed = std::fs::read(&parked).ok().is_some_and(|b| unpark(&mut m, &b));
    let _ = std::fs::remove_file(&parked);
    if resumed {
        info!("nano 3G: resumed the parked iPod");
        m.bus.log_floor = false;
        // The snapshot carries the clock offset of the host it was taken on.
        set_clock(&mut m);
    }
    Ok(Booted { machine: m, resumed, osos })
}

fn unpark(m: &mut Machine, b: &[u8]) -> bool {
    let mut raw = Vec::new();
    if flate2::read::ZlibDecoder::new(b).read_to_end(&mut raw).is_err() {
        return false;
    }
    m.restore(&raw)
}

fn park(m: &Machine, drive: &Path) {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    if z.write_all(&m.snapshot()).is_err() {
        return;
    }
    let Ok(img) = z.finish() else { return };
    let path = park_path(drive);
    let tmp = path.with_extension("parked.part");
    if std::fs::write(&tmp, &img).and_then(|_| std::fs::rename(&tmp, &path)).is_err() {
        let _ = std::fs::remove_file(&tmp);
    } else {
        info!("nano 3G: parked ({} bytes)", img.len());
    }
}

fn rgb565_to_rgba(px: &[u16], out: &mut [u8]) {
    for (p, o) in px.iter().zip(out.chunks_exact_mut(4)) {
        let (r, g, b) = ((p >> 11) & 0x1f, (p >> 5) & 0x3f, p & 0x1f);
        o[0] = ((r << 3) | (r >> 2)) as u8;
        o[1] = ((g << 2) | (g >> 4)) as u8;
        o[2] = ((b << 3) | (b >> 2)) as u8;
        o[3] = 255;
    }
}

/// Artwork for the library: the screen the iPod last showed, else nothing yet.
pub fn art(dir: &Path) -> Option<Vec<u8>> {
    std::fs::read(dir.join("screen.png")).ok()
}

fn save_screen(m: &mut Machine, drive: &Path) {
    let px = m.bus.screen();
    if px.iter().all(|&p| p == 0) {
        return;
    }
    let mut rgba = vec![0u8; FB_W * FB_H * 4];
    rgb565_to_rgba(&px, &mut rgba);
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    if let Some(dir) = drive.parent() {
        let _ = std::fs::write(dir.join("screen.png"), ipod_machine::png::encode(&rgb, FB_W, FB_H));
    }
}

/// fliwheel's button masks (the 5.5G's, which [`Link`] speaks) as the nano's wheel bits.
fn nano_buttons(mask: u8) -> u32 {
    use n3g::wheel::*;
    let mut b = 0;
    for (from, to) in [
        (ipod_machine::WHEEL_SELECT, SELECT),
        (ipod_machine::WHEEL_MENU, MENU),
        (ipod_machine::WHEEL_LEFT, LEFT),
        (ipod_machine::WHEEL_RIGHT, RIGHT),
        (ipod_machine::WHEEL_PLAY, PLAY),
    ] {
        if mask & from != 0 {
            b |= to;
        }
    }
    b
}

/// The buttons held, and the releases owed once each press has lasted [`MIN_HOLD_SECS`].
#[derive(Default)]
struct Buttons {
    held: u32,
    pressed_at: [f64; 8],
    releases: Vec<(f64, u32)>,
    /// Wheel detents not yet a whole row.
    steps: i32,
}

impl Buttons {
    fn apply(&mut self, m: &mut Machine, ev: WheelEvent) {
        let now = m.bus.now();
        match ev {
            WheelEvent::Button(mask, down) => {
                let b = nano_buttons(mask);
                if down {
                    self.held |= b;
                    for i in 0..8 {
                        if b & (1 << i) != 0 {
                            self.pressed_at[i] = now;
                        }
                    }
                    m.bus.wheel.set_buttons(self.held, now);
                } else {
                    let since = (0..8).filter(|i| b & (1 << i) != 0).map(|i| self.pressed_at[i]).fold(0.0, f64::max);
                    self.releases.push((since + MIN_HOLD_SECS * ECLK, b));
                }
            }
            // fliwheel sends 8 detents per key press (and per 30 degrees dragged); each is one
            // menu row, which the nano's wheel model scrolls as a finger would.
            WheelEvent::Step(s) => {
                if self.steps.signum() == -(s as i32).signum() {
                    self.steps = 0;
                }
                self.steps += s as i32;
                let rows = self.steps / STEPS_PER_ROW;
                self.steps -= rows * STEPS_PER_ROW;
                m.bus.wheel.scroll(rows, now);
            }
            // The wheel model puts the finger down and lifts it itself.
            WheelEvent::Release => self.steps = 0,
            _ => {}
        }
    }

    fn release_due(&mut self, m: &mut Machine) {
        let now = m.bus.now();
        let before = self.held;
        self.releases.retain(|&(at, b)| {
            if now >= at {
                self.held &= !b;
                false
            } else {
                true
            }
        });
        if self.held != before {
            m.bus.wheel.set_buttons(self.held, now);
        }
    }
}

/// Run the nano until `link.quit`, paced to real time and publishing frames at up to 60 Hz,
/// then park it beside `drive` for the next session.
pub fn run(booted: Booted, drive: &Path, link: Arc<Link>) {
    let _running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = booted.machine;
    let mut turbo = !booted.resumed;
    let mut buttons = Buttons::default();
    let mut rgba = vec![0u8; FB_W * FB_H * 4];
    let mut last_fb = Instant::now() - Duration::from_secs(1);
    let secs = |m: &Machine| m.bus.now() / ECLK;
    let mut wall0 = Instant::now();
    let mut sim0 = secs(&m);
    let mut win = (Instant::now(), secs(&m));
    link.clock.store(INSNS_PER_SEC as u64 / 1_000_000, Ordering::Relaxed);
    let booted_at = secs(&m);
    while !link.quit.load(Ordering::Relaxed) {
        if link.paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(30));
            wall0 = Instant::now();
            sim0 = secs(&m);
            continue;
        }
        link.lift_idle_finger();
        for ev in link.take_events() {
            turbo = false;
            buttons.apply(&mut m, ev);
        }
        buttons.release_due(&mut m);
        m.run(SLICE);
        if m.bus.reset_requested {
            // RetailOS asked the chip to reset itself (Reset All Settings, a restart): boot it
            // again from the same OS and drive, as the boot ROM would.
            info!("nano 3G: the iPod reset itself");
            match cold(drive, &booted.osos) {
                Ok(fresh) => m = fresh,
                Err(e) => {
                    *link.error.lock().unwrap() = Some(e);
                    break;
                }
            }
        }
        if turbo && secs(&m) - booted_at > BOOT_TURBO_SECS {
            turbo = false;
        }
        if last_fb.elapsed() >= Duration::from_micros(16_600) {
            last_fb = Instant::now();
            let px = m.bus.screen();
            rgb565_to_rgba(&px, &mut rgba);
            link.publish(&rgba, 32);
        }
        let el = win.0.elapsed().as_secs_f64();
        if el >= 1.0 {
            let pct = ((secs(&m) - win.1) / el * 100.0) as u64;
            log::debug!("nano 3G: {:.1}s in, {pct}% speed, turbo {turbo}", secs(&m) - booted_at);
            link.speed.store(pct, Ordering::Relaxed);
            win = (Instant::now(), secs(&m));
        }
        let sim = secs(&m) - sim0;
        let wall = wall0.elapsed().as_secs_f64();
        if turbo {
            wall0 = Instant::now();
            sim0 = secs(&m);
        } else if sim > wall + 0.002 {
            std::thread::sleep(Duration::from_secs_f64((sim - wall).min(0.05)));
        } else if wall > sim + 0.5 {
            // Behind by more than half a second: stop owing it, or a slow host races forever.
            wall0 = Instant::now();
            sim0 = secs(&m);
        }
    }
    if link.error.lock().unwrap().is_none() {
        park(&m, drive);
        save_screen(&mut m, drive);
    }
    link.done.store(true, Ordering::SeqCst);
}
