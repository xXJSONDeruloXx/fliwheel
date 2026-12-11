//! fliwheel-web: play the library from a phone on the local network.
//!
//! The PC runs the games; a browser gets an iPod-shaped page with the
//! screen, a click wheel and the game's audio. HTTP serves the page, the
//! game list, artwork and audio files; a WebSocket on the next port carries
//! compressed frames one way and button, wheel and touch input the other.

#[macro_use]
extern crate log;

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use flate2::write::ZlibEncoder;
use flate2::Compression;
use fliwheel_core::gui::{ButtonCallback, ScrollCallback, TakeControls};
use fliwheel_core::sys::eapp::{
    bundle_has_platform, Eapp, EappKey, AUDIO_EVENT_MUSIC, AUDIO_EVENT_MUSIC_PAUSE, AUDIO_EVENT_MUSIC_STOP,
    AUDIO_EVENT_PRELOAD, AUDIO_EVENT_VOICE, AUDIO_EVENT_VOICE_STOP,
};
use serde_json::{json, Value};
use structopt::StructOpt;

const PAGE: &str = include_str!("../../web/index.html");

#[derive(StructOpt, Debug)]
#[structopt(name = "fliwheel-web", about = "Serve the game library to phones on the local network.")]
struct Args {
    /// Folder holding the game bundles (one folder per game).
    #[structopt(long, parse(from_os_str))]
    library: PathBuf,
    /// HTTP port; the WebSocket uses the next one.
    #[structopt(long, default_value = "8080")]
    port: u16,
}

#[derive(Clone)]
struct Game {
    id: String,
    title: String,
    dir: PathBuf,
    platforms: Vec<u32>,
}

/// The running game's input side.
struct Session {
    id: String,
    platform: u32,
    title: String,
    stop: Arc<AtomicBool>,
    keys: HashMap<EappKey, ButtonCallback>,
    wheel: Option<ScrollCallback>,
    touch: Option<TcpStream>,
}

struct Shared {
    games: Vec<Game>,
    session: Mutex<Option<Session>>,
    /// Latest frame: sequence number and zlib-compressed RGB565.
    frame: Mutex<(u64, Arc<Vec<u8>>)>,
    /// Audio messages for the page, numbered so each client sends each once.
    events: Mutex<(u64, VecDeque<(u64, String)>)>,
    /// Audio files the page may fetch, by token.
    audio: Mutex<HashMap<String, PathBuf>>,
}

fn scan_library(root: &Path) -> Vec<Game> {
    let mut games = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else { return games };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.join("Manifest.plist").is_file() {
            continue;
        }
        let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (title, id) = match (name.rfind('['), name.rfind(']')) {
            (Some(a), Some(b)) if b > a => (name[..a].trim().to_string(), name[a + 1..b].to_uppercase()),
            _ => (name.clone(), name.clone()),
        };
        // A folder that is a copy of another ("... copy 2") adds nothing.
        if games.iter().any(|g: &Game| g.id == id) {
            continue;
        }
        let mut platforms: Vec<u32> = [1u32, 2].iter().copied().filter(|p| bundle_has_platform(&dir, *p)).collect();
        if platforms.is_empty() {
            platforms.push(1);
        }
        games.push(Game { id, title, dir, platforms });
    }
    games.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    games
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
    if let Some(s) = shared.session.lock().unwrap().take() {
        s.stop.store(true, Ordering::SeqCst);
        info!("stopped {}", s.title);
    }
    push_event(shared, json!({"a": "stop"}));
}

fn start_session(shared: &Arc<Shared>, id: &str, platform: u32) -> Result<String, String> {
    let game = shared
        .games
        .iter()
        .find(|g| g.id == id)
        .cloned()
        .ok_or_else(|| format!("no game {}", id))?;
    let platform = if game.platforms.contains(&platform) { platform } else { game.platforms[0] };
    stop_session(shared);

    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let dir = game.dir.clone();
    let stop_game = stop.clone();
    thread::spawn(move || {
        // The platform is read from the environment when the bundle is
        // opened, and each thread keeps its own cached copy.
        std::env::set_var("FLIWHEEL_PLATFORM", platform.to_string());
        let mut system = match Eapp::from_bundle_dir(&dir) {
            Ok(s) => s,
            Err(e) => {
                let _ = tx.send(Err(format!("{:?}", e)));
                return;
            }
        };
        let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(0);
        let control = format!("127.0.0.1:{}", port);
        let control_ok = system.enable_control(&control, false).is_ok();
        system.set_frame_rate(Some(30.0));
        let title = system.title().to_string();
        let render = system.render_callback();
        let audio = system.audio_event_queue();
        let controls = system.take_controls();
        let _ = tx.send(Ok((title, render, audio, controls, control_ok.then_some(control))));
        while !stop_game.load(Ordering::SeqCst) {
            let t = Instant::now();
            if let Err(e) = system.run_cycles(100_000) {
                error!("game stopped: {:?}", e);
                break;
            }
            // A halted game returns at once; don't spin.
            if t.elapsed() < Duration::from_micros(200) {
                thread::sleep(Duration::from_millis(5));
            }
        }
    });

    let (title, mut render, audio_queue, controls, control) =
        rx.recv_timeout(Duration::from_secs(30)).map_err(|_| "the game did not start".to_string())??;
    let title = if title.is_empty() { game.title.clone() } else { title };

    // Absolute finger positions on the wheel go through the control channel.
    let touch = control.and_then(|addr| {
        for _ in 0..20 {
            if let Ok(s) = TcpStream::connect(&addr) {
                let _ = s.set_nodelay(true);
                if let Ok(r) = s.try_clone() {
                    thread::spawn(move || {
                        let mut lines = BufReader::new(r);
                        let mut line = String::new();
                        while lines.read_line(&mut line).map(|n| n > 0).unwrap_or(false) {
                            line.clear();
                        }
                    });
                }
                return Some(s);
            }
            thread::sleep(Duration::from_millis(50));
        }
        None
    });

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
        if let Some(c) = s.touch.as_mut() {
            let _ = writeln!(c, "touch {} 3", t.min(255));
        }
    }
}

