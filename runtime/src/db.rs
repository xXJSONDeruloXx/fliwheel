//! The game database shipped with fliwheel (`games.toml`), keyed by title id.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Status {
    pub g5: Option<String>,
    pub nano: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Entry {
    pub title: String,
    #[serde(default)]
    pub status: Status,
    /// "press" or "touch".
    pub wheel: Option<String>,
    /// "live": the title needs the live GL renderer.
    pub gl: Option<String>,
    pub note: Option<String>,
}

const GAMES_TOML: &str = include_str!("../games.toml");

pub fn all() -> &'static HashMap<String, Entry> {
    static DB: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    DB.get_or_init(|| toml::from_str(GAMES_TOML).expect("games.toml parses"))
}

pub fn get(id: &str) -> Option<&'static Entry> {
    all().get(&id.to_ascii_uppercase())
}

/// A title id for a game whose folder name does not carry one, found by its name.
pub fn id_for_title(title: &str) -> Option<String> {
    let t = title.trim().to_ascii_lowercase();
    all().iter().find(|(_, e)| e.title.to_ascii_lowercase() == t).map(|(id, _)| id.clone())
}

/// Environment options a title needs, set on the game's thread before it starts.
pub fn env_for(id: &str) -> Vec<(&'static str, &'static str)> {
    match get(id).and_then(|e| e.gl.as_deref()) {
        Some("live") => vec![
            ("FLIWHEEL_EXPERIMENTAL_GL_HLE", "1"),
            ("FLIWHEEL_GL_GATE_B", "1"),
            ("FLIWHEEL_GL_LIVE_CONTINUOUS", "1"),
            ("FLIWHEEL_GL_PRESENT_VFLIP", "1"),
        ],
        _ => Vec::new(),
    }
}

/// Every option `env_for` may set, so a later title starts without them.
pub const ALL_ENV: [&str; 4] = [
    "FLIWHEEL_EXPERIMENTAL_GL_HLE",
    "FLIWHEEL_GL_GATE_B",
    "FLIWHEEL_GL_LIVE_CONTINUOUS",
    "FLIWHEEL_GL_PRESENT_VFLIP",
];

#[cfg(test)]
mod tests {
    #[test]
    fn database_parses_and_has_every_title() {
        let db = super::all();
        assert_eq!(db.len(), 63);
        assert_eq!(super::get("15010").unwrap().title, "Spore Origins");
        assert_eq!(super::get("66666").unwrap().wheel.as_deref(), Some("touch"));
        assert_eq!(super::env_for("AAAAA").len(), 4);
        assert!(super::env_for("15010").is_empty());
        assert_eq!(super::id_for_title("spore origins").as_deref(), Some("15010"));
    }
}
