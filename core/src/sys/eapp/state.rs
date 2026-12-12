//! Save states: the whole emulated iPod at one moment.
//!
//! RAM is kept as shared pages (`RamSnapshot`), so a state costs only the
//! pages written since the previous one; everything else (CPU, the GL, audio,
//! file and async-I/O state the emulator keeps for the game) is serialized
//! with serde. A state is restored in place: fields a state leaves out (the
//! host's input, frame and audio handles, configuration, diagnostics) stay as
//! they are.

use std::convert::TryInto;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bincode::Options;
use serde::{Deserialize, Serialize};

use super::Eapp;
use crate::devices::generic::{Ram, RamSnapshot};

/// A field a save state leaves out: it saves as nothing, and restoring a
/// state in place leaves it as it is. Used for the host's handles (input,
/// frame, audio), configuration, caches and diagnostics, and the RAM (saved
/// separately as shared pages).
#[derive(Debug, Default, Clone)]
pub struct Kept<T>(pub T);

impl<T> std::ops::Deref for Kept<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> std::ops::DerefMut for Kept<T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T> Serialize for Kept<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_unit()
    }
}

impl<'de, T> Deserialize<'de> for Kept<T> {
    fn deserialize<D: serde::Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(serde::de::Error::custom("a save state is only restored in place"))
    }
    fn deserialize_in_place<D: serde::Deserializer<'de>>(d: D, _place: &mut Self) -> Result<(), D::Error> {
        <()>::deserialize(d)
    }
}

/// A large buffer (a game file's contents, a texture) shared between the
/// running emulator and the snapshots that hold it: it is copied only when
/// changed while shared (`Arc::make_mut`). Snapshots kept in memory hold the
/// `Arc` rather than a serialized copy.
#[derive(Debug, Default)]
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    pub fn new(v: T) -> Self {
        Shared(Arc::new(v))
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T: AsRef<U>, U: ?Sized> AsRef<U> for Shared<T> {
    fn as_ref(&self) -> &U {
        (*self.0).as_ref()
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}
impl<T: Eq> Eq for Shared<T> {}

type AnyArc = Arc<dyn std::any::Any + Send + Sync>;

/// While a snapshot is being taken or restored in memory: the shared
/// buffers by index (and, when saving, the index of each one already seen).
#[derive(Default)]
struct SideStore {
    items: Vec<AnyArc>,
    seen: std::collections::HashMap<usize, u32>,
}

thread_local! {
    static SIDE: std::cell::RefCell<Option<SideStore>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    static WRITING_FILE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the state being serialized goes to a file (then game files read
/// whole and unchanged are referred to rather than copied).
pub(super) fn writing_state_file() -> bool {
    WRITING_FILE.with(|w| w.get())
}

fn with_side<R>(items: Option<Vec<AnyArc>>, f: impl FnOnce() -> R) -> (R, Vec<AnyArc>) {
    SIDE.with(|s| *s.borrow_mut() = Some(SideStore { items: items.unwrap_or_default(), seen: Default::default() }));
    let r = f();
    let store = SIDE.with(|s| s.borrow_mut().take()).unwrap_or_default();
    (r, store.items)
}

impl<T: Serialize + Send + Sync + 'static> Serialize for Shared<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let idx = SIDE.with(|side| {
            let mut side = side.borrow_mut();
            let side = side.as_mut()?;
            let key = Arc::as_ptr(&self.0) as *const u8 as usize;
            let n = side.items.len() as u32;
            let idx = *side.seen.entry(key).or_insert(n);
            if idx == n {
                side.items.push(self.0.clone() as AnyArc);
            }
            Some(idx)
        });
        match idx {
            Some(i) => (1u8, i).serialize(s),
            None => (0u8, &*self.0).serialize(s),
        }
    }
}

struct SharedVisitor<T>(std::marker::PhantomData<T>);

