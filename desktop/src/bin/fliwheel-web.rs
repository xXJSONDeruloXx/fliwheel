//! fliwheel-web: play the library from a phone on the local network.
//!
//! The PC runs the games; a browser gets an iPod-shaped page with the screen, a click
//! wheel and the game's audio. The server itself lives in `fliwheel-runtime`, shared with
//! the desktop and Android apps.

use std::path::PathBuf;

use fliwheel_runtime::server::{self, Options};
use structopt::StructOpt;

#[derive(StructOpt, Debug)]
#[structopt(name = "fliwheel-web", about = "Serve the game library to phones on the local network.")]
struct Args {
    /// Folder holding the game bundles (one folder per game).
    #[structopt(long, parse(from_os_str))]
    library: PathBuf,
    /// HTTP port; the WebSocket uses the next one.
    #[structopt(long, default_value = "8080")]
    port: u16,
    /// Settings and keys folder (default: the app's data folder).
    #[structopt(long, parse(from_os_str))]
    data: Option<PathBuf>,
    /// Serve the app's library page at `/` on this machine only (for trying the app UI
    /// in a browser); the phone page stays at `/phone`.
    #[structopt(long)]
    app: bool,
}

fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir)
        .join("fliwheel")
}

fn main() {
    pretty_env_logger::formatted_builder()
        .filter(None, log::LevelFilter::Error)
        .filter(Some("fliwheel_runtime"), log::LevelFilter::Info)
        .parse_filters(&std::env::var("RUST_LOG").unwrap_or_default())
        .init();
    let args = Args::from_args();
    let running = server::start(Options {
        data_dir: args.data.unwrap_or_else(data_dir),
        bind: if args.app { "127.0.0.1" } else { "0.0.0.0" }.into(),
        http_port: args.port,
        extra_folders: vec![args.library.clone()],
        extra_music_folders: Vec::new(),
        app: args.app,
        pick_folder: None,
    })
    .unwrap_or_else(|e| {
        eprintln!("could not start: {}", e);
        std::process::exit(1);
    });
    if running.shared.game_count() == 0 && !args.app {
        eprintln!("no game bundles found in {}", args.library.display());
        std::process::exit(1);
    }
    let ip = server::lan_ip().unwrap_or_else(|| "this-pc".to_string());
    println!("fliwheel-web: {} games", running.shared.game_count());
    println!("open http://{}:{}/ on your phone (same Wi-Fi)", ip, running.http_port);
    loop {
        std::thread::park();
    }
}
