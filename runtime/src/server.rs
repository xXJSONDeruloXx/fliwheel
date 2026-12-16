//! Runs one game at a time and serves everything a frontend needs.
//!
//! HTTP serves the pages (`/` the app's library, `/play` the device and game view, `/phone`
//! the phone page), the game list, artwork, audio files and the settings API. A WebSocket on
//! its own port carries compressed frames one way and button, wheel and touch input the other.

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use flate2::write::ZlibEncoder;
use flate2::Compression;
use fliwheel_core::gui::{ButtonCallback, ScrollCallback, TakeControls};
use fliwheel_core::sys::eapp::{
    bundle_save_dir, valid_key_lines, Eapp, EappKey, WheelTouch, AUDIO_EVENT_MUSIC, AUDIO_EVENT_MUSIC_PAUSE,
    AUDIO_EVENT_MUSIC_STOP, AUDIO_EVENT_PRELOAD, AUDIO_EVENT_VOICE, AUDIO_EVENT_VOICE_STOP,
};
use serde_json::{json, Value};

use crate::config::{self, GameSettings, Settings};
use crate::db;
use crate::{firmware, ipod_usb, nano3g, usbip};
use crate::library::{self, Game};
use crate::states;

const APP_PAGE: &str = include_str!("../web/app.html");
const PLAY_PAGE: &str = include_str!("../web/index.html");
const IPOD_JS: &str = include_str!("../web/ipod.js");
const HOUSINGS_JS: &str = include_str!("../web/housings.js");

/// Opens a native folder picker; the desktop app supplies one.
pub type FolderPicker = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

pub struct Options {
    /// Settings, keys, imported games and caches live here.
    pub data_dir: PathBuf,
    /// "127.0.0.1" for the app alone, "0.0.0.0" to let phones on the network in.
    pub bind: String,
    /// 0 picks a free port; the WebSocket always takes a free one.
    pub http_port: u16,
    /// Folders scanned besides the player's own (the Android app's games folder, a LAN
    /// server's `--library`).
    pub extra_folders: Vec<PathBuf>,
    /// Music folders every game gets besides the player's own (the Android app's music
    /// folder in shared storage).
    pub extra_music_folders: Vec<PathBuf>,
    /// `/` shows the app's library (true) or the phone page (false).
    pub app: bool,
    pub pick_folder: Option<FolderPicker>,
}

pub struct Running {
    pub http_port: u16,
    pub ws_port: u16,
    pub shared: Arc<Shared>,
}

/// The running game's input side.
struct Session {
    id: String,
    platform: u32,
    title: String,
    stop: Arc<AtomicBool>,
    keys: HashMap<EappKey, ButtonCallback>,
    wheel: Option<ScrollCallback>,
    /// A finger resting on the wheel: only the latest report counts.
    touch: WheelTouch,
    /// Save states, rewind and fast-forward requests for the game thread.
    ctl: Arc<Mutex<states::GameCtl>>,
    /// Where this game's save-state slots live.
    slots: PathBuf,
    /// Firmware mode: Apple's RetailOS on the emulated iPod, in place of a game.
    fw: Option<Arc<firmware::Link>>,
}

/// The library entry that boots Apple's own firmware rather than a game.
pub const FIRMWARE_ID: &str = "ipod-firmware";
/// The same for the iPod nano (3rd generation).
pub const NANO3G_ID: &str = "ipod-nano3g-firmware";

fn is_firmware(id: &str) -> bool {
    id == FIRMWARE_ID || id == NANO3G_ID
}

fn start_firmware(shared: &Arc<Shared>, id: &str, cold: bool) -> Result<String, String> {
    let _starting = shared.starting.lock().unwrap();
    stop_session(shared);
    let nano = id == NANO3G_ID;
    // Restart: forget the parked iPod (written just now by the stop) and boot it afresh.
    if cold {
        if nano {
            nano3g::forget_parked(&nano3g::dir(&shared.opts.data_dir));
        } else {
            firmware::forget_parked(&firmware::drive_path(&firmware::dir(&shared.opts.data_dir)));
        }
    }
    let stops_at_start = shared.stops.load(Ordering::SeqCst);
    let link = firmware::Link::new();
    let run_link = link.clone();
    let spawned = if nano {
        let dir = nano3g::dir(&shared.opts.data_dir);
        let (drive, osos) = nano3g::prepare(&dir, &shared.folders(), nano3g::download)?;
        let booted = nano3g::build(&drive, osos, &shared.games.read().unwrap().clone())?;
        if shared.stops.load(Ordering::SeqCst) != stops_at_start {
            return Err("cancelled".into());
        }
        thread::Builder::new()
            .name("ipod-nano3g".into())
            .stack_size(16 << 20)
            .spawn(move || nano3g::run(booted, &drive, run_link))
    } else {
        let dir = firmware::dir(&shared.opts.data_dir);
        let drive = firmware::prepare(&dir, firmware::download)?;
        let booted = firmware::build(&drive, &shared.games.read().unwrap().clone())?;
        if shared.stops.load(Ordering::SeqCst) != stops_at_start {
            return Err("cancelled".into());
        }
        thread::Builder::new()
            .name("ipod-firmware".into())
            .stack_size(16 << 20)
            .spawn(move || firmware::run(booted, &drive, run_link))
    };
    spawned.map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let title = if nano { "iPod nano" } else { "iPod" }.to_string();
    *shared.session.lock().unwrap() = Some(Session {
        id: id.into(),
        platform: 1,
        title: title.clone(),
        stop: stop.clone(),
        keys: HashMap::new(),
        wheel: None,
        touch: Default::default(),
        ctl: Default::default(),
        slots: PathBuf::new(),
        fw: Some(link.clone()),
    });
    // Frame pump: RGB565 frames for the page, and the speed once a second for its readout.
    let shared2 = shared.clone();
    thread::spawn(move || {
        let mut seen = 0;
        let mut speed_at = Instant::now();
        let mut reported = false;
        while !stop.load(Ordering::SeqCst) {
            if let Some(e) = link.error.lock().unwrap().clone() {
                if !reported {
                    error!("firmware: {e}");
                    reported = true;
                }
            }
            if let Some((seq, rgba)) = link.frame_since(seen) {
                seen = seq;
                let mut px = Vec::with_capacity(320 * 240 * 2);
                for p in rgba.chunks_exact(4) {
                    let (r, g, b) = (u32::from(p[0]), u32::from(p[1]), u32::from(p[2]));
                    let v = ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3);
                    px.extend_from_slice(&(v as u16).to_le_bytes());
                }
                let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
                let _ = z.write_all(&px);
                if let Ok(bytes) = z.finish() {
                    let mut f = shared2.frame.lock().unwrap();
                    f.0 += 1;
                    f.1 = Arc::new(bytes);
                }
            }
            if speed_at.elapsed() >= Duration::from_secs(1) {
                speed_at = Instant::now();
                let pct = link.speed.load(Ordering::Relaxed);
                let mhz = link.clock.load(Ordering::Relaxed);
                push_event(&shared2, json!({"a": "fps", "v": pct as f64 * 0.3, "t": format!("{pct}% · {mhz} MHz")}));
            }
            thread::sleep(Duration::from_millis(16));
        }
        link.quit.store(true, Ordering::SeqCst);
    });
    info!("started Apple's {title} firmware");
    Ok(title)
}