impl<'de, T: Deserialize<'de> + Send + Sync + 'static> serde::de::Visitor<'de> for SharedVisitor<T> {
    type Value = Shared<T>;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a shared buffer")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        use serde::de::Error;
        let tag: u8 = seq.next_element()?.ok_or_else(|| A::Error::custom("shared buffer tag"))?;
        if tag == 1 {
            let idx: u32 = seq.next_element()?.ok_or_else(|| A::Error::custom("shared buffer index"))?;
            let item = SIDE.with(|side| side.borrow().as_ref().and_then(|s| s.items.get(idx as usize).cloned()));
            let item = item.ok_or_else(|| A::Error::custom("shared buffer missing"))?;
            let arc = item.downcast::<T>().map_err(|_| A::Error::custom("shared buffer of another type"))?;
            Ok(Shared(arc))
        } else {
            let v: T = seq.next_element()?.ok_or_else(|| A::Error::custom("shared buffer value"))?;
            Ok(Shared(Arc::new(v)))
        }
    }
}

impl<'de, T: Deserialize<'de> + Send + Sync + 'static> Deserialize<'de> for Shared<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_tuple(2, SharedVisitor(std::marker::PhantomData))
    }
}

/// Bumped when the format changes; a state from another version is refused.
const FORMAT: u32 = 1;
const MAGIC: &[u8; 8] = b"FWSTATE\0";

fn opts() -> impl Options {
    bincode::DefaultOptions::new()
}

/// The game's own save files (its save folder), as of the last save state:
/// a file whose time and size are unchanged is not read again.
#[derive(Default, Debug)]
pub struct SaveFileCache {
    files: std::collections::HashMap<PathBuf, (std::time::SystemTime, u64, Arc<Vec<u8>>)>,
}

type SaveFiles = Arc<Vec<(String, Arc<Vec<u8>>)>>;

/// The nano's system-wide player list, kept in a state under this name.
const USERS_FILE: &str = "@users.txt";

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&p, out),
            Ok(t) if t.is_file() => out.push(p),
            _ => {}
        }
    }
}

/// One saved moment.
#[derive(Clone)]
pub struct EmuState {
    /// Image, work RAM, game heap, DMA framebuffer.
    ram: [RamSnapshot; 4],
    /// The serialized rest, LZ4-compressed when `packed`.
    blob: Arc<Vec<u8>>,
    packed: bool,
    /// The `Shared` buffers the blob refers to by index.
    side: Arc<Vec<AnyArc>>,
    /// What the screen showed (0xAARRGGBB, 320x240), LZ4-compressed.
    frame: Arc<Vec<u8>>,
    /// The game's save files then (paths relative to its save folder): a
    /// state is the whole moment, saves included, as with a console's
    /// battery-backed memory.
    saves: SaveFiles,
    pub frame_count: u64,
}

fn pack_frame(f: &[u32]) -> Vec<u8> {
    let bytes: Vec<u8> = f.iter().flat_map(|p| p.to_le_bytes()).collect();
    lz4_flex::compress_prepend_size(&bytes)
}

impl EmuState {
    /// The serialized part's size (RAM pages and shared buffers are shared
    /// with other states).
    pub fn blob_len(&self) -> usize {
        self.blob.len()
    }

    /// What the screen showed (0xAARRGGBB, 320x240), or nothing.
    pub fn frame(&self) -> Vec<u32> {
        lz4_flex::decompress_size_prepended(&self.frame)
            .map(|b| b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
            .unwrap_or_default()
    }

    /// Roughly the memory this state holds that `prev` does not share.
    pub fn bytes_beyond(&self, prev: Option<&EmuState>) -> usize {
        let mut n = self.blob.len() + self.frame.len();
        for (i, r) in self.ram.iter().enumerate() {
            for (p, page) in r.pages.iter().enumerate() {
                let shared = prev.is_some_and(|q| q.ram[i].pages.get(p).is_some_and(|x| Arc::ptr_eq(x, page)));
                if !shared {
                    n += page.len();
                }
            }
        }
        n
    }
}

/// The file form: distinct RAM pages once each, everything else inline.
#[derive(Serialize, Deserialize)]
struct StateFile {
    format: u32,
    build: String,
    title: String,
    frame_count: u64,
    ram: Vec<(usize, Vec<u32>, Vec<Vec<u8>>)>,
    blob: Vec<u8>,
    frame: Vec<u32>,
    saves: Vec<(String, Vec<u8>)>,
}

fn build_id() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

impl Eapp {
    fn rams(&mut self) -> [&mut Ram; 4] {
        let b = &mut self.bus;
        [&mut *b.image, &mut *b.work_ram, &mut *b.game_heap, &mut *b.dma_framebuf]
    }