fn serve_ws(shared: Arc<Shared>, port: u16) {
    let listener = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(l) => l,
        Err(e) => {
            error!("websocket port {}: {}", port, e);
            return;
        }
    };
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
                match ws.read() {
                    Ok(tungstenite::Message::Text(t)) => handle_input(&shared, &t),
                    Ok(tungstenite::Message::Close(_)) => break,
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(e))
                        if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(_) => break,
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

fn json_reply(req: tiny_http::Request, status: u16, v: Value) {
    respond(req, status, "application/json", v.to_string().into_bytes());
}

fn serve_http(shared: Arc<Shared>, port: u16) {
    let server = tiny_http::Server::http(("0.0.0.0", port)).expect("http port");
    for mut req in server.incoming_requests() {
        let url = req.url().to_string();
        let path = url.split('?').next().unwrap_or("").to_string();
        match (req.method(), path.as_str()) {
            (tiny_http::Method::Get, "/") => {
                // The page beside the sources wins, so edits show on reload.
                let live = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/web/index.html")).ok();
                respond(req, 200, "text/html; charset=utf-8", live.unwrap_or_else(|| PAGE.as_bytes().to_vec()))
            }
            (tiny_http::Method::Get, "/api/games") => {
                let list: Vec<Value> = shared
                    .games
                    .iter()
                    .map(|g| json!({"id": g.id, "title": g.title, "p": g.platforms}))
                    .collect();
                json_reply(req, 200, json!({"games": list, "ws": port + 1}));
            }
            (tiny_http::Method::Get, "/api/state") => {
                let s = shared.session.lock().unwrap();
                let v = s.as_ref().map(|s| json!({"id": s.id, "p": s.platform, "title": s.title}));
                json_reply(req, 200, json!({"session": v}));
            }
            (tiny_http::Method::Post, "/api/start") => {
                let mut body = String::new();
                let _ = req.as_reader().read_to_string(&mut body);
                let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let p = v.get("p").and_then(|x| x.as_u64()).unwrap_or(1) as u32;
                match start_session(&shared, &id, p) {
                    Ok(title) => json_reply(req, 200, json!({"ok": true, "title": title})),
                    Err(e) => json_reply(req, 500, json!({"ok": false, "error": e})),
                }
            }
            (tiny_http::Method::Post, "/api/stop") => {
                stop_session(&shared);
                json_reply(req, 200, json!({"ok": true}));
            }
            (tiny_http::Method::Get, p) if p.starts_with("/art/") => {
                let id = &p[5..];
                match shared.games.iter().find(|g| g.id == id).and_then(|g| std::fs::read(g.dir.join("iTunesArtwork")).ok()) {
                    Some(bytes) => respond(req, 200, "image/jpeg", bytes),
                    None => respond(req, 404, "text/plain", b"no art".to_vec()),
                }
            }
            (tiny_http::Method::Get, p) if p.starts_with("/audio/") => {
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
                        respond(req, 200, ctype, bytes)
                    }
                    None => respond(req, 404, "text/plain", b"no audio".to_vec()),
                }
            }
            _ => respond(req, 404, "text/plain", b"not found".to_vec()),
        }
    }
}

/// The address other devices on the network reach this PC at. Connecting a
/// UDP socket only picks the outgoing interface; nothing is sent.
fn lan_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.0.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

fn main() {
    pretty_env_logger::formatted_builder()
        .filter(None, log::LevelFilter::Error)
        .filter(Some("fliwheel_web"), log::LevelFilter::Info)
        .filter(Some("EAPP"), log::LevelFilter::Error)
        .filter(Some("EAPP_IMPORT"), log::LevelFilter::Error)
        .filter(Some("EAPP_GL"), log::LevelFilter::Error)
        .filter(Some("armv4t_emu"), log::LevelFilter::Error)
        .parse_filters(&std::env::var("RUST_LOG").unwrap_or_default())
        .init();
    let args = Args::from_args();
    let games = scan_library(&args.library);
    if games.is_empty() {
        eprintln!("no game bundles found in {}", args.library.display());
        std::process::exit(1);
    }
    let shared = Arc::new(Shared {
        games,
        session: Mutex::new(None),
        frame: Mutex::new((0, Arc::new(Vec::new()))),
        events: Mutex::new((0, VecDeque::new())),
        audio: Mutex::new(HashMap::new()),
    });
    let ws_shared = shared.clone();
    let ws_port = args.port + 1;
    thread::spawn(move || serve_ws(ws_shared, ws_port));
    let ip = lan_ip().unwrap_or_else(|| "this-pc".to_string());
    println!("fliwheel-web: {} games", shared.games.len());
    println!("open http://{}:{}/ on your phone (same Wi-Fi)", ip, args.port);
    serve_http(shared, args.port);
}