pub struct Shared {
    opts: Options,
    ws_port: u16,
    http_port: u16,
    settings: Mutex<Settings>,
    games: RwLock<Vec<Game>>,
    session: Mutex<Option<Session>>,
    /// Latest frame: sequence number and zlib-compressed RGB565.
    frame: Mutex<(u64, Arc<Vec<u8>>)>,
    /// Audio messages for the page, numbered so each client sends each once.
    events: Mutex<(u64, VecDeque<(u64, String)>)>,
    /// Audio files the page may fetch, by token.
    audio: Mutex<HashMap<String, PathBuf>>,
    /// Counts stops, so a game still loading knows it was stopped meanwhile.
    stops: std::sync::atomic::AtomicU64,
    /// Held while a game starts.
    starting: Mutex<()>,
    /// `FLIWHEEL_MUSIC_DIR` as fliwheel was started with it: kept beside the Settings
    /// folders, since each game's own value is set from both.
    music_env: Vec<PathBuf>,
}

impl Shared {
    /// Every folder games take songs from: Settings, the app's own, then the environment's.
    fn music_folders(&self) -> Vec<PathBuf> {
        let s = self.settings.lock().unwrap();
        let mut v: Vec<PathBuf> = s.music_folders.iter().map(PathBuf::from).collect();
        v.extend(self.opts.extra_music_folders.iter().cloned());
        v.extend(self.music_env.iter().cloned());
        v
    }

    fn imported_dir(&self) -> PathBuf {
        self.opts.data_dir.join("imported")
    }

    fn keys_path(&self) -> PathBuf {
        self.opts.data_dir.join("keys.txt")
    }

    fn folders(&self) -> Vec<PathBuf> {
        let s = self.settings.lock().unwrap();
        let mut v: Vec<PathBuf> = s.folders.iter().map(PathBuf::from).collect();
        v.extend(self.opts.extra_folders.iter().cloned());
        v.push(self.imported_dir());
        v
    }

    pub fn rescan(&self) {
        let t = Instant::now();
        let games = library::scan(&self.folders());
        info!("library: {} games in {:?}", games.len(), t.elapsed());
        *self.games.write().unwrap() = games;
    }

    fn save_settings(&self) {
        let s = self.settings.lock().unwrap().clone();
        if let Err(e) = config::save(&self.opts.data_dir, &s) {
            error!("saving settings: {}", e);
        }
    }

    fn game(&self, id: &str) -> Option<Game> {
        self.games.read().unwrap().iter().find(|g| g.id == id).cloned()
    }

    /// The model and wheel mode a game starts with: the player's choice, else the
    /// database's, else the first model that can run.
    fn resolved(&self, g: &Game) -> (u32, String) {
        let s = self.settings.lock().unwrap();
        let mine = s.games.get(&g.id).cloned().unwrap_or_default();
        let model = mine
            .model
            .filter(|m| g.platforms.contains(m))
            .or_else(|| g.platforms.iter().copied().find(|p| !g.locked.contains(p)))
            .unwrap_or(g.platforms[0]);
        let wheel = mine
            .wheel
            .or_else(|| db::get(&g.id).and_then(|e| e.wheel.clone()))
            .unwrap_or_else(|| "press".into());
        (model, wheel)
    }

    fn lan_url(&self) -> Option<String> {
        (self.opts.bind == "0.0.0.0").then(|| format!("http://{}:{}/phone", lan_ip().unwrap_or_default(), self.http_port))
    }
}

fn push_event(shared: &Shared, msg: Value) {
    let mut ev = shared.events.lock().unwrap();
    ev.0 += 1;
    let seq = ev.0;
    ev.1.push_back((seq, msg.to_string()));
    while ev.1.len() > 256 {
        ev.1.pop_front();
    }
}

fn audio_url(shared: &Shared, path: &Path) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let token = format!("{:016x}.{}", h.finish(), ext);
    shared.audio.lock().unwrap().insert(token.clone(), path.to_path_buf());
    format!("/audio/{}", token)
}

fn stop_session(shared: &Shared) {
    // A start still in progress sees this and stops the game it was starting.
    shared.stops.fetch_add(1, Ordering::SeqCst);
    let taken = shared.session.lock().unwrap().take();
    if let Some(s) = taken {
        s.stop.store(true, Ordering::SeqCst);
        // Apple's firmware parks itself on the way out; wait, so the next start and the
        // library's art see the parked iPod.
        if let Some(fw) = &s.fw {
            fw.quit.store(true, Ordering::SeqCst);
            let t = Instant::now();
            while !fw.done.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(10));
            }
        }
        info!("stopped {}", s.title);
    }
    push_event(shared, json!({"a": "stop"}));
}

