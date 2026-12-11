//! `.ipg` support: an iTunes game package is a zip laid out exactly like a
//! `Games_RO/<id>` bundle (Executables/, Manifest.plist, art, audio). Unpack it
//! once into a cache directory and run that as the bundle. Protected
//! executables stay encrypted on disk; the core decrypts them in memory with
//! the user's own keys.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn is_ipg(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .map(|e| e.eq_ignore_ascii_case("ipg"))
            .unwrap_or(false)
}

fn cache_root() -> PathBuf {
    if let Some(dir) = std::env::var_os("FLIWHEEL_CACHE_DIR") {
        return PathBuf::from(dir).join("ipg");
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("fliwheel")
        .join("ipg")
}

fn slug(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "game".into())
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' })
        .collect()
}

/// Unpack `ipg` (reusing an earlier unpack of the same file) and return the bundle directory.
pub fn unpack(ipg: &Path) -> io::Result<PathBuf> {
    let meta = fs::metadata(ipg)?;
    let stamp = format!(
        "{} {}",
        meta.len(),
        meta.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    let dir = cache_root().join(slug(ipg));
    let marker = dir.join(".fliwheel-ipg");
    if fs::read_to_string(&marker).ok().as_deref() == Some(stamp.as_str()) {
        return Ok(dir);
    }
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    let mut zip = zip::ZipArchive::new(fs::File::open(ipg)?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        // Never write outside the bundle directory.
        let Some(rel) = entry.enclosed_name() else { continue };
        if rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with("__MACOSX")) {
            continue;
        }
        let out = dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        io::copy(&mut entry, &mut fs::File::create(&out)?)?;
    }
    fs::write(&marker, stamp)?;
    Ok(dir)
}

/// The display name stored in the package's Manifest.plist, if present.
pub fn title(ipg: &Path) -> Option<String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(ipg).ok()?).ok()?;
    let mut text = String::new();
    io::Read::read_to_string(&mut zip.by_name("Manifest.plist").ok()?, &mut text).ok()?;
    let key = text.find("<key>Name</key>")?;
    let rest = &text[key..];
    let start = rest.find("<string>")? + 8;
    let end = rest[start..].find("</string>")?;
    Some(rest[start..start + end].to_string())
}
