//! The fliwheel app: the runtime's server in this process, its library page in a native
//! window (desktop) or the whole screen (Android, iOS).

use std::path::PathBuf;
use std::sync::Arc;

use fliwheel_runtime::server::{self, FolderPicker, Options, Running};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Settings, keys, imported games and caches.
fn data_dir(app: &tauri::App) -> Result<PathBuf, Box<dyn std::error::Error>> {
    #[cfg(mobile)]
    {
        Ok(app.path().app_data_dir()?)
    }
    #[cfg(desktop)]
    {
        // The same folder the command-line tools use (%APPDATA%\fliwheel, ~/.local/share/fliwheel,
        // ~/Library/Application Support/fliwheel), so an existing keys.txt is found.
        Ok(app.path().data_dir()?.join("fliwheel"))
    }
}

/// Folders scanned besides the player's own.
fn extra_folders(app: &tauri::App) -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "android")]
    {
        // The app's folder in shared storage, and on each SD card: games copied there over
        // USB appear in the library without any permission prompt.
        let rel = format!("Android/data/{}/files/games", app.config().identifier);
        let internal = PathBuf::from("/storage/emulated/0").join(&rel);
        if std::fs::create_dir_all(&internal).is_ok() {
            v.push(internal);
        }
        if let Ok(volumes) = std::fs::read_dir("/storage") {
            for vol in volumes.flatten() {
                let name = vol.file_name().to_string_lossy().to_string();
                if name == "emulated" || name == "self" {
                    continue;
                }
                let dir = vol.path().join(&rel);
                if dir.is_dir() || std::fs::create_dir_all(&dir).is_ok() {
                    v.push(dir);
                }
            }
        }
    }
    #[cfg(target_os = "ios")]
    {
        // The app's Games folder, which the Files app shows under On My iPhone → fliwheel.
        if let Some(dir) = documents(app, "Games") {
            v.push(dir);
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = app;
    v
}

/// Music folders scanned besides those chosen in Settings: on Android the app's own folder
/// in shared storage, where songs copied over USB need no permission; on iOS the app's Music
/// folder in the Files app.
fn extra_music_folders(app: &tauri::App) -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "android")]
    {
        let dir = PathBuf::from("/storage/emulated/0")
            .join(format!("Android/data/{}/files/music", app.config().identifier));
        if std::fs::create_dir_all(&dir).is_ok() {
            v.push(dir);
        }
    }
    #[cfg(target_os = "ios")]
    {
        if let Some(dir) = documents(app, "Music") {
            v.push(dir);
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = app;
    v
}

/// A folder in the app's Documents, made if missing: Info.ios.plist shares Documents with the
/// Files app, so the player copies games and songs there.
#[cfg(target_os = "ios")]
fn documents(app: &tauri::App, name: &str) -> Option<PathBuf> {
    let dir = app.path().document_dir().ok()?.join(name);
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(desktop)]
fn folder_picker(app: &tauri::App) -> Option<FolderPicker> {
    use tauri_plugin_dialog::DialogExt;
    let handle = app.handle().clone();
    Some(Arc::new(move || {
        handle.dialog().file().set_title("Choose a folder").blocking_pick_folder().and_then(|p| p.into_path().ok())
    }))
}

#[cfg(mobile)]
fn folder_picker(_app: &tauri::App) -> Option<FolderPicker> {
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "android")]
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("fliwheel"));
    // iOS keeps no app's stderr: log to the system log (Console, `log stream`). FLIWHEEL_DEBUG
    // adds each request the server answers.
    #[cfg(target_os = "ios")]
    let _ = oslog::OsLogger::new("io.github.fliwheel")
        .level_filter(if std::env::var_os("FLIWHEEL_DEBUG").is_some() { log::LevelFilter::Debug } else { log::LevelFilter::Info })
        .init();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("fliwheel_runtime=info")).try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = data_dir(app)?;
            let lan = fliwheel_runtime::config::load(&data_dir).lan;
            let running: Running = server::start(Options {
                data_dir,
                bind: if lan { "0.0.0.0" } else { "127.0.0.1" }.into(),
                http_port: if lan { 8080 } else { 0 },
                extra_folders: extra_folders(app),
                extra_music_folders: extra_music_folders(app),
                app: true,
                pick_folder: folder_picker(app),
            })?;
            let url = format!("http://127.0.0.1:{}/", running.http_port);
            log::info!("library at {}", url);
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?));
            #[cfg(desktop)]
            let builder = builder.title("fliwheel").inner_size(1120.0, 780.0).min_inner_size(420.0, 520.0);
            // Games start their music without a click of their own.
            #[cfg(windows)]
            let builder = builder.additional_browser_args("--autoplay-policy=no-user-gesture-required");
            builder.build()?;
            app.manage(running);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building fliwheel")
        .run(|app, event| {
            // Closing the app parks the iPod firmware if it is running, like quitting to the menu.
            if let tauri::RunEvent::Exit = event {
                if let Some(running) = app.try_state::<Running>() {
                    running.shared.stop_running();
                }
            }
        });
}