fn start_session(shared: &Arc<Shared>, id: &str, platform: u32) -> Result<String, String> {
    if is_firmware(id) {
        return start_firmware(shared, id, false);
    }
    let game = shared.game(id).ok_or_else(|| format!("no game {}", id))?;
    let platform = if game.platforms.contains(&platform) { platform } else { game.platforms[0] };
    if game.locked.contains(&platform) {
        return Err(format!(
            "{} is a purchased copy and needs your key. Add it under Settings, Keys.",
            game.title
        ));
    }
    // One start at a time; a stop that arrives meanwhile cancels this one.
    let _starting = shared.starting.lock().unwrap();
    stop_session(shared);
    let stops_at_start = shared.stops.load(Ordering::SeqCst);

    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let dir = game.dir.clone();
    let stop_game = stop.clone();
    let env = db::env_for(&game.id);
    let shared_game = shared.clone();
    let stop_mine = stop.clone();
    let ctl = Arc::new(Mutex::new(states::GameCtl {
        rewind_enabled: shared.settings.lock().unwrap().rewind,
        ..Default::default()
    }));
    let ctl_game = ctl.clone();
    let slots = states::slot_dir(&shared.opts.data_dir, &game.id, platform);
    let slots_game = slots.clone();
    let music = std::env::join_paths(shared.music_folders()).ok().filter(|v| !v.is_empty());
    thread::Builder::new()
        .name(format!("game-{}", game.id))
        .stack_size(16 << 20)
        .spawn(move || {
            // Options are read from the environment when the bundle is opened, and
            // each thread caches its own copy, so set them here for this game alone.
            std::env::set_var("FLIWHEEL_PLATFORM", platform.to_string());
            for k in db::ALL_ENV {
                std::env::remove_var(k);
            }
            for (k, v) in env {
                std::env::set_var(k, v);
            }
            match &music {
                Some(m) => std::env::set_var("FLIWHEEL_MUSIC_DIR", m),
                None => std::env::remove_var("FLIWHEEL_MUSIC_DIR"),
            }
            let mut system = match Eapp::from_bundle_dir(&dir) {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx.send(Err(format!("{:?}", e)));
                    return;
                }
            };
            system.set_frame_rate(Some(30.0));
            let title = system.title().to_string();
            let render = system.render_callback();
            let audio = system.audio_event_queue();
            let touch = system.wheel_touch();
            let controls = system.take_controls();
            let _ = tx.send(Ok((title, render, audio, controls, touch)));
            // The game's frame rate, once a second, for the page's optional readout.
            let mut fps_at = (Instant::now(), system.frame_count());
            let mut rewind = states::Rewind::new();
            let mut speed = None;
            let events = |v: Value| push_event(&shared_game, v);
            while !stop_game.load(Ordering::SeqCst) {
                let t = Instant::now();
                // Save and load requests, rewinding and fast-forward, between batches.
                if !states::service(&mut system, &ctl_game, &mut rewind, &mut speed, &slots_game, &events) {
                    fps_at = (Instant::now(), system.frame_count());
                    thread::sleep(Duration::from_millis(5));
                    continue;
                }
                let since = fps_at.0.elapsed();
                if since >= Duration::from_secs(1) {
                    let frames = system.frame_count();
                    let fps = (frames - fps_at.1) as f64 / since.as_secs_f64();
                    push_event(&shared_game, json!({"a": "fps", "v": (fps * 10.0).round() / 10.0}));
                    fps_at = (Instant::now(), frames);
                }
                if let Err(e) = system.run_cycles(100_000) {
                    error!("game stopped: {:?}", e);
                    break;
                }
                // The game quit back to the iPod's menu (its own Exit): end the session
                // and send the page back to the library.
                if system.guest_finished() {
                    info!("the game quit to the menu");
                    let mut s = shared_game.session.lock().unwrap();
                    if s.as_ref().is_some_and(|s| Arc::ptr_eq(&s.stop, &stop_mine)) {
                        *s = None;
                    }
                    drop(s);
                    stop_game.store(true, Ordering::SeqCst);
                    push_event(&shared_game, json!({"a": "exit"}));
                    break;
                }
                // A halted game returns at once; don't spin. (Not "the batch was quick":
                // a native pixel loop can finish a whole batch in microseconds.)
                if system.is_halted() {
                    thread::sleep(Duration::from_millis(5));
                }
                let _ = t;
            }
        })
        .map_err(|e| e.to_string())?;

    let started = rx.recv_timeout(Duration::from_secs(30));
    if shared.stops.load(Ordering::SeqCst) != stops_at_start {
        // The player left while the game was loading.
        stop.store(true, Ordering::SeqCst);
        return Err("cancelled".into());
    }
    let (_title, mut render, audio_queue, controls, touch) = match started {
        Ok(r) => r?,
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            return Err("the game did not start".into());
        }
    };
    let title = game.title.clone();

    let (keys, wheel) = match controls {
        Some(b) => (b.keys, b.wheel),
        None => (HashMap::new(), None),
    };
    *shared.session.lock().unwrap() = Some(Session {
        id: game.id.clone(),
        platform,
        title: title.clone(),
        stop: stop.clone(),
        keys,
        wheel,
        touch,
        ctl,
        slots,
        fw: None,
    });

    // Frame and audio pump.
    let shared2 = shared.clone();
    thread::spawn(move || {
        let mut argb = Vec::new();
        let mut last_hash = 0u64;
        while !stop.load(Ordering::SeqCst) {
            let t = Instant::now();
            let (w, h) = render(&mut argb);
            if w >= 320 && h >= 240 && argb.len() >= w * 240 {
                let mut px = Vec::with_capacity(320 * 240 * 2);
                for y in 0..240 {
                    for x in 0..320 {
                        let p = argb[y * w + x];
                        let v = (((p >> 19) & 0x1f) << 11) | (((p >> 10) & 0x3f) << 5) | ((p >> 3) & 0x1f);
                        px.extend_from_slice(&(v as u16).to_le_bytes());
                    }
                }
                let mut hsh = std::collections::hash_map::DefaultHasher::new();
                px.hash(&mut hsh);
                let hv = hsh.finish();
                if hv != last_hash {
                    last_hash = hv;
                    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
                    let _ = z.write_all(&px);
                    if let Ok(bytes) = z.finish() {
                        let mut f = shared2.frame.lock().unwrap();
                        f.0 += 1;
                        f.1 = Arc::new(bytes);
                    }
                }
            }
            let pending: Vec<_> = audio_queue.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
            for ev in pending {
                match ev.resource_type {
                    AUDIO_EVENT_MUSIC_STOP => push_event(&shared2, json!({"a": "mstop"})),
                    AUDIO_EVENT_MUSIC_PAUSE => push_event(&shared2, json!({"a": "mpause", "v": ev.resource_index})),
                    AUDIO_EVENT_MUSIC => {
                        if let Some(p) = ev.host_path.as_deref() {
                            let u = audio_url(&shared2, p);
                            push_event(&shared2, json!({"a": "music", "u": u, "r": ev.resource_index != 0}));
                        }
                    }
                    AUDIO_EVENT_VOICE_STOP => push_event(&shared2, json!({"a": "sstop", "h": ev.resource_index})),
                    AUDIO_EVENT_PRELOAD => {
                        if let Some(p) = ev.host_path.as_deref() {
                            let u = audio_url(&shared2, p);
                            push_event(&shared2, json!({"a": "pre", "u": u}));
                        }
                    }
                    AUDIO_EVENT_VOICE => {
                        if let Some(p) = ev.host_path.as_deref() {
                            let u = audio_url(&shared2, p);
                            push_event(
                                &shared2,
                                json!({"a": "sfx", "u": u, "h": ev.resource_index, "r": ev.rate, "v": ev.volume}),
                            );
                        }
                    }
                    _ => {
                        if let Some(p) = ev.host_path.as_deref() {
                            let u = audio_url(&shared2, p);
                            push_event(&shared2, json!({"a": "sfx", "u": u}));
                        }
                    }
                }
            }
            let spent = t.elapsed();
            if spent < Duration::from_millis(16) {
                thread::sleep(Duration::from_millis(16) - spent);
            }
        }
    });
    info!("started {} ({}) on platform {}", title, game.id, platform);
    Ok(title)
}

fn key_for(name: &str) -> Option<EappKey> {
    Some(match name {
        "action" => EappKey::Action,
        "menu" => EappKey::Menu,
        "left" => EappKey::Left,
        "right" => EappKey::Right,
        "play" => EappKey::Down,
        "up" => EappKey::Up,
        _ => return None,
    })
}

fn handle_input(shared: &Shared, msg: &str) {
    let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
    let mut guard = shared.session.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    // The pause menu opened or closed, or the device slept or woke: 1 stops the game, 0 runs it.
    if let Some(p) = v.get("pz").and_then(|x| x.as_u64()) {
        match &s.fw {
            Some(fw) => fw.paused.store(p != 0, Ordering::Relaxed),
            None => s.ctl.lock().unwrap().paused = p != 0,
        }
    }
    if let Some(fw) = &s.fw {
        // RetailOS reads the wheel itself: buttons and detents, nothing else.
        if let (Some(k), Some(d)) = (v.get("k").and_then(|k| k.as_str()), v.get("d").and_then(|d| d.as_bool())) {
            fw.button(k, d);
        }
        // "f": the finger stays on the wheel until a "tu" lifts it.
        if let Some(w) = v.get("w").and_then(|w| w.as_f64()) {
            fw.turn_finger(w, v.get("f").is_some());
        }
        if v.get("tu").is_some() {
            fw.lift();
        }
        if v.get("rw").is_some() || v.get("ff").is_some() {
            drop(guard);
            push_event(shared, json!({"a": "time", "rw": false, "ff": null}));
        }
        return;
    }
    if let (Some(k), Some(d)) = (v.get("k").and_then(|k| k.as_str()), v.get("d").and_then(|d| d.as_bool())) {
        if let Some(cb) = key_for(k).and_then(|k| s.keys.get_mut(&k)) {
            cb(d);
        }
    }
    if let Some(w) = v.get("w").and_then(|w| w.as_f64()) {
        if let Some(cb) = s.wheel.as_mut() {
            cb((0.0, w as f32));
        }
    }
    if let Some(t) = v.get("t").and_then(|t| t.as_u64()) {
        *s.touch.lock().unwrap() = Some((t.min(255) as u8, Instant::now()));
    }
    // The finger lifted: stop at once rather than when the last report lapses.
    if v.get("tu").is_some() {
        *s.touch.lock().unwrap() = None;
    }
    // Rewind and fast-forward are held: 1 down, 0 up. Every screen hears the result.
    let rw = v.get("rw").and_then(|x| x.as_u64());
    let ff = v.get("ff").and_then(|x| x.as_u64());
    if rw.is_some() || ff.is_some() {
        let speed = shared.settings.lock().unwrap().ff_speed;
        let (now_rw, now_ff) = {
            let mut c = s.ctl.lock().unwrap();
            if let Some(r) = rw {
                c.rewinding = r != 0;
            }
            if let Some(f) = ff {
                c.fast = (f != 0).then_some(speed);
            }
            (c.rewinding, c.fast)
        };
        drop(guard);
        push_event(shared, json!({"a": "time", "rw": now_rw, "ff": now_ff}));
    }
}