    fn snapshot(&mut self, inline: bool) -> Result<EmuState, String> {
        let (blob, side) = if inline {
            WRITING_FILE.with(|w| w.set(true));
            let r = opts().serialize(&*self);
            WRITING_FILE.with(|w| w.set(false));
            (r, Vec::new())
        } else {
            with_side(None, || opts().serialize(&*self))
        };
        let blob = blob.map_err(|e| format!("serialize: {}", e))?;
        let blob = if inline { blob } else { lz4_flex::compress_prepend_size(&blob) };
        let ram = self.rams().map(|r| r.snapshot());
        let frame = self.render_state.lock().map(|f| pack_frame(&f)).unwrap_or_default();
        Ok(EmuState {
            ram,
            blob: Arc::new(blob),
            packed: !inline,
            side: Arc::new(side),
            frame: Arc::new(frame),
            saves: self.collect_saves(),
            frame_count: self.frame_counter,
        })
    }

    /// What the screen shows now (0xAARRGGBB, 320x240).
    pub fn current_frame(&self) -> Vec<u32> {
        self.render_state.lock().map(|f| f.clone()).unwrap_or_default()
    }

    /// Put `frame` (0xAARRGGBB, 320x240) on the screen, as when a state is
    /// shown without running the game (rewinding).
    pub fn show_frame(&self, frame: &[u32]) {
        if let Ok(mut f) = self.render_state.lock() {
            if frame.len() == f.len() || f.is_empty() {
                f.clear();
                f.extend_from_slice(frame);
            }
        }
    }

    /// The emulator's state now, for keeping in memory (slots, rewind). Cheap
    /// to repeat: RAM pages not written since the last snapshot or restore,
    /// and game files and textures not changed, are shared.
    pub fn save_state(&mut self) -> Result<EmuState, String> {
        self.snapshot(false)
    }

    /// Return to `state`. If it cannot be applied, the emulator is left as it
    /// was.
    pub fn load_state(&mut self, state: &EmuState) -> Result<(), String> {
        let lens: Vec<usize> = self.rams().iter().map(|r| r.len()).collect();
        if state.ram.iter().map(|r| r.len).collect::<Vec<_>>() != lens {
            return Err("the state is from another game or build".into());
        }
        let backup = self.save_state()?;
        if let Err(e) = self.apply(state) {
            let _ = self.apply(&backup);
            return Err(e);
        }
        // Wheel movement the host reported but the game had not read yet belongs to
        // the moment left behind, not the one returned to.
        if let Ok(mut i) = self.input_state.lock() {
            i.wheel_delta = 0.0;
        }
        self.restore_saves(&state.saves);
        log::info!(target: "EAPP", "save state loaded: frame {}", self.frame_counter);
        self.show_frame(&state.frame());
        Ok(())
    }

