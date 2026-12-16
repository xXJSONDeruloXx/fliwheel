//! A synthetic iPod music library for the Metadata framework.
//!
//! Games such as musika browse the device's own library and play its songs.
//! fliwheel has no iTunesDB, so the library is built from audio files on the
//! host: `FLIWHEEL_MUSIC_DIR` (one or more folders and their subfolders,
//! separated like `PATH`), or failing that the title's own bundled `.m4a`
//! files. Tags come from the files' iTunes `ilst` atoms or MP3 ID3 tags, with
//! the file stem as the fallback title. Only the parts of a file that hold its
//! tags and length are read, so a large library loads quickly.

use std::convert::TryInto;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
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

const AUDIO_EXTS: &[&str] = &["m4a", "aac", "mp4", "mp3", "wav"];

/// How deep host music folders are walked: Artist/Album/track and then some.
const HOST_DEPTH: usize = 8;

/// The audio files in `dirs` and their subfolders, sorted: the songs a library built
/// from them would hold (less any video among the `.mp4` files).
pub fn host_files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for d in dirs {
        collect(d, &mut files, HOST_DEPTH);
    }
    files.sort();
    files.dedup();
    files
}

impl MusicLibrary {
    /// Load the host folders in `dirs`, or `bundle` when none hold music.
    pub fn load(dirs: &[PathBuf], bundle: &Path) -> MusicLibrary {
        let mut files = host_files(dirs);
        if files.is_empty() {
            collect(bundle, &mut files, 1);
            files.sort();
        }
        let mut tracks: Vec<Track> = files.into_iter().filter_map(|p| Track::read(&p)).collect();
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
    /// A track's tags and length; None for a file that is a video, not a song.
    fn read(path: &Path) -> Option<Track> {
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
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "mp3" => read_mp3(path, &mut t),
            "wav" => read_wav(path, &mut t),
            "aac" => {}
            _ => {
                if let Some(moov) = read_moov(path) {
                    if parse_mp4(&moov, &mut t) {
                        return None;
                    }
                }
            }
        }
        if t.artist.is_empty() {
            t.artist = "Unknown Artist".into();
        }
        if t.album.is_empty() {
            t.album = "Unknown Album".into();
        }
        Some(t)
    }
}

/// The `moov` atom of an MP4/M4A file, found by stepping over the top-level atoms
/// (the media data can be gigabytes; the metadata is small and may come last).
fn read_moov(path: &Path) -> Option<Vec<u8>> {
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h).ok()?;
        let mut size = u32::from_be_bytes(h[0..4].try_into().unwrap()) as u64;
        let mut header = 8u64;
        if size == 1 {
            let mut big = [0u8; 8];
            f.read_exact(&mut big).ok()?;
            size = u64::from_be_bytes(big);
            header = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < header || pos + size > len {
            return None;
        }
        if &h[4..8] == b"moov" {
            let body_len = size - header;
            if body_len > 64 << 20 {
                return None;
            }
            let mut out = ((body_len + 8) as u32).to_be_bytes().to_vec();
            out.extend_from_slice(b"moov");
            let mut body = vec![0u8; body_len as usize];
            f.read_exact(&mut body).ok()?;
            out.extend(body);
            return Some(out);
        }
        pos += size;
    }
    None
}

fn read_wav(path: &Path, t: &mut Track) {
    let Ok(mut f) = fs::File::open(path) else { return };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut h = [0u8; 44];
    if f.read_exact(&mut h).is_err() || &h[0..4] != b"RIFF" {
        return;
    }
    let rate = u32::from_le_bytes(h[24..28].try_into().unwrap());
    let bytes_per_sec = u32::from_le_bytes(h[28..32].try_into().unwrap()) as u64;
    if bytes_per_sec > 0 && (8000..=96000).contains(&rate) {
        t.sample_rate = rate;
        t.duration_ms = (len.saturating_sub(44) * 1000 / bytes_per_sec).min(u32::MAX as u64) as u32;
    }
}