/// A save or load on the running game's thread; waits for its answer.
fn state_op(shared: &Shared, op: states::StateOp) -> Result<String, String> {
    let (tx, rx) = mpsc::channel();
    {
        let s = shared.session.lock().unwrap();
        let s = s.as_ref().ok_or("no game is running")?;
        if s.fw.is_some() {
            return Err("Save states are for games; the iPod firmware keeps its own state on its drive.".into());
        }
        s.ctl.lock().unwrap().cmds.push_back(states::StateCmd { op, reply: tx });
    }
    rx.recv_timeout(Duration::from_secs(20)).map_err(|_| "the game did not answer".to_string())?
}

fn serve_ws(shared: Arc<Shared>, listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        let shared = shared.clone();
        thread::spawn(move || {
            let _ = stream.set_nodelay(true);
            let Ok(mut ws) = tungstenite::accept(stream) else { return };
            let _ = ws.get_mut().set_read_timeout(Some(Duration::from_millis(4)));
            let mut sent_frame = 0u64;
            // New clients hear only what happens from now on.
            let mut sent_event = shared.events.lock().unwrap().0;
            loop {
                // Take every input message that has arrived, not one per pass: a held
                // finger reports many times a second, and reading one per pass let them
                // queue up and replay after the finger lifted.
                let mut closed = false;
                for _ in 0..512 {
                    match ws.read() {
                        Ok(tungstenite::Message::Text(t)) => handle_input(&shared, &t),
                        Ok(tungstenite::Message::Close(_)) => {
                            closed = true;
                            break;
                        }
                        Ok(_) => {}
                        Err(tungstenite::Error::Io(e))
                            if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
                        {
                            break
                        }
                        Err(_) => {
                            closed = true;
                            break;
                        }
                    }
                }
                if closed {
                    break;
                }
                let frame = {
                    let f = shared.frame.lock().unwrap();
                    (f.0 != sent_frame).then(|| (f.0, f.1.clone()))
                };
                if let Some((seq, bytes)) = frame {
                    sent_frame = seq;
                    if ws.send(tungstenite::Message::Binary(bytes.to_vec())).is_err() {
                        break;
                    }
                }
                let msgs: Vec<(u64, String)> = {
                    let ev = shared.events.lock().unwrap();
                    ev.1.iter().filter(|(s, _)| *s > sent_event).cloned().collect()
                };
                for (seq, m) in msgs {
                    sent_event = seq;
                    if ws.send(tungstenite::Message::Text(m)).is_err() {
                        return;
                    }
                }
            }
        });
    }
}

fn respond(req: tiny_http::Request, status: u16, ctype: &str, body: Vec<u8>) {
    let header = tiny_http::Header::from_bytes("Content-Type", ctype).unwrap();
    let cache = tiny_http::Header::from_bytes("Cache-Control", "no-store").unwrap();
    let _ = req.respond(tiny_http::Response::from_data(body).with_status_code(status).with_header(header).with_header(cache));
}

/// A media file, honouring a `Range` request. Browsers fetch music in ranges and
/// seek to read an MP4's index: most games' m4a files keep it at the end (Sonic's
/// 5 MB level tunes), and without ranges Chromium fails them with a demuxer read
/// error, so the level played in silence.
fn respond_ranged(req: tiny_http::Request, ctype: &str, body: Vec<u8>) {
    let len = body.len();
    let range = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_string());
    let header = |k: &str, v: &str| tiny_http::Header::from_bytes(k, v).unwrap();
    let Some(range) = range else {
        let resp = tiny_http::Response::from_data(body)
            .with_header(header("Content-Type", ctype))
            .with_header(header("Accept-Ranges", "bytes"))
            .with_header(header("Cache-Control", "no-store"));
        let _ = req.respond(resp);
        return;
    };
    match byte_range(&range, len) {
        Some((start, end)) => {
            let resp = tiny_http::Response::from_data(body[start..=end].to_vec())
                .with_status_code(206)
                .with_header(header("Content-Type", ctype))
                .with_header(header("Accept-Ranges", "bytes"))
                .with_header(header("Content-Range", &format!("bytes {}-{}/{}", start, end, len)))
                .with_header(header("Cache-Control", "no-store"));
            let _ = req.respond(resp);
        }
        None => {
            let resp = tiny_http::Response::from_data(Vec::new())
                .with_status_code(416)
                .with_header(header("Content-Range", &format!("bytes */{}", len)));
            let _ = req.respond(resp);
        }
    }
}

/// The first range of a `Range: bytes=...` header over `len` bytes, inclusive.
fn byte_range(header: &str, len: usize) -> Option<(usize, usize)> {
    let spec = header.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    if len == 0 {
        return None;
    }
    let (start, end) = if a.is_empty() {
        let n: usize = b.parse().ok()?;
        if n == 0 {
            return None;
        }
        (len.saturating_sub(n), len - 1)
    } else {
        let start: usize = a.parse().ok()?;
        let end = if b.is_empty() { len - 1 } else { b.parse::<usize>().ok()?.min(len - 1) };
        (start, end)
    };
    (start <= end && start < len).then_some((start, end))
}

fn json_reply(req: tiny_http::Request, status: u16, v: Value) {
    respond(req, status, "application/json", v.to_string().into_bytes());
}

/// A page, read from the sources in a debug build so edits show on reload.
fn page(name: &str, built_in: &str) -> Vec<u8> {
    // FLIWHEEL_WEB_DIR serves the pages from a folder (editing them without a rebuild).
    if let Some(dir) = std::env::var_os("FLIWHEEL_WEB_DIR") {
        if let Ok(b) = std::fs::read(Path::new(&dir).join(name)) {
            return b;
        }
    }
    if cfg!(debug_assertions) {
        if let Ok(b) = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("web").join(name)) {
            return b;
        }
    }
    built_in.as_bytes().to_vec()
}

