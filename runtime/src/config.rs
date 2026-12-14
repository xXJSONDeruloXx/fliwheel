//! The player's settings: `settings.json` in the data folder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct GameSettings {
    /// 1 = 5G, 2 = nano.
    pub model: Option<u32>,
    /// "press" or "touch".
    pub wheel: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Folders scanned for game bundles and `.ipg` packages.
    pub folders: Vec<String>,
    /// Folders of songs for games that play the iPod's music (musika, iQuiz).
    pub music_folders: Vec<String>,
    pub setup_done: bool,
    /// Also serve the page to phones on the local network (applies at the next start).
    pub lan: bool,
    /// "white", "black" or "screen".
    pub housing: String,
    /// Dual-screen handhelds: "auto" puts the wheel on the second screen, "off" keeps
    /// everything on one.
    pub dual: String,
    /// A tick under the finger as the wheel turns, and a tap on each button press.
    pub haptics: bool,
    /// The Menu, Wheel-mode and Housing buttons on the device body.
    pub show_buttons: bool,
    /// The game's frame rate in a corner of the screen.
    pub show_fps: bool,
    /// Keep the last stretch of play in memory so it can be rewound.
    pub rewind: bool,
    /// Fast-forward speed: a multiple of normal (0 = as fast as the device can).
    pub ff_speed: u32,
    /// The app's interface: "library" (the grid of games) or "ipod" (an iPod's menus,
    /// driven by the click wheel).
    pub ui: String,
    /// The iPod interface's click as the wheel turns.
    pub clicker: bool,
    /// Offer Apple's own iPod firmware (RetailOS on an emulated 5.5G) beside the games.
    pub firmware: bool,
    /// Times each game was started, and when last (Unix seconds), by game id.
    pub plays: HashMap<String, u32>,
    pub last_played: HashMap<String, u64>,
    /// Keyboard bindings: wheel input name -> `KeyboardEvent.key` values.
    pub keys: HashMap<String, Vec<String>>,
    /// Wheel turn per gamepad shoulder press or keyboard turn key.
    pub turn_step: f32,
    pub games: HashMap<String, GameSettings>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            folders: Vec::new(),
            music_folders: Vec::new(),
            setup_done: false,
            lan: false,
            housing: "white".into(),
            dual: "auto".into(),
            haptics: true,
            show_buttons: true,
            show_fps: false,
            rewind: true,
            ff_speed: 4,
            ui: "library".into(),
            clicker: true,
            firmware: true,
            plays: HashMap::new(),
            last_played: HashMap::new(),
            keys: default_keys(),
            turn_step: 2.0,
            games: HashMap::new(),
        }
    }
}

pub fn default_keys() -> HashMap<String, Vec<String>> {
    let k = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    [
        ("action", k(&["Enter", " "])),
        ("menu", k(&["Backspace", "m", "ArrowUp"])),
        ("left", k(&["ArrowLeft"])),
        ("right", k(&["ArrowRight"])),
        ("play", k(&["ArrowDown", "p"])),
        ("turn_back", k(&["q", "["])),
        ("turn_fwd", k(&["e", "]"])),
        ("pause", k(&["Escape"])),
        ("rewind", k(&["r"])),
        ("fast", k(&["f", "Tab"])),
        ("quick_save", k(&["F5"])),
        ("quick_load", k(&["F9"])),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b))
    .collect()
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn load(data_dir: &Path) -> Settings {
    let mut s: Settings = std::fs::read_to_string(path(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    // Actions added since the bindings were saved get their default keys, unless
    // the player already put those keys on something else.
    let taken: std::collections::HashSet<String> = s.keys.values().flatten().cloned().collect();
    for (name, keys) in default_keys() {
        s.keys.entry(name).or_insert_with(|| keys.into_iter().filter(|k| !taken.contains(k)).collect());
    }
    s
}

pub fn save(data_dir: &Path, s: &Settings) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let tmp = data_dir.join("settings.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s)?)?;
    std::fs::rename(tmp, path(data_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_tolerate_missing_fields() {
        let dir = std::env::temp_dir().join(format!("fliwheel-cfg-{}", std::process::id()));
        let mut s = Settings::default();
        s.folders.push("C:/games".into());
        s.games.insert("15010".into(), GameSettings { model: Some(2), wheel: None });
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir), s);
        std::fs::write(path(&dir), r#"{"lan": true}"#).unwrap();
        let partial = load(&dir);
        assert!(partial.lan);
        assert_eq!(partial.housing, "white");
        let _ = std::fs::remove_dir_all(dir);
    }
}
