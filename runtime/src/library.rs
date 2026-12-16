//! Finding games: bundle folders (a `Manifest.plist` beside `Executables/`) and `.ipg`
//! packages, in the player's folders and up to two levels below them.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use fliwheel_core::sys::eapp::{bundle_platform_executable, executable_unlocked};
use serde::Serialize;

use crate::{db, ipg};

#[derive(Debug, Clone, Serialize)]
pub struct Game {
    pub id: String,
    pub title: String,
    #[serde(skip)]
    pub dir: PathBuf,
    /// Models with a build in the bundle: 1 = 5G, 2 = nano.
    pub platforms: Vec<u32>,
    /// Models whose build is encrypted and has no key in the key file yet.
    pub locked: Vec<u32>,
    /// The folder or package it was found in, for display.
    pub source: String,
}

pub(crate) fn manifest_string(path: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let marker = format!("<key>{key}</key>");
    let value = text.split_once(&marker)?.1;
    let start = value.find("<string>")? + "<string>".len();
    let end = value[start..].find("</string>")? + start;
    Some(
        value[start..end]
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'"),
    )
}

fn is_id(s: &str) -> bool {
    s.len() == 5 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// `Title [ID]` folder names, plain `ID` folders (an iPod's `Games_RO`), else the
/// database entry with the manifest's name.
fn identify(dir: &Path, fallback_name: &str) -> (String, String) {
    let manifest_name = manifest_string(&dir.join("Manifest.plist"), "Name");
    let (folder_title, folder_id) = match (fallback_name.rfind('['), fallback_name.rfind(']')) {
        (Some(a), Some(b)) if b > a => {
            (Some(fallback_name[..a].trim().to_string()), Some(fallback_name[a + 1..b].to_uppercase()))
        }
        _ if is_id(fallback_name) => (None, Some(fallback_name.to_uppercase())),
        _ => (None, None),
    };
    let id = folder_id
        .or_else(|| manifest_name.as_deref().and_then(db::id_for_title))
        .or_else(|| folder_title.as_deref().and_then(db::id_for_title))
        .unwrap_or_else(|| fallback_name.to_string());
    let title = db::get(&id)
        .map(|e| e.title.clone())
        .or(manifest_name)
        .or(folder_title)
        .unwrap_or_else(|| fallback_name.to_string());
    (id, title)
}

fn add_bundle(dir: &Path, name: &str, source: &Path, out: &mut Vec<Game>, seen: &mut HashSet<String>) {
    let (id, title) = identify(dir, name);
    let mut platforms = Vec::new();
    let mut locked = Vec::new();
    for p in [1u32, 2] {
        if let Some(exe) = bundle_platform_executable(dir, p) {
            platforms.push(p);
            if !executable_unlocked(&exe) {
                locked.push(p);
            }
        }
    }
    if platforms.is_empty() {
        // A bundle with no platform table: the runner takes its first executable.
        platforms.push(1);
    }
    let game = Game { id, title, dir: dir.to_path_buf(), platforms, locked, source: source.display().to_string() };
    if !seen.insert(game.id.clone()) {
        // Found before: this copy only replaces one that plays on fewer models, such as the
        // encrypted original of a game the iPod has decrypted.
        if let Some(had) = out.iter_mut().find(|g| g.id == game.id) {
            let plays = |g: &Game| g.platforms.len() - g.locked.len();
            if plays(&game) > plays(had) {
                *had = game;
            }
        }
        return;
    }
    out.push(game);
}

fn scan_dir(dir: &Path, source: &Path, depth: u32, out: &mut Vec<Game>, seen: &mut HashSet<String>) {
    let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if dir.join("Manifest.plist").is_file() {
        add_bundle(dir, &name, source, out, seen);
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let fname = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if fname.starts_with('.') || fname.contains(" copy") {
            continue;
        }
        if path.is_dir() {
            if depth > 0 {
                scan_dir(&path, source, depth - 1, out, seen);
            }
        } else if ipg::is_ipg(&path) {
            match ipg::unpack(&path) {
                Ok(bundle) => {
                    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    add_bundle(&bundle, &stem, &path, out, seen);
                }
                Err(e) => warn!("{}: {}", path.display(), e),
            }
        }
    }
}

/// Every game in `folders`, sorted by title; a title found twice is listed once.
pub fn scan(folders: &[PathBuf]) -> Vec<Game> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for folder in folders {
        scan_dir(folder, folder, 2, &mut out, &mut seen);
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

/// Folders that commonly hold games on this machine and exist.
pub fn suggested_folders() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    if let Some(h) = home {
        for rel in [
            "Music/iTunes/iTunes Media/iPod Games",
            "Music/iTunes/iPod Games",
            "Music/Music/Media/iPod Games",
            "Desktop/iPod Games Decrypted",
            "Desktop/iPod Games",
            "Documents/iPod Games",
            "Games_RO",
        ] {
            // Join part by part so the path uses this system's separator throughout.
            let p = rel.split('/').fold(h.clone(), |acc, part| acc.join(part));
            if p.is_dir() {
                v.push(p);
            }
        }
    }
    v
}

/// Folders that commonly hold the player's songs on this machine and exist.
pub fn suggested_music_folders() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "android")]
    {
        // Shared storage's Music folder, on the device and on each SD card.
        let mut roots = vec![PathBuf::from("/storage/emulated/0")];
        if let Ok(volumes) = std::fs::read_dir("/storage") {
            for vol in volumes.flatten() {
                let name = vol.file_name().to_string_lossy().to_string();
                if name != "emulated" && name != "self" {
                    roots.push(vol.path());
                }
            }
        }
        for r in roots {
            let p = r.join("Music");
            if p.is_dir() {
                v.push(p);
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
        if let Some(h) = home {
            for rel in ["Music/iTunes/iTunes Media/Music", "Music/Music/Media.localized/Music", "Music/Music/Media/Music", "Music"] {
                let p = rel.split('/').fold(h.clone(), |acc, part| acc.join(part));
                if p.is_dir() {
                    v.push(p);
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_give_ids_and_titles() {
        let tmp = std::env::temp_dir().join(format!("fliwheel-lib-{}", std::process::id()));
        let a = tmp.join("Spore Origins [15010]");
        let b = tmp.join("nested").join("66666");
        for d in [&a, &b] {
            fs::create_dir_all(d.join("Executables")).unwrap();
            fs::write(d.join("Manifest.plist"), "<plist><key>Name</key><string>X &amp; Y</string></plist>").unwrap();
        }
        let games = scan(&[tmp.clone()]);
        let ids: Vec<_> = games.iter().map(|g| g.id.as_str()).collect();
        assert!(ids.contains(&"15010") && ids.contains(&"66666"), "{ids:?}");
        assert_eq!(games.iter().find(|g| g.id == "15010").unwrap().title, "Spore Origins");
        let _ = fs::remove_dir_all(tmp);
    }

    /// The encrypted original first and the copy the iPod decrypted after it: the copy is the
    /// one listed, whichever folder is scanned first.
    #[test]
    fn a_decrypted_copy_replaces_the_encrypted_original() {
        let tmp = std::env::temp_dir().join(format!("fliwheel-lib-dup-{}", std::process::id()));
        let manifest = "<plist><key>Platforms</key><array><dict><key>PlatformID</key><integer>1</integer>\
            <key>ExecutablePath</key><string>Executables/g.bin</string></dict></array></plist>";
        let (locked, open) = (tmp.join("a").join("12100"), tmp.join("b").join("12100"));
        for (d, exe) in [(&locked, &b"\x8f\x13encrypted"[..]), (&open, &b"eapp\x00\x10\x00\x10"[..])] {
            fs::create_dir_all(d.join("Executables")).unwrap();
            fs::write(d.join("Manifest.plist"), manifest).unwrap();
            fs::write(d.join("Executables").join("g.bin"), exe).unwrap();
        }
        for order in [[tmp.join("a"), tmp.join("b")], [tmp.join("b"), tmp.join("a")]] {
            let games = scan(&order);
            assert_eq!(games.len(), 1);
            assert_eq!((games[0].dir.as_path(), games[0].locked.as_slice()), (open.as_path(), &[][..]));
        }
        let _ = fs::remove_dir_all(tmp);
    }
}
