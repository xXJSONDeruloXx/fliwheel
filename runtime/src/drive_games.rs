//! The player's library on a firmware drive. RetailOS lists the games in `iPod_Control/games_RO`
//! when it boots, so a game reaches its Games menu by being copied there first.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use fliwheel_core::sys::eapp::{bundle_platform_executable, plaintext_executable};
use ipod_machine::fat::Fat32;

use crate::library::{manifest_string, Game};

const GAMES_DIR: &str = "iPod_Control/games_RO";
/// Kept free for what RetailOS writes: the games' saves, its databases, the player's music.
const RESERVE_BYTES: u64 = 64 << 20;

/// Copy every game in `games` with a playable build for `platform` (1 = 5G, 2 = nano) that the
/// drive does not hold yet, and return the titles added. `block` is the size of the blocks the
/// drive's partition table counts in.
///
/// Executables go in decrypted: the firmware runs a title through FairPlay, and a plaintext one
/// is let through (`Machine::plain_eapp`, `n3g::Machine::plain_eapp`) where an encrypted one
/// would need the key of the iPod it was bought for. Nothing on the drive is replaced or
/// removed, so a game the player's saves are in stays as it is.
///
/// A machine that parked before a game was added remembers the old list (and the old volume),
/// so the caller must boot afresh when this adds anything.
pub fn install(drive: &Path, block: u64, platform: u32, games: &[Game]) -> Result<Vec<String>, String> {
    let wanted: Vec<&Game> =
        games.iter().filter(|g| g.platforms.contains(&platform) && !g.locked.contains(&platform)).collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut vol = Fat32::open_blocks(drive, block)?;
    vol.fill_from_top();
    let dir = vol.mkdir_p(GAMES_DIR)?;
    let cluster = vol.cluster_size();
    let mut free = vol.free_clusters()?;
    let mut added = Vec::new();
    for g in wanted {
        let name = manifest_string(&g.dir.join("Manifest.plist"), "GUID").unwrap_or_else(|| g.id.clone());
        if name.is_empty() || name.contains(['/', '\\']) || vol.exists(dir, &name)? {
            continue;
        }
        // Read (and decrypt) the whole bundle before writing any of it, so a bundle that cannot
        // be read leaves nothing half-copied behind for the next start to take as installed.
        let files = match bundle_files(&g.dir) {
            Ok(f) => f,
            Err(e) => {
                warn!("{}: not copied to the drive: {e}", g.title);
                continue;
            }
        };
        // Each file in whole clusters, a cluster for each directory (a long listing can take
        // more), and the rest of the volume left for the player's music and saves.
        let dirs =
            files.iter().filter_map(|(rel, _)| rel.rsplit_once('/')).map(|(d, _)| d).collect::<HashSet<_>>().len()
                as u64;
        let need: u64 = files.iter().map(|(_, b)| (b.len() as u64).div_ceil(cluster).max(1)).sum::<u64>() + dirs + 8;
        if need + RESERVE_BYTES / cluster > free {
            warn!("{}: not copied to the drive: {} MB free", g.title, free * cluster >> 20);
            continue;
        }
        free -= need;
        let top = vol.mkdir(dir, &name)?;
        for (rel, bytes) in &files {
            let mut at = top;
            let parts: Vec<&str> = rel.split('/').collect();
            for d in &parts[..parts.len() - 1] {
                at = vol.mkdir(at, d)?;
            }
            vol.write_file(at, parts[parts.len() - 1], bytes)?;
        }
        info!("{}: copied {} files to the drive as {GAMES_DIR}/{name}", g.title, files.len());
        added.push(g.title.clone());
    }
    vol.flush()?;
    Ok(added)
}

/// Every file of a bundle as `(path relative to it, bytes)`, executables in plaintext. Hidden
/// entries (`.fliwheel-saves`, `.DS_Store`, `._` resource forks) are the host's, not the game's.
fn bundle_files(bundle: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut plain: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for p in [1u32, 2] {
        if let Some(exe) = bundle_platform_executable(bundle, p) {
            if let Ok(b) = plaintext_executable(&exe) {
                plain.push((exe, b));
            }
        }
    }
    let mut out = Vec::new();
    let mut queue = vec![(bundle.to_path_buf(), String::new())];
    while let Some((from, rel)) = queue.pop() {
        let mut items: Vec<_> =
            fs::read_dir(&from).map_err(|e| format!("{}: {e}", from.display()))?.flatten().collect();
        items.sort_by_key(|e| e.file_name());
        for item in items {
            let name = item.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let path = item.path();
            let sub = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if path.is_dir() {
                queue.push((path, sub));
            } else {
                let bytes = match plain.iter().find(|(p, _)| *p == path) {
                    Some((_, b)) => b.clone(),
                    None => fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
                };
                out.push((sub, bytes));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_goes_onto_the_drive_once_without_host_files() {
        let tmp = std::env::temp_dir().join(format!("fliwheel-drive-games-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let bundle = tmp.join("Test Game [ABCDE]");
        fs::create_dir_all(bundle.join("Executables")).unwrap();
        fs::create_dir_all(bundle.join(".fliwheel-saves")).unwrap();
        fs::write(
            bundle.join("Manifest.plist"),
            "<plist><dict><key>GUID</key><string>ABCDE</string><key>Platforms</key><array><dict>\
             <key>ExecutablePath</key><string>Executables/g.bin</string>\
             <key>PlatformID</key><integer>2</integer></dict></array></dict></plist>",
        )
        .unwrap();
        let exe = [b"eapp".as_slice(), &[7u8; 5000]].concat();
        fs::write(bundle.join("Executables/g.bin"), &exe).unwrap();
        fs::write(bundle.join("art.pix"), [1u8; 9000]).unwrap();
        fs::write(bundle.join(".fliwheel-saves/state"), b"host only").unwrap();
        let game = Game {
            id: "ABCDE".into(),
            title: "Test Game".into(),
            dir: bundle.clone(),
            platforms: vec![2],
            locked: vec![],
            source: String::new(),
        };

        let disk = tmp.join("disk.img");
        n3g::mkdisk::build(&disk, &[0u8; 8192], 80, 1).unwrap();
        let block = n3g::mkdisk::BLOCK as u64;
        assert_eq!(install(&disk, block, 2, std::slice::from_ref(&game)).unwrap(), vec!["Test Game"]);
        // A game the drive already holds is left as it is.
        assert!(install(&disk, block, 2, std::slice::from_ref(&game)).unwrap().is_empty());
        // Nor does a model the bundle has no build for get it.
        assert!(install(&disk, block, 1, std::slice::from_ref(&game)).unwrap().is_empty());

        let mut vol = Fat32::open_blocks(&disk, block).unwrap();
        let files: Vec<_> = vol.walk().unwrap().into_iter().filter(|p| !p.is_dir).collect();
        let names: Vec<&str> = files.iter().map(|p| p.path.as_str()).collect();
        let at =
            |name: &str| files.iter().find(|p| p.path.ends_with(name)).unwrap_or_else(|| panic!("{name} in {names:?}"));
        let g = at("games_RO/ABCDE/Executables/g.bin");
        assert_eq!(vol.read_file(g.first, g.size).unwrap(), exe);
        assert_eq!(at("games_RO/ABCDE/art.pix").size, 9000);
        assert!(!names.iter().any(|n| n.contains(".fliwheel-saves")), "{names:?}");
        drop(vol);
        let _ = fs::remove_dir_all(&tmp);
    }
}