/// An MPEG audio Layer III frame header: (sample rate, kbit/s, samples per frame,
/// frame length in bytes, MPEG-1, mono).
fn mp3_frame(h: u32) -> Option<(u32, u32, u32, usize, bool, bool)> {
    const BITRATES_V1_L3: [u32; 16] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
    const BITRATES_V2_L3: [u32; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];
    if h >> 21 != 0x7ff {
        return None;
    }
    let version = (h >> 19) & 3; // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
    let layer = (h >> 17) & 3; // 1 = Layer III
    let bitrate_idx = ((h >> 12) & 0xf) as usize;
    let rate_idx = ((h >> 10) & 3) as usize;
    let padding = (h >> 9) & 1;
    let mono = (h >> 6) & 3 == 3;
    if version == 1 || layer != 1 || rate_idx == 3 || bitrate_idx == 0 || bitrate_idx == 15 {
        return None;
    }
    let base_rate = [44100u32, 48000, 32000][rate_idx];
    let (rate, bitrate, samples) = match version {
        3 => (base_rate, BITRATES_V1_L3[bitrate_idx], 1152u32),
        2 => (base_rate / 2, BITRATES_V2_L3[bitrate_idx], 576),
        _ => (base_rate / 4, BITRATES_V2_L3[bitrate_idx], 576),
    };
    let len = (samples / 8 * bitrate * 1000 / rate + padding) as usize;
    (len >= 4).then_some((rate, bitrate, samples, len, version == 3, mono))
}

/// The size of an ID3v2 tag that starts `b`, header included, or 0.
fn id3v2_len(b: &[u8]) -> usize {
    if b.len() < 10 || &b[0..3] != b"ID3" {
        return 0;
    }
    let size = ((b[6] as usize & 0x7f) << 21) | ((b[7] as usize & 0x7f) << 14) | ((b[8] as usize & 0x7f) << 7) | (b[9] as usize & 0x7f);
    let footer = if b[3] >= 4 && b[5] & 0x10 != 0 { 10 } else { 0 };
    10 + size + footer
}

fn read_mp3(path: &Path, t: &mut Track) {
    let Ok(mut f) = fs::File::open(path) else { return };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut head = [0u8; 10];
    if f.read_exact(&mut head).is_err() {
        return;
    }
    let tag_len = id3v2_len(&head) as u64;
    if tag_len > 0 {
        // Text frames come before cover art in practice; 1 MB covers them.
        let mut tag = head.to_vec();
        let _ = (&mut f).take(tag_len.min(1 << 20) - 10).read_to_end(&mut tag);
        parse_id3v2(&tag, t);
    }
    // The first frame: a Xing/Info or VBRI header there gives the frame count; else the
    // file is constant bit rate and its size gives the length.
    if f.seek(SeekFrom::Start(tag_len)).is_ok() {
        let mut b = Vec::new();
        let _ = (&mut f).take(64 << 10).read_to_end(&mut b);
        let mut p = 0;
        while p + 4 <= b.len() {
            let h = u32::from_be_bytes(b[p..p + 4].try_into().unwrap());
            let Some((rate, bitrate, samples, _, mpeg1, mono)) = mp3_frame(h) else {
                p += 1;
                continue;
            };
            t.sample_rate = rate;
            let side = match (mpeg1, mono) {
                (true, false) => 32,
                (true, true) | (false, false) => 17,
                (false, true) => 9,
            };
            let frames = {
                let x = p + 4 + side;
                let v = p + 4 + 32;
                if b.len() >= x + 12 && (&b[x..x + 4] == b"Xing" || &b[x..x + 4] == b"Info") && b[x + 7] & 1 != 0 {
                    Some(u32::from_be_bytes(b[x + 8..x + 12].try_into().unwrap()) as u64)
                } else if b.len() >= v + 18 && &b[v..v + 4] == b"VBRI" {
                    Some(u32::from_be_bytes(b[v + 14..v + 18].try_into().unwrap()) as u64)
                } else {
                    None
                }
            };
            let ms = match frames {
                Some(n) => n * samples as u64 * 1000 / rate as u64,
                None => (len.saturating_sub(tag_len + p as u64)) * 8 / bitrate as u64,
            };
            if ms > 0 {
                t.duration_ms = ms.min(u32::MAX as u64) as u32;
            }
            break;
        }
    }
    // An ID3v1 tag at the end, for files without a v2 title.
    if t.artist.is_empty() && len >= 128 && f.seek(SeekFrom::Start(len - 128)).is_ok() {
        let mut v1 = [0u8; 128];
        if f.read_exact(&mut v1).is_ok() && &v1[0..3] == b"TAG" {
            let field = |r: std::ops::Range<usize>| {
                let s: String = v1[r].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
                s.trim().to_string()
            };
            let (title, artist, album) = (field(3..33), field(33..63), field(63..93));
            if !title.is_empty() {
                t.title = title;
            }
            t.artist = artist;
            t.album = album;
            if t.genre.is_empty() {
                t.genre = id3_genre(v1[127] as usize).unwrap_or_default().to_string();
            }
        }
    }
}