fn games_json(shared: &Shared) -> Value {
    let games = shared.games.read().unwrap().clone();
    let (plays, last) = {
        let s = shared.settings.lock().unwrap();
        (s.plays.clone(), s.last_played.clone())
    };
    let list: Vec<Value> = games
        .iter()
        .map(|g| {
            let (model, wheel) = shared.resolved(g);
            let e = db::get(&g.id);
            json!({
                "id": g.id, "title": g.title, "p": g.platforms, "locked": g.locked,
                "model": model, "wheel": wheel, "source": g.source,
                "status": e.map(|e| json!({"1": e.status.g5, "2": e.status.nano})),
                "note": e.and_then(|e| e.note.clone()),
                "db_wheel": e.and_then(|e| e.wheel.clone()),
                "plays": plays.get(&g.id).copied().unwrap_or(0),
                "last": last.get(&g.id).copied().unwrap_or(0),
            })
        })
        .collect();
    let mut list = list;
    if shared.settings.lock().unwrap().firmware {
        let dir = firmware::dir(&shared.opts.data_dir);
        let ready = firmware::is_ready(&dir);
        // The art is the screen it last showed; its time tells the page when to fetch it again.
        let art_v = std::fs::metadata(dir.join("screen.png"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        list.push(json!({
            "id": FIRMWARE_ID, "title": "iPod Firmware", "p": [1], "locked": [], "art_v": art_v,
            "model": 1, "wheel": "press", "source": "firmware", "firmware": true,
            "status": {"1": "playable"},
            "note": if ready { "Apple's own iPod software (RetailOS 1.3) on an emulated 5.5G iPod." }
                    else { "Apple's own iPod software (RetailOS 1.3) on an emulated 5.5G iPod. The first start downloads it from Apple (6.5 MB)." },
            "plays": plays.get(FIRMWARE_ID).copied().unwrap_or(0),
            "last": last.get(FIRMWARE_ID).copied().unwrap_or(0),
            "caption": "Apple's iPod software", "small": "RetailOS 1.3 · 5.5G",
        }));
        let dir = nano3g::dir(&shared.opts.data_dir);
        let art_v = std::fs::metadata(dir.join("screen.png"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        const NANO: &str = "Apple's own iPod nano software (RetailOS 1.1.3) on an emulated iPod nano (3rd generation).";
        let note = if nano3g::is_ready(&dir) {
            NANO.to_string()
        } else if nano3g::has_osos(&dir) {
            format!("{NANO} The first start downloads its firmware partition from Apple (61 MB).")
        } else {
            format!(
                "{NANO} It needs the decrypted {} from your own nano 3G (Apple only ships it encrypted), \
                 in {} or a library folder; the first start then downloads the rest from Apple (61 MB).",
                nano3g::OSOS,
                dir.display()
            )
        };
        list.push(json!({
            "id": NANO3G_ID, "title": "iPod nano Firmware", "p": [2], "locked": [], "art_v": art_v,
            "model": 2, "wheel": "press", "source": "firmware", "firmware": true,
            "status": {"2": "playable"},
            "note": note,
            "plays": plays.get(NANO3G_ID).copied().unwrap_or(0),
            "last": last.get(NANO3G_ID).copied().unwrap_or(0),
            "caption": "Apple's iPod nano software", "small": "RetailOS 1.1.3 · nano 3G",
        }));
    }
    json!({"games": list, "ws": shared.ws_port})
}

fn read_body(req: &mut tiny_http::Request) -> String {
    let mut body = String::new();
    let _ = req.as_reader().read_to_string(&mut body);
    body
}

fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("game");
    let s: String = base
        .chars()
        .map(|c| if c.is_alphanumeric() || " .-_[]()'&".contains(c) { c } else { '_' })
        .collect();
    let s = s.trim_matches(|c| c == '.' || c == ' ').to_string();
    if s.is_empty() { "game".into() } else { s }
}

/// Save an uploaded `.ipg`, a zipped bundle, or a `keys.txt`.
fn import(shared: &Shared, name: &str, body: &[u8]) -> Result<String, String> {
    let name = safe_name(name);
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".txt") {
        let added = add_keys(shared, &String::from_utf8_lossy(body))?;
        return Ok(format!("{} key lines added", added));
    }
    let dir = shared.imported_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if lower.ends_with(".ipg") {
        std::fs::write(dir.join(&name), body).map_err(|e| e.to_string())?;
        return Ok(format!("imported {}", name));
    }
    if lower.ends_with(".zip") {
        let stem = name[..name.len() - 4].to_string();
        let out = dir.join(&stem);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(body)).map_err(|e| e.to_string())?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let Some(rel) = entry.enclosed_name() else { continue };
            if rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with("__MACOSX")) {
                continue;
            }
            let path = out.join(rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        }
        return Ok(format!("imported {}", stem));
    }
    Err("Choose .ipg packages, zipped game folders, or a keys.txt.".into())
}

/// Append the well-formed lines of `text` to the key file; returns how many were new.
fn add_keys(shared: &Shared, text: &str) -> Result<usize, String> {
    let path = shared.keys_path();
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let have: std::collections::HashSet<String> = valid_key_lines(&existing).into_iter().collect();
    let new: Vec<String> = valid_key_lines(text).into_iter().filter(|l| !have.contains(l)).collect();
    if new.is_empty() {
        return Ok(0);
    }
    let mut out = existing;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for l in &new {
        out.push_str(l);
        out.push('\n');
    }
    std::fs::create_dir_all(&shared.opts.data_dir).map_err(|e| e.to_string())?;
    std::fs::write(&path, out).map_err(|e| e.to_string())?;
    Ok(new.len())
}

fn key_summary(shared: &Shared) -> Value {
    let lines = valid_key_lines(&std::fs::read_to_string(shared.keys_path()).unwrap_or_default());
    let accounts = lines.iter().filter(|l| l.starts_with("account")).count();
    let games = shared.games.read().unwrap();
    let locked: Vec<Value> = games
        .iter()
        .filter(|g| !g.locked.is_empty())
        .map(|g| json!({"id": g.id, "title": g.title, "locked": g.locked}))
        .collect();
    json!({
        "path": shared.keys_path().display().to_string(),
        "accounts": accounts,
        "contents": lines.len() - accounts,
        "locked": locked,
        "ready": games.iter().filter(|g| g.locked.len() < g.platforms.len()).count(),
    })
}

/// Each request on its own thread: a game that takes seconds to start must not hold up
/// artwork, settings, or the stop that cancels it.
fn serve_http(shared: Arc<Shared>, server: tiny_http::Server) {
    for req in server.incoming_requests() {
        let shared = shared.clone();
        thread::spawn(move || handle_request(&shared, req));
    }
}

