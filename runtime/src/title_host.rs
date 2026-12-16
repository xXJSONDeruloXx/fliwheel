//! The 5.5G firmware's games, answered where RetailOS cannot answer them.
//!
//! RetailOS runs a game's code inside the emulated iPod, but two of the frameworks a game calls
//! do not work there:
//!
//! - **OpenGLES** lives on the iPod's co-processor, which is not emulated. ipod-machine answers
//!   it with its first model of the calls; core's `RetailGl` started as a port of that model and
//!   has since been measured against every title, so the firmware hands it the calls and the
//!   games look as they do when played on their own.
//! - **The music player** (`Audio:40`..`60` with the now-playing list in Metadata) starts, but
//!   the emulated RetailOS never plays a track to its end: its decoder's output is not the song
//!   and the codec's DACs are never turned on. Chess and Backgammon plays its splash jingle and
//!   waits for the player to stop before its menu, so it waited for good. [`Player`] keeps the
//!   transport on the host, with each song as long as its file on the drive, as the app's own
//!   player does.

use arm7tdmi::Bus;
use fliwheel_core::error::MemResult;
use fliwheel_core::sys::eapp::{self as eapp, music};
use fliwheel_core::sys::eapp::retail_gl::{GuestMem, RetailGl};
use ipod_machine::{Memory, TitleHost, TitleHosts};
use log::info;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The machine's memory as core's renderer reads it.
///
/// The renderer stands in for the co-processor, which reads a value where it lies; the ARM's
/// bus rounds an unaligned address down. Bubble Bash uploads its title screen's RGB565 images
/// from odd addresses, and read through the ARM's rules every pixel was a byte out.
struct Guest<'a>(&'a mut Memory);

impl fliwheel_core::memory::Memory for Guest<'_> {
    fn r32(&mut self, offset: u32) -> MemResult<u32> {
        if offset & 3 == 0 {
            return Ok(self.0.read32(offset));
        }
        let mut b = |i: u32| self.0.read8(offset.wrapping_add(i));
        Ok(u32::from_le_bytes([b(0), b(1), b(2), b(3)]))
    }
    fn w32(&mut self, offset: u32, val: u32) -> MemResult<()> {
        if offset & 3 == 0 {
            self.0.write32(offset, val);
        } else {
            for (i, v) in val.to_le_bytes().into_iter().enumerate() {
                self.0.write8(offset.wrapping_add(i as u32), v);
            }
        }
        Ok(())
    }
    fn r8(&mut self, offset: u32) -> MemResult<u8> {
        Ok(self.0.read8(offset))
    }
    fn r16(&mut self, offset: u32) -> MemResult<u16> {
        if offset & 1 == 0 {
            return Ok(self.0.read16(offset));
        }
        Ok(u16::from_le_bytes([self.0.read8(offset), self.0.read8(offset.wrapping_add(1))]))
    }
    fn w8(&mut self, offset: u32, val: u8) -> MemResult<()> {
        self.0.write8(offset, val);
        Ok(())
    }
    fn w16(&mut self, offset: u32, val: u16) -> MemResult<()> {
        if offset & 1 == 0 {
            self.0.write16(offset, val);
        } else {
            let [a, b] = val.to_le_bytes();
            self.0.write8(offset, a);
            self.0.write8(offset.wrapping_add(1), b);
        }
        Ok(())
    }
}

/// One entry of the now-playing list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Entry {
    /// A file from the game's bundle, by its path on the drive, and its length if it is known.
    Stream { path: String, ms: Option<u32> },
    /// A song from the iPod's library, by the handle RetailOS gave it.
    Track(u32),
}

/// The music player's transport, as `Audio:40..60` and Metadata's now-playing calls see it.
///
/// Ported from the app's player (`core/src/sys/eapp/mod.rs`, `handle_audio_stream_import`), on
/// the machine's microsecond clock rather than the app's frame count.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Player {
    entries: Vec<Entry>,
    index: Option<usize>,
    /// 0 stopped, 1 playing, 2 paused.
    state: u32,
    /// When the playing entry started, less the time it spent paused.
    started: u32,
    /// How long the playing entry lasts, in microseconds, when it ends.
    length: Option<u32>,
    paused_at: Option<u32>,
    /// 0 off, 1 one, 2 all.
    repeat: u32,
}