/// The ID3v1 genre list's first 80 entries (the ones every tagger agrees on).
fn id3_genre(i: usize) -> Option<&'static str> {
    const G: &str = "Blues|Classic Rock|Country|Dance|Disco|Funk|Grunge|Hip-Hop|Jazz|Metal|New Age|Oldies|Other|Pop|R&B|Rap|Reggae|Rock|Techno|Industrial|Alternative|Ska|Death Metal|Pranks|Soundtrack|Euro-Techno|Ambient|Trip-Hop|Vocal|Jazz+Funk|Fusion|Trance|Classical|Instrumental|Acid|House|Game|Sound Clip|Gospel|Noise|AlternRock|Bass|Soul|Punk|Space|Meditative|Instrumental Pop|Instrumental Rock|Ethnic|Gothic|Darkwave|Techno-Industrial|Electronic|Pop-Folk|Eurodance|Dream|Southern Rock|Comedy|Cult|Gangsta|Top 40|Christian Rap|Pop/Funk|Jungle|Native American|Cabaret|New Wave|Psychadelic|Rave|Showtunes|Trailer|Lo-Fi|Tribal|Acid Punk|Acid Jazz|Polka|Retro|Musical|Rock & Roll|Hard Rock";
    G.split('|').nth(i)
}

/// An ID3 text frame's value: an encoding byte, then the text.
fn id3_text(b: &[u8]) -> String {
    let Some((&enc, rest)) = b.split_first() else { return String::new() };
    let utf16 = |bytes: &[u8], big: bool| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| if big { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) })
            .take_while(|&u| u != 0)
            .collect();
        String::from_utf16_lossy(&units)
    };
    let s = match enc {
        0 => rest.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect(),
        1 => match rest {
            [0xff, 0xfe, r @ ..] => utf16(r, false),
            [0xfe, 0xff, r @ ..] => utf16(r, true),
            r => utf16(r, false),
        },
        2 => utf16(rest, true),
        _ => String::from_utf8_lossy(rest.split(|&c| c == 0).next().unwrap_or(&[])).into_owned(),
    };
    s.trim().to_string()
}

/// TIT2, TPE1, TALB and TCON (TT2, TP1, TAL, TCO in ID3v2.2) from an ID3v2 tag.
fn parse_id3v2(b: &[u8], t: &mut Track) {
    if b.len() < 10 || &b[0..3] != b"ID3" {
        return;
    }
    let major = b[3];
    let flags = b[5];
    let mut p = 10usize;
    if flags & 0x40 != 0 && major >= 3 && b.len() >= 14 {
        let n = u32::from_be_bytes(b[10..14].try_into().unwrap()) as usize;
        p += if major >= 4 { syncsafe(n) } else { n + 4 };
    }
    let (id_len, head) = if major == 2 { (3, 6) } else { (4, 10) };
    while p + head <= b.len() {
        let id = &b[p..p + id_len];
        if id[0] == 0 {
            break;
        }
        let size = if major == 2 {
            ((b[p + 3] as usize) << 16) | ((b[p + 4] as usize) << 8) | b[p + 5] as usize
        } else {
            let n = u32::from_be_bytes(b[p + 4..p + 8].try_into().unwrap()) as usize;
            if major >= 4 { syncsafe(n) } else { n }
        };
        let start = p + head;
        let Some(body) = b.get(start..start + size) else { break };
        let text = || id3_text(body);
        match id {
            b"TIT2" | b"TT2" => t.title = text(),
            b"TPE1" | b"TP1" => t.artist = text(),
            b"TALB" | b"TAL" => t.album = text(),
            b"TCON" | b"TCO" => t.genre = genre_name(&text()),
            _ => {}
        }
        p = start + size;
    }
    if t.title.is_empty() {
        t.title = t.path.file_stem().and_then(|s| s.to_str()).unwrap_or("Track").to_string();
    }
}