fn handle_request(shared: &Arc<Shared>, mut req: tiny_http::Request) {
    {
        let url = req.url().to_string();
        let (path, query) = url.split_once('?').unwrap_or((url.as_str(), ""));
        let path = path.to_string();
        let query = query.to_string();
        let get = *req.method() == tiny_http::Method::Get;
        log::debug!("{} {}", req.method(), url);
        match (get, path.as_str()) {
            (true, "/") => {
                let (name, built_in) = if shared.opts.app { ("app.html", APP_PAGE) } else { ("index.html", PLAY_PAGE) };
                respond(req, 200, "text/html; charset=utf-8", page(name, built_in))
            }
            (true, "/app") => respond(req, 200, "text/html; charset=utf-8", page("app.html", APP_PAGE)),
            (true, "/ipod.js") => respond(req, 200, "text/javascript; charset=utf-8", page("ipod.js", IPOD_JS)),
            (true, "/housings.js") => respond(req, 200, "text/javascript; charset=utf-8", page("housings.js", HOUSINGS_JS)),
            (true, "/play") | (true, "/phone") => {
                respond(req, 200, "text/html; charset=utf-8", page("index.html", PLAY_PAGE))
            }
            (true, "/api/games") => json_reply(req, 200, games_json(&shared)),
            (true, "/api/state") => {
                let s = shared.session.lock().unwrap();
                let v = s.as_ref().map(|s| json!({"id": s.id, "p": s.platform, "title": s.title}));
                json_reply(req, 200, json!({"session": v}));
            }
            // Software updates: is a newer release out, and fetch and start it.
            // `?as=1.0.0` checks as if this were that version (to try the update path).
            (true, "/api/update") => {
                let pretend = query.split('&').find_map(|kv| kv.strip_prefix("as=")).map(str::to_string);
                json_reply(req, 200, crate::update::check(pretend.as_deref().unwrap_or(crate::VERSION)))
            }
            // iOS apps cannot install apps: the player installs the new IPA with the app
            // they sideloaded fliwheel with.
            (false, "/api/update") if cfg!(target_os = "ios") => match crate::update::latest() {
                Ok(l) => json_reply(req, 200, json!({"ok": true, "action": "sideload", "version": l.version})),
                Err(e) => json_reply(req, 500, json!({"ok": false, "error": e})),
            },
            (false, "/api/update") => {
                let dir = shared.opts.data_dir.join("updates");
                match crate::update::download(&dir) {
                    Ok((path, latest)) => match crate::update::install(&path, &latest.page) {
                        Ok(action) => {
                            json_reply(req, 200, json!({"ok": true, "action": action, "path": path.display().to_string(), "version": latest.version}));
                            // The Windows installer replaces this app: get out of its way.
                            if action == "installing" {
                                thread::spawn(|| {
                                    thread::sleep(Duration::from_millis(1500));
                                    std::process::exit(0);
                                });
                            }
                        }
                        Err(e) => json_reply(req, 500, json!({"ok": false, "error": e})),
                    },
                    Err(e) => json_reply(req, 500, json!({"ok": false, "error": e})),
                }
            }
            (true, "/api/info") => {
                let s = shared.settings.lock().unwrap().clone();
                json_reply(
                    req,
                    200,
                    json!({
                        "version": crate::VERSION, "os": std::env::consts::OS,
                        "data_dir": shared.opts.data_dir.display().to_string(),
                        "imported_dir": shared.imported_dir().display().to_string(),
                        "extra_folders": shared.opts.extra_folders.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                        "lan_url": shared.lan_url(), "lan_setting": s.lan,
                        "can_pick_folder": shared.opts.pick_folder.is_some(),
                        "suggested": library::suggested_folders().iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                        "extra_music_folders": shared.opts.extra_music_folders.iter().chain(shared.music_env.iter()).map(|p| p.display().to_string()).collect::<Vec<_>>(),
                        "music_suggested": library::suggested_music_folders().iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                    }),
                )
            }
            (true, "/api/settings") => {
                let s = shared.settings.lock().unwrap().clone();
                json_reply(req, 200, json!(s));
            }
            (false, "/api/settings") => {
                // A partial object: only the fields given change.
                let patch: Value = serde_json::from_str(&read_body(&mut req)).unwrap_or(Value::Null);
                let rescan = patch.get("folders").is_some();
                let result = {
                    let mut s = shared.settings.lock().unwrap();
                    let mut cur = serde_json::to_value(&*s).unwrap();
                    if let (Some(c), Some(p)) = (cur.as_object_mut(), patch.as_object()) {
                        for (k, v) in p {
                            // null puts a field back to its default.
                            if v.is_null() {
                                c.remove(k);
                            } else {
                                c.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    serde_json::from_value::<Settings>(cur).map(|n| *s = n)
                };
                match result {
                    Ok(()) => {
                        shared.save_settings();
                        // Rewind turned on or off applies to the game already running.
                        let rewind = shared.settings.lock().unwrap().rewind;
                        if let Some(s) = shared.session.lock().unwrap().as_ref() {
                            s.ctl.lock().unwrap().rewind_enabled = rewind;
                        }
                        if rescan {
                            shared.rescan();
                        }
                        json_reply(req, 200, json!({"ok": true}))
                    }
                    Err(e) => json_reply(req, 400, json!({"ok": false, "error": e.to_string()})),
                }
            }
            (false, "/api/game-settings") => {
                // {"id": "...", "model": 2, "wheel": "touch"}; null clears a field.
                let v: Value = serde_json::from_str(&read_body(&mut req)).unwrap_or(Value::Null);
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                {
                    let mut s = shared.settings.lock().unwrap();
                    let e = s.games.entry(id.clone()).or_default();
                    if let Some(m) = v.get("model") {
                        e.model = m.as_u64().map(|m| m as u32);
                    }
                    if let Some(w) = v.get("wheel") {
                        e.wheel = w.as_str().map(|w| w.to_string());
                    }
                    if *e == GameSettings::default() {
                        s.games.remove(&id);
                    }
                }
                shared.save_settings();
                json_reply(req, 200, json!({"ok": true}));
            }
            (false, "/api/folders") => {
                let v: Value = serde_json::from_str(&read_body(&mut req)).unwrap_or(Value::Null);
                let mut err = None;
                {
                    let mut s = shared.settings.lock().unwrap();
                    if let Some(add) = v.get("add").and_then(|x| x.as_str()) {
                        let p = PathBuf::from(add.trim());
                        if !p.is_dir() {
                            err = Some(format!("{} is not a folder", add));
                        } else if !s.folders.iter().any(|f| Path::new(f) == p) {
                            s.folders.push(p.display().to_string());
                        }
                    }
                    if let Some(rm) = v.get("remove").and_then(|x| x.as_str()) {
                        s.folders.retain(|f| f != rm);
                    }
                }
                match err {
                    Some(e) => json_reply(req, 400, json!({"ok": false, "error": e})),
                    None => {
                        shared.save_settings();
                        shared.rescan();
                        json_reply(req, 200, json!({"ok": true}))
                    }
                }
            }
            (false, "/api/music-folders") => {
                // {"add": path} or {"remove": path}; the next game started uses the change.
                let v: Value = serde_json::from_str(&read_body(&mut req)).unwrap_or(Value::Null);
                let mut err = None;
                {
                    let mut s = shared.settings.lock().unwrap();
                    if let Some(add) = v.get("add").and_then(|x| x.as_str()) {
                        let p = PathBuf::from(add.trim());
                        if !p.is_dir() {
                            err = Some(format!("{} is not a folder", add));
                        } else if !s.music_folders.iter().any(|f| Path::new(f) == p) {
                            s.music_folders.push(p.display().to_string());
                        }
                    }
                    if let Some(rm) = v.get("remove").and_then(|x| x.as_str()) {
                        s.music_folders.retain(|f| f != rm);
                    }
                }
                match err {
                    Some(e) => json_reply(req, 400, json!({"ok": false, "error": e})),
                    None => {
                        shared.save_settings();
                        json_reply(req, 200, json!({"ok": true}))
                    }
                }
            }
            (true, "/api/music") => {
                // How many songs the music folders hold (a walk of the folders, no tags read).
                let n = fliwheel_core::sys::eapp::music::host_files(&shared.music_folders()).len();
                json_reply(req, 200, json!({"songs": n}))
            }
            (false, "/api/pick-folder") => {
                let picked = shared.opts.pick_folder.as_ref().and_then(|f| f());
                json_reply(req, 200, json!({"path": picked.map(|p| p.display().to_string())}));
            }
            (false, "/api/rescan") => {
                shared.rescan();
                json_reply(req, 200, json!({"ok": true}));
            }
            (true, "/api/keys") => json_reply(req, 200, key_summary(&shared)),
            (false, "/api/keys") => {
                let text = read_body(&mut req);
                match add_keys(&shared, &text) {
                    Ok(n) => {
                        shared.rescan();
                        json_reply(req, 200, json!({"ok": true, "added": n, "summary": key_summary(&shared)}))
                    }
                    Err(e) => json_reply(req, 500, json!({"ok": false, "error": e})),
                }
            }
            (false, "/api/import") => {
                let name = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("name="))
                    .map(percent_decode)
                    .unwrap_or_default();
                let mut body = Vec::new();
                let _ = req.as_reader().read_to_end(&mut body);
                match import(&shared, &name, &body) {
                    Ok(m) => {
                        shared.rescan();
                        json_reply(req, 200, json!({"ok": true, "message": m}))
                    }
                    Err(e) => json_reply(req, 400, json!({"ok": false, "error": e})),
                }
            }
            (false, "/api/delete-saves") => {
                let v: Value = serde_json::from_str(&read_body(&mut req)).unwrap_or(Value::Null);
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
                match shared.game(id) {
                    Some(g) => {
                        let running = shared.session.lock().unwrap().as_ref().map(|s| s.id == g.id).unwrap_or(false);
                        if running {
                            json_reply(req, 409, json!({"ok": false, "error": "Quit the game first."}))
                        } else {
                            let _ = std::fs::remove_dir_all(bundle_save_dir(&g.dir));
                            json_reply(req, 200, json!({"ok": true}))
                        }
                    }
                    None => json_reply(req, 404, json!({"ok": false, "error": "no such game"})),
                }
            }
            (false, "/api/start") => {
                let v: Value = serde_json::from_str(&read_body(&mut req)).unwrap_or(Value::Null);
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let p = match v.get("p").and_then(|x| x.as_u64()) {
                    Some(p) => p as u32,
                    None => shared.game(&id).map(|g| shared.resolved(&g).0).unwrap_or(1),
                };
                let started = if is_firmware(&id) {
                    start_firmware(&shared, &id, v.get("cold").and_then(|x| x.as_bool()).unwrap_or(false))
                } else {
                    start_session(&shared, &id, p)
                };
                match started {
                    Ok(title) => {
                        // The iPod's Games menu counts plays; Recently Played orders by the last.
                        {
                            let mut s = shared.settings.lock().unwrap();
                            *s.plays.entry(id.clone()).or_insert(0) += 1;
                            let now = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            s.last_played.insert(id.clone(), now);
                        }
                        shared.save_settings();
                        json_reply(req, 200, json!({"ok": true, "title": title}))
                    }
                    Err(e) => json_reply(req, 500, json!({"ok": false, "error": e})),
                }
            }
            (false, "/api/stop") => {
                stop_session(&shared);
                json_reply(req, 200, json!({"ok": true}));
            }
            // Save-state slots of the running game.
            (true, "/api/savestates") => {
                let dir = slot_dir_for(&shared, &query);
                match dir {
                    Some(d) => json_reply(req, 200, json!({"slots": states::list_slots(&d), "count": states::SLOTS})),
                    None => json_reply(req, 404, json!({"error": "no game is running"})),
                }
            }
            (true, "/api/savestate-thumb") => {
                let slot = query_u32(&query, "slot").unwrap_or(0);
                let dir = slot_dir_for(&shared, &query);
                match dir.and_then(|d| states::thumb(&d, slot)) {
                    Some(png) => respond(req, 200, "image/png", png),
                    None => respond(req, 404, "text/plain", b"empty".to_vec()),
                }
            }
            (false, "/api/savestate") => {
                let v: Value = serde_json::from_str(&read_body(&mut req)).unwrap_or(Value::Null);
                let slot = v.get("slot").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                let op = match v.get("op").and_then(|x| x.as_str()) {
                    Some("load") => states::StateOp::Load(slot),
                    _ => states::StateOp::Save(slot),
                };
                if slot >= states::SLOTS {
                    return json_reply(req, 400, json!({"ok": false, "error": "no such slot"}));
                }
                match state_op(&shared, op) {
                    Ok(msg) => json_reply(req, 200, json!({"ok": true, "msg": msg})),
                    Err(e) => json_reply(req, 200, json!({"ok": false, "error": e})),
                }
            }
            (true, p) if p.starts_with("/art/") => {
                let id = percent_decode(&p[5..]);
                if id == FIRMWARE_ID {
                    respond(req, 200, "image/png", firmware::art(&firmware::dir(&shared.opts.data_dir)));
                    return;
                }
                if id == NANO3G_ID {
                    match nano3g::art(&nano3g::dir(&shared.opts.data_dir)) {
                        Some(png) => respond(req, 200, "image/png", png),
                        None => respond(req, 404, "text/plain", b"no art".to_vec()),
                    }
                    return;
                }
                match shared.game(&id).and_then(|g| std::fs::read(g.dir.join("iTunesArtwork")).ok()) {
                    Some(bytes) => respond(req, 200, "image/jpeg", bytes),
                    None => respond(req, 404, "text/plain", b"no art".to_vec()),
                }
            }
            (true, p) if p.starts_with("/audio/") => {
                let file = shared.audio.lock().unwrap().get(&p[7..]).cloned();
                match file.and_then(|f| std::fs::read(&f).ok().map(|b| (f, b))) {
                    Some((f, bytes)) => {
                        let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                        let ctype = match ext.as_str() {
                            "wav" => "audio/wav",
                            "mp3" => "audio/mpeg",
                            "m4a" | "mp4" | "aac" => "audio/mp4",
                            _ => "application/octet-stream",
                        };
                        respond_ranged(req, ctype, bytes)
                    }
                    None => respond(req, 404, "text/plain", b"no audio".to_vec()),
                }
            }
            _ => respond(req, 404, "text/plain", b"not found".to_vec()),
        }
    }
}

/// The save-state folder a request means: `id` and `p` in the query name a game and
/// model (the iPod interface lists a game's slots before starting it); else the
/// running game's.
fn slot_dir_for(shared: &Shared, query: &str) -> Option<PathBuf> {
    let id = query.split('&').find_map(|kv| kv.strip_prefix("id=")).map(percent_decode);
    match (id, query_u32(query, "p")) {
        (Some(id), Some(p)) if shared.game(&id).is_some() => Some(states::slot_dir(&shared.opts.data_dir, &id, p)),
        _ => shared.session.lock().unwrap().as_ref().map(|s| s.slots.clone()),
    }
}

/// A whole-number query parameter.
fn query_u32(query: &str, name: &str) -> Option<u32> {
    query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).and_then(|(_, v)| v.parse().ok()))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The address other devices on the network reach this machine at. Connecting a
/// UDP socket only picks the outgoing interface; nothing is sent.
pub fn lan_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.0.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// Start serving. Returns once both ports are open; the server runs on its own threads.
pub fn start(opts: Options) -> std::io::Result<Running> {
    std::fs::create_dir_all(&opts.data_dir)?;
    if std::env::var_os("FLIWHEEL_KEYS").is_none() {
        std::env::set_var("FLIWHEEL_KEYS", opts.data_dir.join("keys.txt"));
    }
    if std::env::var_os("FLIWHEEL_CACHE_DIR").is_none() {
        std::env::set_var("FLIWHEEL_CACHE_DIR", opts.data_dir.join("cache"));
    }
    let server = tiny_http::Server::http((opts.bind.as_str(), opts.http_port))
        .or_else(|_| tiny_http::Server::http((opts.bind.as_str(), 0)))
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::AddrInUse, e.to_string()))?;
    let http_port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let ws = TcpListener::bind((opts.bind.as_str(), if opts.http_port != 0 { http_port + 1 } else { 0 }))
        .or_else(|_| TcpListener::bind((opts.bind.as_str(), 0)))?;
    let ws_port = ws.local_addr()?.port();
    let settings = config::load(&opts.data_dir);
    let shared = Arc::new(Shared {
        opts,
        ws_port,
        http_port,
        settings: Mutex::new(settings),
        games: RwLock::new(Vec::new()),
        session: Mutex::new(None),
        frame: Mutex::new((0, Arc::new(Vec::new()))),
        events: Mutex::new((0, VecDeque::new())),
        audio: Mutex::new(HashMap::new()),
        stops: std::sync::atomic::AtomicU64::new(0),
        starting: Mutex::new(()),
        music_env: std::env::var_os("FLIWHEEL_MUSIC_DIR").map(|v| std::env::split_paths(&v).collect()).unwrap_or_default(),
    });
    shared.rescan();
    // Games synced to the 5.5G that RetailOS has decrypted play on their own too.
    let weak = Arc::downgrade(&shared);
    crate::unlocked::keep_in(shared.imported_dir().join(KEPT_DIR), move || {
        if let Some(s) = weak.upgrade() {
            s.rescan();
        }
    });
    let s2 = shared.clone();
    thread::spawn(move || serve_ws(s2, ws));
    let s3 = shared.clone();
    thread::spawn(move || serve_http(s3, server));
    let usb = std::env::var("FLIWHEEL_USBIP").unwrap_or_else(|_| USBIP_ADDR.into());
    if usb != "off" {
        if let Err(e) = usbip::serve(&usb, Arc::new(UsbExports(shared.clone()))) {
            warn!("USB/IP: not serving on {usb}: {e}");
        }
    }
    Ok(Running { http_port, ws_port, shared })
}

