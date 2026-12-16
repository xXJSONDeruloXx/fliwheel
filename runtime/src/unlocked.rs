//! Games a computer synced to the 5.5G, kept for the app to play on their own once RetailOS
//! has decrypted them.
//!
//! A game synced from iOpenPod stays encrypted on the drive, and only the iPod's own FairPlay,
//! running in firmware mode, can decrypt it. The machine hands each executable it decrypts to
//! [`hook`]; this copies the game's bundle off the drive with that executable in place of the
//! encrypted one, so the library lists it as playable with no keys.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ipod_machine::fat::Fat32;
use log::{info, warn};

type Then = Arc<dyn Fn() + Send + Sync>;

static KEEP: Mutex<Option<(PathBuf, Then)>> = Mutex::new(None);

const GAMES_DIR: &str = "/ipod_control/games_ro/";

/// Keep decrypted games in `dir`, and call `then` after each one is added.
pub fn keep_in(dir: PathBuf, then: impl Fn() + Send + Sync + 'static) {
    *KEEP.lock().unwrap() = Some((dir, Arc::new(then)));
}

/// What the machine calls with each title FairPlay decrypts from `drive`, if games are kept.
pub fn hook(drive: &Path) -> Option<Box<dyn FnMut(&[u8], &[u8]) + Send>> {
    let (dir, then) = KEEP.lock().unwrap().clone()?;
    let drive = drive.to_path_buf();
    Some(Box::new(move |head: &[u8], plain: &[u8]| {
        let (drive, dir, then, head, plain) = (drive.clone(), dir.clone(), then.clone(), head.to_vec(), plain.to_vec());
        // Off the machine's thread: a bundle can be tens of megabytes.
        std::thread::spawn(move || match keep(&drive, &dir, &head, &plain) {
            Ok(Some(name)) => {
                info!("firmware: kept {name} decrypted for the library");
                then();
            }
            Ok(None) => {}
            Err(e) => warn!("firmware: could not keep a decrypted game: {e}"),
        });
    }))
}

/// Copy the bundle on `drive` whose executable began `head` and decrypts to `plain` into
/// `dir`, under its folder name there: `Some(name)` when it was added, `None` when it is kept
/// already.
pub fn keep(drive: &Path, dir: &Path, head: &[u8], plain: &[u8]) -> Result<Option<String>, String> {
    let mut fat = Fat32::open_ro(drive)?;
    let files = fat.walk()?;
    let in_bundle = |p: &str| p.to_ascii_lowercase().starts_with(GAMES_DIR);
    let mut exe = None;
    for f in files.iter().filter(|f| !f.is_dir && f.size as usize == plain.len() && in_bundle(&f.path)) {
        let lower = f.path.to_ascii_lowercase();
        if !lower.contains("/executables/") || !lower.ends_with(".bin") {
            continue;
        }
        if fat.read_file(f.first, f.size)?.starts_with(head) {
            exe = Some(f.path.clone());
            break;
        }
    }
    let Some(exe) = exe else { return Err("its executable is not on the drive".into()) };
    // /iPod_Control/Games_RO/<folder>/Executables/<name>.bin
    let parts: Vec<&str> = exe.trim_start_matches('/').split('/').collect();
    let (folder, exe_name) = (parts[2], parts[parts.len() - 1]);
    if folder.is_empty() || folder.starts_with('.') || folder.contains(['\\', ':']) {
        return Err(format!("{folder:?} is not a game folder"));
    }
    let root = format!("/{}/{}/{}/", parts[0], parts[1], folder);
    let dest = dir.join(folder);
    let dest_exe = dest.join("Executables").join(exe_name);
    if std::fs::read(&dest_exe).is_ok_and(|b| b == plain) {
        return Ok(None);
    }
    // A bundle kept for another build already: add this build to it.
    if dest.join("Manifest.plist").is_file() {
        write(&dest_exe, plain)?;
        let _ = std::fs::remove_file(dest_exe.with_file_name(format!("{exe_name}.sinf")));
        return Ok(Some(folder.to_string()));
    }
    // Everything the game reads, staged beside the library so a failed copy leaves no bundle
    // behind; the store's preview video is iTunes', not the game's.
    let staging = dir.join(format!(".{folder}.part"));
    let _ = std::fs::remove_dir_all(&staging);
    for f in files.iter().filter(|f| !f.is_dir && f.path.starts_with(&root)) {
        let rel = &f.path[root.len()..];
        if rel.eq_ignore_ascii_case("PREVIEW.AMC") || rel.split('/').any(|p| p.is_empty() || p == "..") {
            continue;
        }
        if f.path == format!("{exe}.sinf") {
            continue;
        }
        let out = rel.split('/').fold(staging.clone(), |p, part| p.join(part));
        let bytes = if f.path == exe { plain.to_vec() } else { fat.read_file(f.first, f.size)? };
        write(&out, &bytes)?;
    }
    std::fs::rename(&staging, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(Some(folder.to_string()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}