fn syncsafe(n: usize) -> usize {
    ((n >> 3) & 0x0fe0_0000) | ((n >> 2) & 0x001f_c000) | ((n >> 1) & 0x0000_3f80) | (n & 0x7f)
}

/// "(17)", "17" and "(17)Rock" name genre 17; anything else is the name itself.
fn genre_name(s: &str) -> String {
    let inner = s.strip_prefix('(').and_then(|r| r.split_once(')'));
    match inner {
        Some((n, rest)) if !rest.trim().is_empty() && n.parse::<usize>().is_ok() => rest.trim().to_string(),
        Some((n, _)) => n.parse().ok().and_then(id3_genre).map(str::to_string).unwrap_or_default(),
        None => s.parse().ok().and_then(id3_genre).map(str::to_string).unwrap_or_else(|| s.to_string()),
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
    bytes_duration_ms(&b, &ext)
}

/// [`file_duration_ms`] for a file already read, given its extension in lower case.
pub fn bytes_duration_ms(b: &[u8], ext: &str) -> Option<u32> {
    let path = Path::new("");
    match ext {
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
            let _ = parse_mp4(&b, &mut t);
            (t.duration_ms > 0).then_some(t.duration_ms)
        }
    }
}

/// Sum the sample counts of every MPEG audio frame (after any ID3v2 tag).
fn mp3_duration_ms(b: &[u8]) -> Option<u32> {
    let mut p = id3v2_len(b);
    let mut micros: u64 = 0;
    let mut frames = 0u32;
    while p + 4 <= b.len() {
        let h = u32::from_be_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
        let Some((rate, _, samples, len, _, _)) = mp3_frame(h) else {
            p += 1;
            continue;
        };
        micros += samples as u64 * 1_000_000 / rate as u64;
        frames += 1;
        p += len;
    }
    (frames > 0).then(|| (micros / 1000) as u32)
}