/// Where a computer attaches the emulated iPods over USB/IP (3240, USB/IP's own port, is often
/// taken by usbipd-win). `FLIWHEEL_USBIP` sets another address, or `off`.
pub const USBIP_ADDR: &str = "127.0.0.1:3241";
/// The nano's bus id on that server.
pub const NANO_BUSID: &str = "1-1";
/// The 5.5G's.
pub const IPOD_BUSID: &str = "1-2";
/// The imported folder's folder for games RetailOS decrypted (see [`crate::unlocked`]).
const KEPT_DIR: &str = "From the iPod";

/// An emulated iPod a computer can attach.
#[derive(Clone, Copy)]
enum UsbIpod {
    Nano,
    Video,
}

impl UsbIpod {
    const ALL: [UsbIpod; 2] = [UsbIpod::Nano, UsbIpod::Video];

    fn busid(self) -> &'static str {
        match self {
            UsbIpod::Nano => NANO_BUSID,
            UsbIpod::Video => IPOD_BUSID,
        }
    }

    fn model(self) -> &'static ipod_usb::Model {
        match self {
            UsbIpod::Nano => &ipod_usb::NANO3G,
            UsbIpod::Video => &ipod_usb::IPOD_5_5G,
        }
    }

    fn session_id(self) -> &'static str {
        match self {
            UsbIpod::Nano => NANO3G_ID,
            UsbIpod::Video => FIRMWARE_ID,
        }
    }

    fn dir(self, data_dir: &Path) -> PathBuf {
        match self {
            UsbIpod::Nano => nano3g::dir(data_dir),
            UsbIpod::Video => firmware::dir(data_dir),
        }
    }

    fn drive(self, dir: &Path) -> PathBuf {
        match self {
            UsbIpod::Nano => nano3g::drive_path(dir),
            UsbIpod::Video => firmware::drive_path(dir),
        }
    }

    fn ready(self, dir: &Path) -> bool {
        match self {
            UsbIpod::Nano => nano3g::is_ready(dir),
            UsbIpod::Video => firmware::is_ready(dir),
        }
    }

    fn on_usb(self) -> bool {
        match self {
            UsbIpod::Nano => nano3g::on_usb(),
            UsbIpod::Video => firmware::on_usb(),
        }
    }

    fn lend(self, dir: &Path, stop: impl FnOnce()) -> bool {
        match self {
            UsbIpod::Nano => nano3g::lend_to_usb(dir, stop),
            UsbIpod::Video => firmware::lend_to_usb(dir, stop),
        }
    }

    fn back(self) {
        match self {
            UsbIpod::Nano => nano3g::back_from_usb(),
            UsbIpod::Video => firmware::back_from_usb(),
        }
    }

    /// The FireWire GUID and serial number it presents: the nano's come from its drive, the
    /// 5.5G's from its boot ROM.
    fn identity(self, drive: &Path) -> Result<([u8; 8], String), String> {
        match self {
            UsbIpod::Nano => n3g::mkdisk::guid(drive)
                .map(|g| (g, ipod_usb::serial_number(&ipod_usb::NANO3G, g)))
                .map_err(|e| e.to_string()),
            UsbIpod::Video => firmware::identity(),
        }
    }
}