/// The imports [`Player`] answers.
const PLAYER_AUDIO: &[u32] = &[40, 41, 43, 44, 45, 46, 47, 48, 56, 60];
const PLAYER_METADATA: &[u32] = &[119, 125, 127, 133, 134];

/// Handles `Metadata:133` gives for a stream entry: none, as the app's player does.
const NO_TRACK: u32 = 0;

impl Player {
    fn hosts(framework: &str, ordinal: u32) -> bool {
        match framework {
            "Audio" => PLAYER_AUDIO.contains(&ordinal),
            "Metadata" => PLAYER_METADATA.contains(&ordinal),
            _ => false,
        }
    }

    fn entry_length(&self, i: usize) -> Option<u32> {
        match self.entries.get(i)? {
            Entry::Stream { ms, .. } => ms.map(|ms| ms.saturating_mul(1000)),
            Entry::Track(_) => None,
        }
    }

    /// A playing entry whose audio has run out stops, unless it repeats.
    fn settle(&mut self, usec: u32) {
        if self.state == 1 && self.length.is_some_and(|l| usec.wrapping_sub(self.started) >= l) {
            info!("title: song {:?} finished", self.index);
            self.state = 0;
            self.length = None;
        }
    }

    fn call(&mut self, framework: &str, ordinal: u32, regs: [u32; 4], usec: u32, name: impl FnOnce() -> String, length: impl FnOnce(&str) -> Option<u32>) -> u32 {
        self.settle(usec);
        match (framework, ordinal) {
            // Register a stream: r0 is the path record `miscTBD:14` made, the path on the drive.
            ("Audio", 40) => {
                let path = name();
                let ms = length(&path);
                info!("title: stream {} = {path:?} ({ms:?} ms)", self.entries.len());
                self.entries.push(Entry::Stream { path, ms });
                self.entries.len() as u32 - 1
            }
            ("Audio", 41) => {
                let i = regs[0] as usize;
                if i < self.entries.len() {
                    self.entries.remove(i);
                    match self.index {
                        Some(p) if p == i => {
                            self.state = 0;
                            self.index = None;
                        }
                        Some(p) if p > i => self.index = Some(p - 1),
                        _ => {}
                    }
                }
                0
            }
            // Play entry r0; `44` from r2 milliseconds in.
            ("Audio", 43 | 44) => {
                let i = regs[0] as usize;
                if i < self.entries.len() {
                    let from = if ordinal == 44 { (regs[2] as i32).max(0) as u32 } else { 0 };
                    self.index = Some(i);
                    self.state = 1;
                    self.started = usec.wrapping_sub(from.saturating_mul(1000));
                    self.paused_at = None;
                    self.length = if self.repeat == 0 { self.entry_length(i) } else { None };
                }
                0
            }
            ("Audio", 45) => {
                self.state = 0;
                0
            }
            ("Audio", 46) => {
                match (self.state, self.paused_at.take()) {
                    (1, _) => {
                        self.state = 2;
                        self.paused_at = Some(usec);
                    }
                    (2, at) => {
                        self.state = 1;
                        // Time spent paused does not count against the song.
                        if let Some(at) = at {
                            self.started = self.started.wrapping_add(usec.wrapping_sub(at));
                        }
                    }
                    _ => {}
                }
                0
            }
            ("Audio", 47 | 56) => self.state,
            ("Audio", 60) => match self.state {
                0 => 0,
                _ => self.paused_at.unwrap_or(usec).wrapping_sub(self.started) / 1000,
            },
            ("Audio", 48) => {
                self.repeat = (regs[0] & 0xff).min(2);
                // Repeat turned off after play started (Chess and Backgammon plays its jingle,
                // then turns repeat off, then waits for the player to stop): the song now ends
                // with its audio.
                self.length = match (self.repeat, self.state, self.index) {
                    (0, 1, Some(i)) => self.length.or_else(|| self.entry_length(i)),
                    (0, _, _) => self.length,
                    _ => None,
                };
                0
            }
            ("Metadata", 119) => {
                self.entries.clear();
                self.index = None;
                0
            }
            ("Metadata", 125) => self.index.map_or(u32::MAX, |i| i as u32),
            ("Metadata", 127) => {
                self.entries.push(Entry::Track(regs[1]));
                0
            }
            ("Metadata", 133) => match self.entries.get(regs[1] as usize) {
                Some(Entry::Track(h)) => *h,
                _ => NO_TRACK,
            },
            ("Metadata", 134) => self.entries.len() as u32,
            _ => 0,
        }
    }
}