/// Fill `t` from the `moov` atom in `b`. True when the file has a video track.
fn parse_mp4(b: &[u8], t: &mut Track) -> bool {
    let mut video = false;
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
                            if mk == b"hdlr" && mv.len() >= 12 && &mv[8..12] == b"vide" {
                                video = true;
                            }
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
    video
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
        let _ = parse_mp4(&file, &mut t);
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.genre.as_str()), ("Song", "Band", "Rock"));
        assert_eq!(t.duration_ms, 61_500);
        assert_eq!(t.sample_rate, 48_000);
        assert_eq!(t.sample_count(), 2_952_000);
    }

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fliwheel-music-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn id3_frame(id: &[u8], text: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend_from_slice(&(text.len() as u32).to_be_bytes());
        v.extend_from_slice(&[0, 0]);
        v.extend_from_slice(text);
        v
    }

    /// An MPEG-1 Layer III, 128 kbit/s, 44.1 kHz stereo frame (417 bytes).
    fn mp3_frame_bytes(xing_frames: Option<u32>) -> Vec<u8> {
        let mut f = vec![0u8; 417];
        f[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        if let Some(n) = xing_frames {
            f[36..40].copy_from_slice(b"Xing");
            f[40..44].copy_from_slice(&1u32.to_be_bytes());
            f[44..48].copy_from_slice(&n.to_be_bytes());
        }
        f
    }

    #[test]
    fn reads_mp3_tags_and_length() {
        let dir = tmp_dir("mp3");
        // ID3v2.3: Latin-1 title, UTF-16 artist, numeric genre.
        let mut frames = id3_frame(b"TIT2", b"\0Song One");
        let mut artist = vec![1u8, 0xff, 0xfe];
        for u in "Bänd".encode_utf16() {
            artist.extend_from_slice(&u.to_le_bytes());
        }
        frames.extend(id3_frame(b"TPE1", &artist));
        frames.extend(id3_frame(b"TALB", b"\x03Album"));
        frames.extend(id3_frame(b"TCON", b"\0(17)"));
        let mut file = b"ID3\x03\x00\x00".to_vec();
        let n = frames.len();
        file.extend_from_slice(&[(n >> 21) as u8 & 0x7f, (n >> 14) as u8 & 0x7f, (n >> 7) as u8 & 0x7f, n as u8 & 0x7f]);
        file.extend(frames);
        // A Xing header saying 2297 frames: 2297 * 1152 / 44100 s, 60 003 ms.
        file.extend(mp3_frame_bytes(Some(2297)));
        file.extend(mp3_frame_bytes(None));
        let tagged = dir.join("tagged.mp3");
        fs::write(&tagged, &file).unwrap();
        let t = Track::read(&tagged).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.genre.as_str()), ("Song One", "Bänd", "Album", "Rock"));
        assert_eq!(t.duration_ms, 60_003);
        assert_eq!(t.sample_rate, 44_100);

        // No tag and no Xing header: constant bit rate, length from the size.
        let cbr: Vec<u8> = (0..600).flat_map(|_| mp3_frame_bytes(None)).collect();
        let plain = dir.join("Plain Name.mp3");
        fs::write(&plain, &cbr).unwrap();
        let t = Track::read(&plain).unwrap();
        assert_eq!(t.title, "Plain Name");
        assert_eq!(t.artist, "Unknown Artist");
        assert_eq!(t.duration_ms, (600 * 417 * 8 / 128) as u32);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn finds_moov_after_media_and_skips_video() {
        let dir = tmp_dir("mp4");
        let mut mvhd = vec![0u8; 12];
        mvhd.extend_from_slice(&1000u32.to_be_bytes());
        mvhd.extend_from_slice(&5_000u32.to_be_bytes());
        let mut file = atom(b"ftyp", b"M4A \0\0\0\0");
        file.extend(atom(b"mdat", &vec![0u8; 100_000]));
        file.extend(atom(b"moov", &atom(b"mvhd", &mvhd)));
        let song = dir.join("a.m4a");
        fs::write(&song, &file).unwrap();
        assert_eq!(Track::read(&song).unwrap().duration_ms, 5_000);

        let mut hdlr = vec![0u8; 8];
        hdlr.extend_from_slice(b"vide");
        let mut moov = atom(b"mvhd", &mvhd);
        moov.extend(atom(b"trak", &atom(b"mdia", &atom(b"hdlr", &hdlr))));
        let video = dir.join("clip.mp4");
        fs::write(&video, atom(b"moov", &moov)).unwrap();
        assert!(Track::read(&video).is_none());

        // Host folders are walked into their subfolders; other files are left out.
        fs::create_dir_all(dir.join("Artist/Album")).unwrap();
        fs::write(dir.join("Artist/Album/b.mp3"), mp3_frame_bytes(None)).unwrap();
        fs::write(dir.join("Artist/cover.jpg"), b"x").unwrap();
        let files = host_files(&[dir.clone()]);
        assert_eq!(files.len(), 3);
        let lib = MusicLibrary::load(&[dir.clone()], &dir);
        assert_eq!(lib.tracks.len(), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn genre_names() {
        assert_eq!(genre_name("(17)"), "Rock");
        assert_eq!(genre_name("17"), "Rock");
        assert_eq!(genre_name("(17)Indie"), "Indie");
        assert_eq!(genre_name("Shoegaze"), "Shoegaze");
    }
}