/// The emulated iPods a computer can attach as if plugged in, while Apple's firmware is on and
/// each one's drive exists.
struct UsbExports(Arc<Shared>);

impl UsbExports {
    fn offered(&self) -> impl Iterator<Item = (UsbIpod, PathBuf)> + '_ {
        let on = self.0.settings.lock().unwrap().firmware;
        UsbIpod::ALL
            .into_iter()
            .filter(move |_| on)
            .map(|d| (d, d.dir(&self.0.opts.data_dir)))
            .filter(|(d, dir)| d.ready(dir))
    }
}

impl usbip::Exports for UsbExports {
    fn list(&self) -> Vec<usbip::Info> {
        self.offered().filter(|(d, _)| !d.on_usb()).map(|(d, _)| ipod_usb::info(d.model(), d.busid())).collect()
    }

    fn import(&self, busid: &str) -> Option<(usbip::Info, Box<dyn usbip::Device>)> {
        let (dev, dir) = self.offered().find(|(d, _)| d.busid() == busid)?;
        let shared = self.0.clone();
        let lent = dev.lend(&dir, || {
            let running = shared.session.lock().unwrap().as_ref().is_some_and(|s| s.id == dev.session_id());
            if running {
                stop_session(&shared);
            }
        });
        if !lent {
            return None;
        }
        let drive = dev.drive(&dir);
        let name = dev.model().name;
        let disk = dev
            .identity(&drive)
            .and_then(|(guid, serial)| ipod_usb::IpodDisk::open(dev.model(), &drive, guid, serial).map_err(|e| e.to_string()));
        match disk {
            Ok(disk) => {
                info!("{name}: connected to a computer over USB");
                push_event(&shared, json!({"a": "usb", "on": true, "id": dev.session_id()}));
                Some((ipod_usb::info(dev.model(), dev.busid()), Box::new(Lent { disk, dev, shared, back: false })))
            }
            Err(e) => {
                warn!("{name}: cannot lend the drive: {e}");
                dev.back();
                None
            }
        }
    }
}

/// An iPod's drive while a computer has it.
struct Lent {
    disk: ipod_usb::IpodDisk,
    dev: UsbIpod,
    shared: Arc<Shared>,
    /// The drive was given back (the computer ejected it or let go).
    back: bool,
}

impl Lent {
    fn give_back(&mut self) {
        if !self.back {
            self.back = true;
            self.dev.back();
            info!("{}: disconnected from the computer", self.dev.model().name);
            push_event(&self.shared, json!({"a": "usb", "on": false, "id": self.dev.session_id()}));
        }
    }
}

impl usbip::Device for Lent {
    fn control(&mut self, setup: [u8; 8], data: &[u8]) -> Result<Vec<u8>, ()> {
        self.disk.control(setup, data)
    }

    fn bulk_out(&mut self, ep: u8, data: &[u8]) -> Result<(), ()> {
        let r = self.disk.bulk_out(ep, data);
        if self.disk.ejected {
            self.give_back();
        }
        r
    }

    fn bulk_in(&mut self, ep: u8, len: usize) -> Option<Result<Vec<u8>, ()>> {
        self.disk.bulk_in(ep, len)
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        self.give_back();
    }
}

impl Shared {
    /// Stop whatever is running (Apple's firmware parks itself); for an app that is closing.
    pub fn stop_running(&self) {
        stop_session(self);
    }

    pub fn game_count(&self) -> usize {
        self.games.read().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_ranges() {
        assert_eq!(byte_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(byte_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(byte_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(byte_range("bytes=-30", 100), Some((70, 99)));
        assert_eq!(byte_range("bytes=-300", 100), Some((0, 99)));
        assert_eq!(byte_range("bytes=100-", 100), None);
        assert_eq!(byte_range("bytes=5-2", 100), None);
        assert_eq!(byte_range("items=0-1", 100), None);
    }

    #[test]
    fn names_and_escapes() {
        assert_eq!(safe_name("../../etc/Spore.ipg"), "Spore.ipg");
        assert_eq!(safe_name("C:\\x\\Tetris [66666].zip"), "Tetris [66666].zip");
        assert_eq!(percent_decode("Spore%20Origins.ipg"), "Spore Origins.ipg");
        assert_eq!(percent_decode("a%2"), "a%2");
    }
}