    /// The game's save files now: those unchanged since the last call are
    /// shared rather than read again.
    fn collect_saves(&mut self) -> SaveFiles {
        let root = self.save_root();
        let mut paths = Vec::new();
        walk(&root, &mut paths);
        paths.sort();
        let cache = &mut self.save_files.files;
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for p in paths {
            let Ok(meta) = std::fs::metadata(&p) else { continue };
            let (mtime, len) = (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len());
            let bytes = match cache.get(&p) {
                Some((t, l, b)) if *t == mtime && *l == len => b.clone(),
                _ => {
                    let Ok(b) = std::fs::read(&p) else { continue };
                    let b = Arc::new(b);
                    cache.insert(p.clone(), (mtime, len, b.clone()));
                    b
                }
            };
            let rel = p.strip_prefix(&root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            seen.insert(p);
            out.push((rel, bytes));
        }
        // The nano's player list is system-wide but read lazily by the game, so it
        // belongs to the moment too.
        if let Some(users) = super::nano::NanoUsers::path() {
            if let Ok(b) = std::fs::read(&users) {
                out.push((USERS_FILE.to_string(), Arc::new(b)));
            }
        }
        cache.retain(|p, _| seen.contains(p));
        Arc::new(out)
    }

    /// Put the game's save folder back as `saves` had it: files then present
    /// get those contents, files since created are removed.
    fn restore_saves(&mut self, saves: &SaveFiles) {
        let root = self.save_root();
        if let Some(users) = super::nano::NanoUsers::path() {
            match saves.iter().find(|(rel, _)| rel == USERS_FILE) {
                Some((_, b)) => {
                    if std::fs::read(&users).ok().as_deref() != Some(b.as_slice()) {
                        if let Some(dir) = users.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(&users, b.as_slice());
                    }
                }
                None => {
                    let _ = std::fs::remove_file(&users);
                }
            }
        }
        let want: std::collections::HashMap<PathBuf, &Arc<Vec<u8>>> =
            saves.iter().filter(|(rel, _)| rel != USERS_FILE).map(|(rel, b)| (root.join(rel), b)).collect();
        let mut now = Vec::new();
        walk(&root, &mut now);
        for p in now {
            if !want.contains_key(&p) {
                let _ = std::fs::remove_file(&p);
                self.save_files.files.remove(&p);
            }
        }
        for (p, bytes) in want {
            if std::fs::read(&p).ok().as_deref() == Some(bytes.as_slice()) {
                continue;
            }
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::write(&p, bytes.as_slice()).is_ok() {
                if let Ok(meta) = std::fs::metadata(&p) {
                    let t = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                    self.save_files.files.insert(p.clone(), (t, meta.len(), bytes.clone()));
                }
            }
        }
    }

    fn apply(&mut self, state: &EmuState) -> Result<(), String> {
        let mut rams = self.rams();
        for i in 0..4 {
            if !rams[i].restore(&state.ram[i]) {
                return Err("RAM size differs".into());
            }
        }
        let unpacked;
        let blob: &[u8] = if state.packed {
            unpacked = lz4_flex::decompress_size_prepended(&state.blob).map_err(|e| format!("unpack: {}", e))?;
            &unpacked
        } else {
            &state.blob
        };
        let (r, _) = with_side(Some((*state.side).clone()), || {
            let mut de = bincode::Deserializer::from_slice(blob, opts());
            Deserialize::deserialize_in_place(&mut de, self)
        });
        r.map_err(|e| format!("deserialize: {}", e))
    }

    /// The emulator's state now, as a file's bytes.
    pub fn save_state_file(&mut self) -> Result<Vec<u8>, String> {
        let state = self.snapshot(true)?;
        let file = StateFile {
            format: FORMAT,
            build: build_id(),
            title: self.metadata.title.clone(),
            frame_count: state.frame_count,
            ram: state
                .ram
                .iter()
                .map(|r| {
                    let (index, data) = r.distinct();
                    (r.len, index, data.iter().map(|d| d.to_vec()).collect())
                })
                .collect(),
            blob: (*state.blob).clone(),
            frame: state.frame(),
            saves: state.saves.iter().map(|(p, b)| (p.clone(), (**b).clone())).collect(),
        };
        let mut out = MAGIC.to_vec();
        out.extend(opts().serialize(&file).map_err(|e| e.to_string())?);
        Ok(out)
    }

    /// A state read back from `save_state_file`, to pass to `load_state`.
    pub fn state_from_file(&self, bytes: &[u8]) -> Result<EmuState, String> {
        let body = bytes.strip_prefix(&MAGIC[..]).ok_or("not a save state")?;
        let file: StateFile = opts().deserialize(body).map_err(|e| format!("damaged save state: {}", e))?;
        if file.format != FORMAT || file.build != build_id() {
            return Err(format!("this save state is from another version ({})", file.build));
        }
        if file.title != self.metadata.title {
            return Err("this save state is from another game".into());
        }
        let mut ram = Vec::new();
        for (len, index, data) in file.ram {
            ram.push(RamSnapshot::from_distinct(len, &index, data).ok_or("damaged save state")?);
        }
        let ram: [RamSnapshot; 4] = ram.try_into().map_err(|_| "damaged save state")?;
        Ok(EmuState {
            ram,
            blob: Arc::new(file.blob),
            packed: false,
            side: Arc::new(Vec::new()),
            frame: Arc::new(pack_frame(&file.frame)),
            saves: Arc::new(file.saves.into_iter().map(|(p, b)| (p, Arc::new(b))).collect()),
            frame_count: file.frame_count,
        })
    }
}
