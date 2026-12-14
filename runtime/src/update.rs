//! Software updates from the project's GitHub releases.
//!
//! The app asks GitHub for the latest release, compares its tag with this build's version and
//! picks the file for this platform. Installing differs by platform: Windows runs the new
//! installer and quits, Android hands the APK to the system's package installer (the page calls
//! the native bridge with the downloaded file), and macOS and Linux, whose installers want an
//! administrator, open the release page.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

const REPO: &str = "xXJSONDeruloXx/fliwheel";
const LATEST: &str = "https://api.github.com/repos/xXJSONDeruloXx/fliwheel/releases/latest";

/// What GitHub says about the latest release, as the page shows it.
pub struct Latest {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// The file for this platform, if the release has one.
    pub asset: Option<(String, String)>,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).user_agent("fliwheel-updater").build()
}

/// The release file this platform installs from.
fn wanted(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if cfg!(target_os = "android") {
        n.ends_with(".apk")
    } else if cfg!(target_os = "ios") {
        n.ends_with(".ipa")
    } else if cfg!(windows) {
        n.ends_with("-setup.exe")
    } else if cfg!(target_os = "macos") {
        n.ends_with(".dmg")
    } else {
        n.ends_with(".appimage")
    }
}

/// This platform's file in a release, as the Release workflow names them.
fn asset_name(version: &str) -> Option<String> {
    if cfg!(target_os = "android") {
        Some(format!("fliwheel-{version}-android-arm64.apk"))
    } else if cfg!(target_os = "ios") {
        Some(format!("fliwheel-{version}-ios.ipa"))
    } else if cfg!(windows) {
        Some(format!("fliwheel_{version}_x64-setup.exe"))
    } else if cfg!(target_os = "macos") {
        Some(format!("fliwheel_{version}_universal.dmg"))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(format!("fliwheel_{version}_amd64.AppImage"))
    } else {
        None
    }
}

/// The latest release, from where github.com's "latest" page redirects: no API call, so no
/// API rate limit (60 an hour per address, easily used up behind a shared one).
fn latest_by_redirect() -> Result<Latest, String> {
    let resp = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .redirects(0)
        .user_agent("fliwheel-updater")
        .build()
        .get(&format!("https://github.com/{REPO}/releases/latest"))
        .call()
        .map_err(|e| format!("could not reach GitHub: {e}"))?;
    let page = resp.header("location").ok_or("GitHub did not name the latest release")?.to_string();
    let tag = page.rsplit_once("/tag/").map(|(_, t)| t).ok_or("GitHub did not name the latest release")?;
    let version = tag.trim_start_matches('v').to_string();
    let asset = asset_name(&version)
        .map(|n| (n.clone(), format!("https://github.com/{REPO}/releases/download/{tag}/{n}")));
    Ok(Latest { version, notes: String::new(), page, asset })
}

/// The latest release with its notes and exact files, from the API.
fn latest_by_api() -> Result<Latest, String> {
    let v: Value = agent()
        .get(LATEST)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("could not reach GitHub: {e}"))?
        .into_json()
        .map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    let tag = v["tag_name"].as_str().ok_or("the latest release has no tag")?;
    let asset = v["assets"].as_array().and_then(|a| {
        a.iter().find_map(|x| {
            let name = x["name"].as_str()?;
            let url = x["browser_download_url"].as_str()?;
            wanted(name).then(|| (name.to_string(), url.to_string()))
        })
    });
    Ok(Latest {
        version: tag.trim_start_matches('v').to_string(),
        notes: v["body"].as_str().unwrap_or("").to_string(),
        page: v["html_url"].as_str().unwrap_or("").to_string(),
        asset,
    })
}

pub fn latest() -> Result<Latest, String> {
    latest_by_redirect().or_else(|e| latest_by_api().map_err(|_| e))
}

/// `a` is a later version than `b` (dotted numbers; anything else compares as 0).
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |s: &str| -> Vec<u64> { s.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect() };
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// The check the page shows: this version, the latest, and whether to offer it.
pub fn check(current: &str) -> Value {
    match latest() {
        Ok(l) => json!({
            "ok": true, "current": current, "latest": l.version,
            "available": newer(&l.version, current), "notes": l.notes, "page": l.page,
            "file": l.asset.as_ref().map(|a| a.0.clone()),
        }),
        Err(e) => json!({"ok": false, "current": current, "error": e}),
    }
}

/// Download this platform's file of the latest release into `dir`.
pub fn download(dir: &Path) -> Result<(PathBuf, Latest), String> {
    let l = latest()?;
    let (name, url) = l.asset.clone().ok_or("the latest release has no file for this platform")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    let resp = agent()
        .get(&url)
        .timeout(Duration::from_secs(600))
        .call()
        .map_err(|e| format!("could not download {name}: {e}"))?;
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp.into_reader(), &mut out).map_err(|e| format!("could not download {name}: {e}"))?;
    drop(out);
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok((path, l))
}

/// Start installing a downloaded file where the program itself can: on Windows run the
/// installer (it replaces this app, so the caller quits); elsewhere open the release page.
/// Returns what the page should say. Android installs through the page's native bridge.
pub fn install(path: &Path, page: &str) -> Result<&'static str, String> {
    if cfg!(target_os = "android") {
        return Ok("android");
    }
    if cfg!(windows) {
        // NSIS's passive mode: a progress window, no questions.
        std::process::Command::new(path).arg("/P").spawn().map_err(|e| format!("could not start the installer: {e}"))?;
        return Ok("installing");
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(page).spawn().map_err(|e| format!("could not open {page}: {e}"))?;
    Ok("opened")
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_compare() {
        assert!(super::newer("1.1.1", "1.1.0"));
        assert!(super::newer("1.10.0", "1.9.9"));
        assert!(!super::newer("1.1.0", "1.1.0"));
        assert!(!super::newer("1.0.9", "1.1.0"));
        assert!(super::newer("2.0", "1.9.9"));
    }
}
