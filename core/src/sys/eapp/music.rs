//! A synthetic iPod music library for the Metadata framework.
//!
//! Games such as musika browse the device's own library and play its songs.
//! fliwheel has no iTunesDB, so the library is built from audio files on the
//! host: `FLIWHEEL_MUSIC_DIR` (one or more folders, separated by `;`), or
//! failing that the title's own bundled `.m4a` files. Tags come from the
//! files' iTunes `ilst` atoms, with the file stem as the fallback title.

use std::convert::TryInto;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub duration_ms: u32,
    pub sample_rate: u32,
}

impl Track {
    /// Length in samples, what `Metadata:149` reports.
    pub fn sample_count(&self) -> u64 {
        self.duration_ms as u64 * self.sample_rate as u64 / 1000
    }
}

#[derive(Debug, Default)]
pub struct MusicLibrary {
    pub tracks: Vec<Track>,
}

const AUDIO_EXTS: &[&str] = &["m4a", "aac", "mp4", "wav"];

impl MusicLibrary {
    /// Load the host folders in `dirs`, or `bundle` when none hold music.
    pub fn load(dirs: &[PathBuf], bundle: &Path) -> MusicLibrary {
        let mut files = Vec::new();
        for d in dirs {
            collect(d, &mut files, 0);
        }
        if files.is_empty() {
            collect(bundle, &mut files, 1);
        }
        files.sort();
        let mut tracks: Vec<Track> = files.into_iter().map(|p| Track::read(&p)).collect();
        // FLIWHEEL_MUSIC_FORCE_MS=<ms> reports every track as that long, so a game that runs a
        // song to its end (musika) can be taken to its results screen in a short run.
        if let Some(ms) = std::env::var("FLIWHEEL_MUSIC_FORCE_MS").ok().and_then(|v| v.parse::<u32>().ok()) {
            for t in &mut tracks {
                t.duration_ms = ms;
            }
        }
        MusicLibrary { tracks }
    }

    /// The distinct non-empty values of one field, sorted.
    pub fn distinct(&self, field: fn(&Track) -> &str) -> Vec<String> {
        let mut v: Vec<String> =
            self.tracks.iter().map(|t| field(t).to_string()).filter(|s| !s.is_empty()).collect();
        v.sort_by_key(|s| s.to_lowercase());
        v.dedup();
        v
    }
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>, max_depth: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if max_depth > 0 {
                collect(&p, out, max_depth - 1);
            }
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| AUDIO_EXTS.contains(&x.to_ascii_lowercase().as_str()))
        {
            out.push(p);
        }
    }
}

impl Track {
    fn read(path: &Path) -> Track {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Track").to_string();
        let mut t = Track {
            path: path.to_path_buf(),
            title: stem,
            artist: String::new(),
            album: String::new(),
            genre: String::new(),
            duration_ms: 180_000,
            sample_rate: 44_100,
        };
        if let Ok(data) = fs::read(path) {
            parse_mp4(&data, &mut t);
        }
        if t.artist.is_empty() {
            t.artist = "Unknown Artist".into();
        }
        if t.album.is_empty() {
            t.album = "Unknown Album".into();
        }
        t
    }
}

fn atoms(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut p = 0usize;
    std::iter::from_fn(move || {
        if p + 8 > b.len() {
            return None;
        }
        let len = u32::from_be_bytes(b[p..p + 4].try_into().unwrap()) as usize;
        if len < 8 || p + len > b.len() {
            return None;
        }
        let item = (&b[p + 4..p + 8], &b[p + 8..p + len]);
        p += len;
        Some(item)
    })
}

/// Length of a bundled audio file in milliseconds: MP4/M4A from `mvhd`,
/// MP3 by walking its frame headers, WAV from its data chunk.
pub fn file_duration_ms(path: &Path) -> Option<u32> {
    let b = fs::read(path).ok()?;
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "mp3" => mp3_duration_ms(&b),
        "wav" => {
            if b.len() < 44 || &b[0..4] != b"RIFF" {
                return None;
            }
            let rate = u32::from_le_bytes(b[24..28].try_into().ok()?) as u64;
            let bytes_per_sec = u32::from_le_bytes(b[28..32].try_into().ok()?) as u64;
            (bytes_per_sec > 0 && rate > 0).then(|| ((b.len() as u64 - 44) * 1000 / bytes_per_sec) as u32)
        }
        _ => {
            let mut t = Track {
                path: path.to_path_buf(),
                title: String::new(),
                artist: String::new(),
                album: String::new(),
                genre: String::new(),
                duration_ms: 0,
                sample_rate: 44100,
            };
            parse_mp4(&b, &mut t);
            (t.duration_ms > 0).then_some(t.duration_ms)
        }
    }
}