/// Song lengths of the files on one drive, read once each.
struct Drive {
    image: PathBuf,
    lengths: HashMap<String, Option<u32>>,
}

impl Drive {
    fn length_ms(&mut self, path: &str) -> Option<u32> {
        if let Some(l) = self.lengths.get(path) {
            return *l;
        }
        let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        let l = read_drive_file(&self.image, path).and_then(|b| music::bytes_duration_ms(&b, &ext));
        self.lengths.insert(path.to_string(), l);
        l
    }
}

fn read_drive_file(image: &Path, path: &str) -> Option<Vec<u8>> {
    let mut fat = ipod_machine::fat::Fat32::open_ro(image).ok()?;
    let f = fat.lookup(path).ok()??;
    if f.is_dir {
        return None;
    }
    fat.read_file(f.first, f.size).ok()
}

/// A C string in guest memory, at most `max` bytes.
fn guest_string(mem: &mut Memory, at: u32, max: u32) -> String {
    let mut s = Vec::new();
    for i in 0..max {
        let b = mem.read8(at.wrapping_add(i));
        if b == 0 {
            break;
        }
        s.push(b);
    }
    String::from_utf8_lossy(&s).into_owned()
}

struct Host {
    gl: RetailGl,
    player: Player,
    drive: Drive,
}

/// What a park keeps of a [`Host`]: the drive is the machine's own and comes with it.
#[derive(Serialize, Deserialize)]
struct Kept {
    gl: Vec<u8>,
    player: Player,
}

impl TitleHost for Host {
    fn hosts(&self, framework: &str, ordinal: u32) -> bool {
        Player::hosts(framework, ordinal)
    }

    fn call(&mut self, mem: &mut Memory, framework: &str, ordinal: u32, regs: [u32; 4], sp: u32, usec: u32) -> u32 {
        if framework == "OpenGLES" {
            let mut guest = Guest(mem);
            return self.gl.call(&mut GuestMem(&mut guest), ordinal, regs, sp).unwrap_or(0);
        }
        let drive = &mut self.drive;
        self.player.call(framework, ordinal, regs, usec, || guest_string(mem, regs[0], 256), |p| drive.length_ms(p))
    }

    fn framebuffer(&self) -> &[u8] {
        &self.gl.framebuffer
    }

    fn frames_presented(&self) -> u64 {
        self.gl.frames_presented
    }

    fn save(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(&Kept { gl: self.gl.save()?, player: self.player.clone() }).ok()
    }
}

/// How much of an executable's start identifies it: RetailOS relocates a title's image in place
/// before it runs (Cubis 2's from offset 0x330), but leaves the header and the length alone.
const KEY_BYTES: usize = 0x100;

fn image_key(b: &[u8]) -> u64 {
    let len = (b.len() as u64).to_le_bytes();
    len.iter()
        .chain(&b[..b.len().min(KEY_BYTES)])
        .fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

/// The title id of each 5G build in `bundles`, by its image's [`image_key`]: the app keys its
/// per-title fixes on those ids, and RetailOS tells the machine only the image it loaded.
fn title_ids(bundles: &[PathBuf]) -> HashMap<u64, String> {
    let mut ids = HashMap::new();
    for dir in bundles {
        let Some(exe) = eapp::bundle_platform_executable(dir, 1) else { continue };
        if let Ok(b) = eapp::plaintext_executable(&exe) {
            ids.insert(image_key(&b), eapp::canonical_title(dir, &exe));
        }
    }
    ids
}

/// The title id of a game on the drive whose executable is `len` bytes: a game a computer synced
/// (still encrypted, so only its length is known before RetailOS decrypts it), named as the app
/// names the same bundle.
fn drive_title(image: &Path, len: usize) -> Option<String> {
    let mut fat = ipod_machine::fat::Fat32::open_ro(image).ok()?;
    let found = fat.walk().ok()?.into_iter().find(|f| {
        let p = f.path.to_ascii_lowercase();
        f.size as usize == len && p.starts_with("/ipod_control/games_ro/") && p.contains("/executables/") && p.ends_with(".bin")
    })?;
    let exe = Path::new(&found.path);
    let bundle = exe.parent()?.parent()?;
    Some(eapp::canonical_title(bundle, exe))
}

/// A fresh host for each game RetailOS enters from `drive`, or the one a park kept. `bundles`
/// are the library's games, to tell which one RetailOS entered; one only on the drive is named
/// from its bundle there.
pub fn hosts(drive: &Path, bundles: Vec<PathBuf>) -> TitleHosts {
    let image = drive.to_path_buf();
    let ids: OnceLock<HashMap<u64, String>> = OnceLock::new();
    Box::new(move |loaded: &[u8], saved: Option<&[u8]>| {
        let (gl, player) = match saved {
            Some(b) => {
                let k: Kept = serde_json::from_slice(b).ok()?;
                (RetailGl::load(&k.gl)?, k.player)
            }
            None => {
                let title = ids
                    .get_or_init(|| title_ids(&bundles))
                    .get(&image_key(loaded))
                    .cloned()
                    .or_else(|| drive_title(&image, loaded.len()));                info!("title: entered {}", title.as_deref().unwrap_or("a game not in the library"));
                (RetailGl::for_title(title.as_deref().unwrap_or_default()), Player::default())
            }
        };
        let drive = Drive { image: image.clone(), lengths: HashMap::new() };
        Some(Box::new(Host { gl, player, drive }) as Box<dyn TitleHost>)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ipod_machine::TitlePark;

    #[test]
    fn a_game_parked_with_its_host_comes_back_the_same() {
        let make = hosts(Path::new("no-drive.img"), Vec::new());
        let fresh = make(b"image", None).unwrap();
        let saved = fresh.save().unwrap();
        let t = TitlePark {
            names: vec!["OpenGLES".into(), "Audio".into()],
            traps: vec![(0xf001_0000, 0, 0), (0xf001_1000, 1, 56)],
            reloads: 1,
            host: saved.clone(),
        };
        let back = TitlePark::from_bytes(&t.to_bytes()).unwrap();
        assert_eq!(back, t);
        let again = make(&[], Some(&back.host)).unwrap();
        assert_eq!(again.save().unwrap(), saved);
        assert!(TitlePark::from_bytes(&t.to_bytes()[..20]).is_none());
        assert!(make(&[], Some(b"not a host")).is_none());
    }

    /// Chess and Backgammon's splash: register the jingle, play it, turn repeat off, and wait
    /// for the player to stop before the menu.
    #[test]
    fn a_jingle_stops_when_its_file_ends() {
        let mut p = Player::default();
        let mut call = |p: &mut Player, f: &str, o: u32, r0: u32, usec: u32| {
            p.call(f, o, [r0, 0, 0, 0], usec, || "iPod_Control/games_RO/21002/0.mp3".into(), |_| Some(9_064))
        };
        assert_eq!(call(&mut p, "Audio", 40, 0x1808_e374, 0), 0);
        assert_eq!(call(&mut p, "Metadata", 134, 0, 0), 1);
        call(&mut p, "Audio", 43, 0, 1_000_000);
        call(&mut p, "Audio", 48, 0, 1_000_000);
        assert_eq!(call(&mut p, "Audio", 56, 0, 5_000_000), 1);
        assert_eq!(call(&mut p, "Audio", 60, 0, 5_000_000), 4_000);
        assert_eq!(call(&mut p, "Audio", 56, 0, 10_064_000), 0);
        // Paused time does not count, and a repeating song never ends.
        call(&mut p, "Audio", 43, 0, 20_000_000);
        call(&mut p, "Audio", 46, 0, 21_000_000);
        call(&mut p, "Audio", 46, 0, 31_000_000);
        assert_eq!(call(&mut p, "Audio", 56, 0, 38_000_000), 1);
        assert_eq!(call(&mut p, "Audio", 56, 0, 39_064_000), 0);
        call(&mut p, "Audio", 48, 2, 39_064_000);
        call(&mut p, "Audio", 43, 0, 40_000_000);
        assert_eq!(call(&mut p, "Audio", 56, 0, 4_000_000_000), 1);
    }
}