/// Sum the sample counts of every MPEG audio frame (after any ID3v2 tag).
fn mp3_duration_ms(b: &[u8]) -> Option<u32> {
    let mut p = 0usize;
    if b.len() > 10 && &b[0..3] == b"ID3" {
        let size = ((b[6] as usize & 0x7f) << 21) | ((b[7] as usize & 0x7f) << 14) | ((b[8] as usize & 0x7f) << 7) | (b[9] as usize & 0x7f);
        p = 10 + size;
    }
    const BITRATES_V1_L3: [u32; 16] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
    const BITRATES_V2_L3: [u32; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];
    let mut micros: u64 = 0;
    let mut frames = 0u32;
    while p + 4 <= b.len() {
        let h = u32::from_be_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
        if h >> 21 != 0x7ff {
            p += 1;
            continue;
        }
        let version = (h >> 19) & 3; // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
        let layer = (h >> 17) & 3; // 1 = Layer III
        let bitrate_idx = ((h >> 12) & 0xf) as usize;
        let rate_idx = ((h >> 10) & 3) as usize;
        let padding = (h >> 9) & 1;
        if version == 1 || layer != 1 || rate_idx == 3 || bitrate_idx == 0 || bitrate_idx == 15 {
            p += 1;
            continue;
        }
        let base_rate = [44100u32, 48000, 32000][rate_idx];
        let (rate, bitrate, samples) = match version {
            3 => (base_rate, BITRATES_V1_L3[bitrate_idx], 1152u32),
            2 => (base_rate / 2, BITRATES_V2_L3[bitrate_idx], 576),
            _ => (base_rate / 4, BITRATES_V2_L3[bitrate_idx], 576),
        };
        let len = (samples / 8 * bitrate * 1000 / rate + padding) as usize;
        if len < 4 {
            p += 1;
            continue;
        }
        micros += samples as u64 * 1_000_000 / rate as u64;
        frames += 1;
        p += len;
    }
    (frames > 0).then(|| (micros / 1000) as u32)
}

fn parse_mp4(b: &[u8], t: &mut Track) {
    for (kind, body) in atoms(b) {
        if kind != b"moov" {
            continue;
        }
        for (k, v) in atoms(body) {
            match k {
                b"mvhd" if v.len() >= 20 => {
                    let (scale, dur) = if v[0] == 1 && v.len() >= 32 {
                        (
                            u32::from_be_bytes(v[20..24].try_into().unwrap()) as u64,
                            u64::from_be_bytes(v[24..32].try_into().unwrap()),
                        )
                    } else {
                        (
                            u32::from_be_bytes(v[12..16].try_into().unwrap()) as u64,
                            u32::from_be_bytes(v[16..20].try_into().unwrap()) as u64,
                        )
                    };
                    if scale > 0 {
                        t.duration_ms = (dur * 1000 / scale).min(u32::MAX as u64) as u32;
                    }
                }
                // The audio track's media timescale is its sample rate.
                b"trak" => {
                    for (tk, tv) in atoms(v) {
                        if tk != b"mdia" {
                            continue;
                        }
                        for (mk, mv) in atoms(tv) {
                            if mk == b"mdhd" && mv.len() >= 16 {
                                let at = if mv[0] == 1 { 20 } else { 12 };
                                if mv.len() >= at + 4 {
                                    let rate = u32::from_be_bytes(mv[at..at + 4].try_into().unwrap());
                                    if (8000..=96000).contains(&rate) {
                                        t.sample_rate = rate;
                                    }
                                }
                            }
                        }
                    }
                }
                b"udta" => {
                    for (mk, mv) in atoms(v) {
                        if mk == b"meta" && mv.len() > 4 {
                            for (ik, iv) in atoms(&mv[4..]) {
                                if ik == b"ilst" {
                                    read_ilst(iv, t);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn read_ilst(b: &[u8], t: &mut Track) {
    for (tag, body) in atoms(b) {
        let Some(text) = atoms(body).find(|(k, _)| *k == b"data").map(|(_, d)| d) else { continue };
        if text.len() < 8 {
            continue;
        }
        let s = String::from_utf8_lossy(&text[8..]).trim().to_string();
        if s.is_empty() {
            continue;
        }
        match tag {
            b"\xa9nam" => t.title = s,
            b"\xa9ART" => t.artist = s,
            b"\xa9alb" => t.album = s,
            b"\xa9gen" => t.genre = s,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    fn tag(kind: &[u8], text: &str) -> Vec<u8> {
        let mut data = vec![0, 0, 0, 1, 0, 0, 0, 0];
        data.extend_from_slice(text.as_bytes());
        atom(kind, &atom(b"data", &data))
    }

    #[test]
    fn reads_tags_duration_and_sample_rate() {
        // mvhd v0: version/flags, created, modified, timescale 1000, duration 61500.
        let mut mvhd = vec![0u8; 12];
        mvhd.extend_from_slice(&1000u32.to_be_bytes());
        mvhd.extend_from_slice(&61_500u32.to_be_bytes());
        // mdhd v0: the media timescale is the sample rate.
        let mut mdhd = vec![0u8; 12];
        mdhd.extend_from_slice(&48_000u32.to_be_bytes());
        mdhd.extend_from_slice(&0u32.to_be_bytes());
        let trak = atom(b"trak", &atom(b"mdia", &atom(b"mdhd", &mdhd)));
        let mut ilst = tag(b"\xa9nam", "Song");
        ilst.extend(tag(b"\xa9ART", "Band"));
        ilst.extend(tag(b"\xa9gen", "Rock"));
        let mut meta = vec![0u8; 4];
        meta.extend(atom(b"ilst", &ilst));
        let udta = atom(b"udta", &atom(b"meta", &meta));
        let mut moov = atom(b"mvhd", &mvhd);
        moov.extend(trak);
        moov.extend(udta);
        let file = atom(b"moov", &moov);

        let mut t = Track {
            path: PathBuf::from("x.m4a"),
            title: "x".into(),
            artist: String::new(),
            album: String::new(),
            genre: String::new(),
            duration_ms: 0,
            sample_rate: 44_100,
        };
        parse_mp4(&file, &mut t);
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.genre.as_str()), ("Song", "Band", "Rock"));
        assert_eq!(t.duration_ms, 61_500);
        assert_eq!(t.sample_rate, 48_000);
        assert_eq!(t.sample_count(), 2_952_000);
    }
}
