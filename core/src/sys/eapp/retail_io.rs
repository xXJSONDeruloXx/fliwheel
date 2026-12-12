//! RetailOS-faithful `AsyncFileIO` model.
//!
//! The firmware accepts each operation, returns non-zero, and calls the
//! game's completion `callback(request, context)` later, from the eApp task's
//! frame pump. A synchronous answer, whatever it returns, leaves titles wedged
//! on their first loading screen. This module performs each operation at once
//! on the host and queues the completion for the existing between-frame
//! callback dispatcher.
//!
//! The request layout and the behaviour of every entry follow the measured
//! reference implementation (siggifly `eapp-loader` `Stub::AsyncOpen`,
//! `AsyncOp`, `AsyncRead`, and the DogParty recomps' `async_file.cpp`, which
//! were checked against Apple's own `osos` implementations):
//!
//! | ordinal | entry | request in |
//! | --- | --- | --- |
//! | 0 | open(mode, path, reading, request) | r3 |
//! | 1 | close / generic operation | r0 |
//! | 2 | perform by the op byte: 3 read, 4 write, 5 seek | r0 |
//! | 3 | open(mode, path, request) | r2 |
//! | 4 | write a whole file by path (op 7), else generic operation | r2 |
//! | 5 | does a path exist (op 8) | r2 |
//! | 12/14/16 | store open / close / write (synchronous) | — |
//!
//! Open mode 1 is the writable user area (saves, settings), not a write:
//! titles read their saves back through it.
//!
//! It is enabled per title with `FLIWHEEL_EAPP_ASYNC_MODEL=retail|legacy`; the
//! default list is in [`Eapp::retail_async_default`].

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use super::{fliwheel_var, Eapp, PendingGuestCall, StagedFile};

const REQ_OPERATION: u32 = 0x04;
const REQ_FILE_OBJECT: u32 = 0x08;
const REQ_SEEK_OFFSET: u32 = 0x0c;
const REQ_SEEK_WHENCE: u32 = 0x10;
const REQ_BUFFER: u32 = 0x14;
const REQ_LENGTH: u32 = 0x18;
const REQ_STATUS: u32 = 0x20;
const REQ_SIZE_RESULT: u32 = 0x24;
const REQ_POSITION_RESULT: u32 = 0x28;
const REQ_HANDLE: u32 = 0x2c;
const REQ_CALLBACK: u32 = 0x34;
const REQ_CONTEXT: u32 = 0x38;
const FILE_OBJECT_RESULT: u32 = 0x08;

// Transfer op bytes at `+0x04`. Song Summoner's file layer picks op 3 for a
// file it opened to read (that path alone checks the position against the
// size, `0x1806efe0`) and op 4 otherwise (`0x1806f06c`); the shipped titles'
// resource loads are all op 3, which therefore takes the default (read) path.
const OP_WRITE: u8 = 4;
const OP_SEEK: u8 = 5;
/// `#4(volume, path, req)` with this op writes `[+0x14]`/`[+0x18]` as a whole
/// file (Song Summoner's `/userdata` and `S*.bin` slots).
const OP_WRITE_FILE: u8 = 7;
/// Open mode 1 names the writable user area, not a write: 57 of the 63
/// titles open their saves and settings with it to read them back.
const OPEN_MODE_USER: u32 = 1;
const STATUS_OK: u32 = 0;
const STATUS_FAILED: u32 = !0;
const MAX_TRANSFER: u32 = 1 << 24;

const STORE_OK: u32 = 0;
const STORE_REFUSED: u32 = 8;

#[derive(Debug)]
struct OpenFile {
    bytes: super::state::Shared<Vec<u8>>,
    position: usize,
    path: PathBuf,
    name: String,
    /// Opened in the user area (open mode 1).
    user: bool,
    written: bool,
    /// `bytes` were read whole from `path` (not an entry in a pack): a save
    /// state written to a file can refer to the file instead of copying it.
    whole_file: bool,
}

/// An open file's contents in a save state: inline, or (for a game file read
/// whole and not changed since) where to read them again.
#[derive(serde::Serialize, serde::Deserialize)]
enum FileBytes {
    Inline(super::state::Shared<Vec<u8>>),
    Disk { len: u64, check: u64 },
}

/// Size and a hash of the start, middle and end: enough to notice a game file
/// replaced since a state was saved, without hashing all of it.
fn sample_check(b: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let n = b.len();
    let w = 64 * 1024;
    b.len().hash(&mut h);
    b[..n.min(w)].hash(&mut h);
    b[n / 2..(n / 2 + w).min(n)].hash(&mut h);
    b[n.saturating_sub(w)..].hash(&mut h);
    h.finish()
}

#[derive(serde::Serialize, serde::Deserialize)]
struct OpenFileRepr {
    bytes: FileBytes,
    position: usize,
    path: PathBuf,
    name: String,
    user: bool,
    written: bool,
    whole_file: bool,
}

impl serde::Serialize for OpenFile {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let bytes = if super::state::writing_state_file() && self.whole_file && !self.written {
            FileBytes::Disk { len: self.bytes.len() as u64, check: sample_check(&self.bytes) }
        } else {
            FileBytes::Inline(self.bytes.clone())
        };
        OpenFileRepr {
            bytes,
            position: self.position,
            path: self.path.clone(),
            name: self.name.clone(),
            user: self.user,
            written: self.written,
            whole_file: self.whole_file,
        }
        .serialize(s)
    }
}

impl<'de> serde::Deserialize<'de> for OpenFile {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let r = OpenFileRepr::deserialize(d)?;
        let bytes = match r.bytes {
            FileBytes::Inline(b) => b,
            FileBytes::Disk { len, check } => {
                let b = fs::read(&r.path).map_err(|_| D::Error::custom(format!("the game file {} is missing", r.path.display())))?;
                if b.len() as u64 != len || sample_check(&b) != check {
                    return Err(D::Error::custom(format!(
                        "the game file {} changed since this state was saved",
                        r.path.display()
                    )));
                }
                super::state::Shared::new(b)
            }
        };
        Ok(OpenFile {
            bytes,
            position: r.position,
            path: r.path,
            name: r.name,
            user: r.user,
            written: r.written,
            whole_file: r.whole_file,
        })
    }
}

#[derive(Debug, Default)]
#[derive(serde::Serialize, serde::Deserialize)]
struct StoreEntry {
    name: String,
    bytes: super::state::Shared<Vec<u8>>,
    open: bool,
}

#[derive(Debug, Default)]
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct RetailAsyncIo {
    files: Vec<OpenFile>,
    handle_by_object: HashMap<u32, u32>,
    store: Vec<StoreEntry>,
    /// Lower-cased file name -> host path, for every file under the bundle.
    index: Option<HashMap<String, PathBuf>>,
    pub(super) ops: u64,
    /// Requests completed since the last frame, in completion order, for
    /// list delivery through `ctx+0x2c`.
    completed: Vec<u32>,
}

/// How completions reach the game.
///
/// RetailOS's frame pump (`0x0024dac8`) queries the AsyncFileIO subsystem
/// and stores the result at `ctx+0x2c` before calling the frame vector. The
/// games walk that singly linked list (`op+0` = next) through their own
/// trampoline (Royal Solitaire `0x1802bb64` -> `0x18025a24` -> `0x1802596c`),
/// which clears the op's state byte, copies the position result into the
/// stream object and then calls `op+0x34(op, op+0x38)`.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(super) enum CompletionDelivery {
    /// Publish completed requests as the `ctx+0x2c` list.
    List,
    /// Call `op+0x34` directly between frames (the reference loader's model).
    Call,
}

/// Saved-game names live in the save directory rather than the bundle. The
/// titles open a save with write mode whether they mean to read it or write
/// it, so a save is always opened to be read and only replaced by a
/// transfer that actually brings bytes.
fn is_save_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let base = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    if base == "savefile.dat" || base == "prefs" || base.ends_with(".dat") && base.contains("save")
    {
        return true;
    }
    match base.rfind(".sav") {
        Some(dot) => base[dot + 4..].bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

impl Eapp {
    pub(super) fn retail_async_default(&self) -> bool {
        // Legacy completion paths exist only for the titles tuned against them;
        // everything else (including unseen FairPlay titles) is RetailOS-faithful.
        !matches!(
            self.metadata.title.as_str(),
            "AAAAA" | "14004" | "55555" | "44444" | "99999" | "12345" | "33333"
        )
    }

    #[allow(dead_code)]
    fn retail_async_measured(&self) -> bool {
        // Titles whose loading is only reachable through the asynchronous
        // contract and which have no title-specific legacy completion path.
        matches!(
            self.metadata.title.as_str(),
            "88888" | "11002" | "11050" | "11051" | "11052" | "1C300"
                // The shared EA RLB-library titles: their legacy one-off
                // completion shims stop at the splash; the retail contract
                // reaches their menus.
                | "50513" | "50514" | "77777"
                // With the retail GL renderer these reach their menus;
                // their legacy shims stopped at the title.
                | "1500C" | "1500E" | "1B200"
        )
    }

    /// A request field's offset for this image's ABI. The nano 3G firmware
    /// (RetailOS 1.1.3 worker `0x081e3868`) moves op, file object, seek
    /// offset/whence, buffer and length 0x0c further in, status, count,
    /// position and handle 0x08 further (status `+0x28`, count `+0x2c`,
    /// position `+0x30`, handle `+0x34`), and keeps the completion function
    /// and its context at `+0x08`/`+0x0c`.
    fn rq(&self, off: u32) -> u32 {
        if !self.nano_abi {
            return off;
        }
        match off {
            REQ_CALLBACK => 0x08,
            REQ_CONTEXT => 0x0c,
            REQ_STATUS | REQ_SIZE_RESULT | REQ_POSITION_RESULT | REQ_HANDLE => off + 0x08,
            _ => off + 0x0c,
        }
    }

    pub(super) fn retail_async_enabled(&self) -> bool {
        if self.nano_abi {
            return true;
        }
        match fliwheel_var("EAPP_ASYNC_MODEL").as_deref() {
            Ok("retail") => true,
            Ok("legacy") => false,
            _ => self.retail_async_default(),
        }
    }

    fn retail_index(&mut self) -> &HashMap<String, PathBuf> {
        if self.retail_io.index.is_none() {
            let mut index = HashMap::new();
            let mut pending = vec![self.metadata.bundle_dir.clone()];
            while let Some(dir) = pending.pop() {
                let Ok(entries) = fs::read_dir(&dir) else { continue };
                let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
                entries.sort();
                for path in entries {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or_default()
                        .to_string();
                    if path.is_dir() {
                        if !name.starts_with('.') {
                            pending.push(path);
                        }
                    } else {
                        index.entry(name.to_ascii_lowercase()).or_insert(path);
                    }
                }
            }
            self.retail_io.index = Some(index);
        }
        self.retail_io.index.as_ref().unwrap()
    }

    /// Find a resource: the exact relative path first (titles ship localized
    /// files with the same leaf name in several directories), then the leaf
    /// name anywhere under the bundle, ignoring case.
    fn retail_find(&mut self, name: &str) -> Option<PathBuf> {
        if let Some(found) = self.resolve_bundle_path(name) {
            if found.is_file() {
                return Some(found);
            }
        }
        let rel = name.replace('\\', "/");
        let leaf = rel.rsplit('/').next().unwrap_or(&rel).to_ascii_lowercase();
        if leaf.is_empty() {
            return None;
        }
        self.retail_index().get(&leaf).cloned()
    }

    /// A `\name` the bundle has no file for may live in one of its hash packs
    /// (UNO's `font2.bin` holds `\fontMenuWestern.table` and five more): a
    /// u32 count, then sorted (hash, offset) pairs, the hash being
    /// `h = h * 31 + byte` over the whole name with `/` read as `\` (the
    /// game's own lookup at UNO `0x18047100`). An entry runs to the next
    /// offset.
    fn retail_pack_entry(&mut self, name: &str) -> Option<(PathBuf, Vec<u8>)> {
        if !name.starts_with('\\') && !name.starts_with('/') {
            return None;
        }
        let hash = name
            .bytes()
            .map(|b| if b == b'/' { b'\\' } else { b })
            .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let mut packs: Vec<PathBuf> = self
            .retail_index()
            .values()
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bin")))
            .cloned()
            .collect();
        packs.sort();
        for pack in packs {
            let Ok(data) = fs::read(&pack) else { continue };
            let u32_at = |o: usize| data.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let Some(count) = u32_at(0) else { continue };
            let count = count as usize;
            if count == 0 || count > 4096 || 4 + count * 8 > data.len() {
                continue;
            }
            let entries: Vec<(u32, usize)> =
                (0..count).filter_map(|i| Some((u32_at(4 + i * 8)?, u32_at(8 + i * 8)? as usize))).collect();
            let table_end = 4 + count * 8;
            let sane = entries.windows(2).all(|w| w[0].0 < w[1].0)
                && entries.iter().all(|&(_, o)| o >= table_end && o < data.len());
            if !sane {
                continue;
            }
            let Some(&(_, start)) = entries.iter().find(|(h, _)| *h == hash) else { continue };
            let end = entries.iter().map(|&(_, o)| o).filter(|&o| o > start).min().unwrap_or(data.len());
            info!(target: "EAPP_IMPORT", "retail open {:?} from pack {} at {:#x}+{:#x}", name, pack.display(), start, end - start);
            return Some((pack, data[start..end].to_vec()));
        }
        None
    }

    fn retail_save_path(&self, name: &str) -> PathBuf {
        let rel = name
            .replace('\\', "/")
            .trim_start_matches('/')
            .replace("..", "_");
        self.save_root().join(rel)
    }

    fn retail_register(&mut self, file: OpenFile) -> u32 {
        self.retail_io.files.push(file);
        self.retail_io.files.len() as u32
    }

    fn retail_file(&mut self, handle: u32) -> Option<&mut OpenFile> {
        if handle == 0 {
            return None;
        }
        self.retail_io.files.get_mut(handle as usize - 1)
    }

    pub(super) fn retail_completion_delivery(&self) -> CompletionDelivery {
        // The nano build's request carries its own completion function at
        // +0x08 (Brain Challenge `0x1803f95c`), called with the request.
        if self.nano_abi {
            return CompletionDelivery::Call;
        }
        match fliwheel_var("EAPP_ASYNC_DELIVERY").as_deref() {
            Ok("call") => CompletionDelivery::Call,
            Ok("list") => CompletionDelivery::List,
            _ => CompletionDelivery::List,
        }
    }

    /// Publish the requests completed since the previous frame as the
    /// `ctx+0x2c` list the frame vector walks. Called just before every
    /// frame-vector entry while the retail model is active.
    pub(super) fn retail_publish_completions(&mut self, ctx: u32) {
        if ctx == 0 || self.retail_completion_delivery() != CompletionDelivery::List {
            return;
        }
        // A request reused before its completion was delivered can appear
        // only once in a list; later occurrences wait for the next frame.
        let mut done = Vec::new();
        let mut later = Vec::new();
        for req in std::mem::take(&mut self.retail_io.completed) {
            if done.contains(&req) {
                later.push(req);
            } else {
                done.push(req);
            }
        }
        self.retail_io.completed = later;
        let mut head = 0u32;
        for &req in done.iter().rev() {
            self.write_guest_u32(req, head);
            head = req;
        }
        self.write_guest_u32(ctx.wrapping_add(0x2c), head);
    }

    fn retail_queue_completion(&mut self, req: u32) {
        self.retail_io.ops += 1;
        if self.retail_completion_delivery() == CompletionDelivery::List {
            self.retail_io.completed.push(req);
            return;
        }
        let cb = self.read_guest_u32(req.wrapping_add(self.rq(REQ_CALLBACK))).unwrap_or(0);
        let ctx = self.read_guest_u32(req.wrapping_add(self.rq(REQ_CONTEXT))).unwrap_or(0);
        if cb == 0 {
            debug!(target: "EAPP_IMPORT", "retail async req={:#010x} has no callback", req);
            return;
        }
        self.async_pending_requests.insert(req);
        self.pending_guest_calls.push_back(PendingGuestCall {
            pc: cb,
            arg0: req,
            arg1: ctx,
            arg2: 0,
            arg3: 0,
        });
    }

    fn retail_read_into_guest(&mut self, handle: u32, buffer: u32, length: u32) -> u32 {
        let Some(file) = self.retail_file(handle) else { return 0 };
        let start = file.position.min(file.bytes.len());
        let count = (length as usize).min(file.bytes.len() - start);
        let chunk = file.bytes[start..start + count].to_vec();
        file.position = start + count;
        let path = file.path.clone();
        if count > 0 && self.write_guest_bytes(buffer, &chunk) {
            self.staged_file_generation = self.staged_file_generation.wrapping_add(1);
            self.staged_files.insert(
                buffer,
                StagedFile {
                    generation: self.staged_file_generation,
                    payload_addr: buffer,
                    len: count as u32,
                    offset: start,
                    host_path: path,
                },
            );
        }
        count as u32
    }

    fn retail_write_from_guest(&mut self, handle: u32, buffer: u32, length: u32) -> u32 {
        if buffer == 0 || length == 0 || length >= MAX_TRANSFER {
            return 0;
        }
        let Some(data) = self.read_guest_bytes(buffer, length as usize) else { return 0 };
        let Some(name) = self.retail_file(handle).map(|f| f.name.clone()) else { return 0 };
        // Writes land in the save area, never in the bundle: a file first
        // read from the bundle (shipped defaults) is copied on write.
        let save_path = self.retail_save_path(&name);
        let Some(file) = self.retail_file(handle) else { return 0 };
        if !file.written {
            file.written = true;
            file.bytes.truncate(file.position);
            file.path = save_path;
        }
        let end = file.position + data.len();
        if end > file.bytes.len() {
            file.bytes.resize(end, 0);
        }
        file.bytes[file.position..end].copy_from_slice(&data);
        file.position = end;
        let (path, bytes) = (file.path.clone(), file.bytes.clone());
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(&path, &bytes) {
            Ok(()) => length,
            Err(err) => {
                warn!(target: "EAPP_IMPORT", "retail async write {} failed: {}", path.display(), err);
                0
            }
        }
    }

    fn retail_open(&mut self, mode: u32, path_ptr: u32, req: u32) -> u32 {
        let name = self.try_read_c_string(path_ptr, 256).unwrap_or_default();
        let save = is_save_name(&name);
        let user = mode & 0xff == OPEN_MODE_USER || save;
        // The user area holds what the game wrote earlier; until then a file
        // the bundle ships (default settings, Hold'em's `data.txt`) is read
        // from the bundle, and anything else opens empty.
        let host = if user {
            let saved = self.retail_save_path(&name);
            if saved.is_file() {
                Some(saved)
            } else {
                Some(self.retail_find(&name).unwrap_or(saved))
            }
        } else {
            self.retail_find(&name)
        };
        let handle = match host {
            Some(path) => {
                let bytes = fs::read(&path).unwrap_or_default();
                if !user && !path.is_file() {
                    0
                } else {
                    self.note_audio_asset_path(&path);
                    let whole_file = path.is_file();
                    self.retail_register(OpenFile {
                        bytes: super::state::Shared::new(bytes),
                        position: 0,
                        path,
                        name: name.clone(),
                        user,
                        written: false,
                        whole_file,
                    })
                }
            }
            None => 0,
        };
        let handle = if handle == 0 && !user {
            match self.retail_pack_entry(&name) {
                Some((path, bytes)) => self.retail_register(OpenFile {
                    bytes: super::state::Shared::new(bytes),
                    position: 0,
                    path,
                    name: name.clone(),
                    user,
                    written: false,
                    whole_file: false,
                }),
                None => 0,
            }
        } else {
            handle
        };
        let obj = self.read_guest_u32(req.wrapping_add(self.rq(REQ_FILE_OBJECT))).unwrap_or(0);
        if handle == 0 {
            let raw = self.read_guest_bytes(path_ptr, 48).unwrap_or_default();
            info!(
                target: "EAPP_IMPORT",
                "retail open {:?} mode={} req={:#010x} path_ptr={:#010x} raw={:02x?} -> MISS",
                name,
                mode & 0xff,
                req,
                path_ptr,
                raw
            );
            self.write_guest_u32(req.wrapping_add(self.rq(REQ_STATUS)), STATUS_FAILED);
            self.retail_queue_completion(req);
            return 0;
        }
        if obj != 0 {
            self.retail_io.handle_by_object.insert(obj, handle);
        }
        self.write_guest_u32(req.wrapping_add(self.rq(REQ_HANDLE)), handle);
        let buffer = self.read_guest_u32(req.wrapping_add(self.rq(REQ_BUFFER))).unwrap_or(0);
        let length = self.read_guest_u32(req.wrapping_add(self.rq(REQ_LENGTH))).unwrap_or(0);
        let has_destination = buffer != 0 && length != 0;
        let result = if has_destination {
            // An open carrying a destination buffer is the load, in either
            // area (writing it out instead put the game's unfilled buffer on
            // disk); rewind so a title that opens this way and then reads
            // still sees it all.
            let loaded = self.retail_read_into_guest(handle, buffer, length);
            if let Some(file) = self.retail_file(handle) {
                file.position = 0;
            }
            loaded
        } else {
            self.retail_file(handle).map_or(0, |f| f.bytes.len() as u32)
        };
        self.write_guest_u32(req.wrapping_add(self.rq(REQ_SIZE_RESULT)), result);
        if self.nano_abi {
            // The nano's own completion copies the handle (+0x34) into the
            // file object and hands status and count to its owner; the size
            // lands in the file object's +0x08, where Brain Challenge sizes
            // its whole-file buffer from (`0x1803d824`: `[ctx+0x174]`, the
            // object at ctx+0x16c).
            self.write_guest_u32(req.wrapping_add(self.rq(REQ_POSITION_RESULT)), 0);
            if obj != 0 {
                self.write_guest_u32(obj.wrapping_add(FILE_OBJECT_RESULT), result);
            }
        } else if self.retail_completion_delivery() == CompletionDelivery::Call {
            // Without the game's own completion trampoline, stand in for the
            // copy it would make into the file object.
            if obj != 0 {
                self.write_guest_u32(obj.wrapping_add(FILE_OBJECT_RESULT), result);
            }
        } else {
            // The game's own trampoline (Royal `0x1802596c`) copies +0x28
            // into its stream object's result word, and the RLB library reads
            // that word back as the file size (`0x1801f0c8`): the open's
            // result is the bytes loaded, or the size for a bufferless open.
            self.write_guest_u32(req.wrapping_add(self.rq(REQ_POSITION_RESULT)), result);
        }
        self.write_guest_u32(req.wrapping_add(self.rq(REQ_STATUS)), STATUS_OK);
        info!(
            target: "EAPP_IMPORT",
            "retail open {:?} mode={} req={:#010x} obj={:#010x} buf={:#010x} len={} -> handle {} result={}",
            name, mode & 0xff, req, obj, buffer, length, handle, result
        );
        self.retail_queue_completion(req);
        handle
    }

    /// `#5(area, path, req)`, op 8: does the file exist. Song Summoner
    /// (`0x1806e70c`) and Crystal Defenders ask it of `/userdata`, Bubble
    /// Bash and Tiger Woods of their saves, and hand only the status `+0x20`
    /// (and the game's own request id `+0x30`) to the caller. Until this
    /// completes the Square Enix titles stay on "Updating Settings..." or a
    /// blank screen.
    fn retail_path_exists(&mut self, area: u32, path_ptr: u32, req: u32) -> u32 {
        let name = self.try_read_c_string(path_ptr, 256).unwrap_or_default();
        let exists = self.retail_save_path(&name).is_file() || self.retail_find(&name).is_some();
        info!(
            target: "EAPP_IMPORT",
            "retail exists {:?} area={} req={:#010x} -> {}",
            name,
            area & 0xff,
            req,
            exists
        );
        self.write_guest_u32(
            req.wrapping_add(self.rq(REQ_STATUS)),
            if exists { STATUS_OK } else { STATUS_FAILED },
        );
        self.retail_queue_completion(req);
        1
    }

    /// `#4(area, path, req)`. With op 7 it writes the request's buffer as the
    /// whole file (Song Summoner's user list `/userdata` and its `S*.bin`
    /// save slots); any other op is the generic operation.
    fn retail_path_write(&mut self, area: u32, path_ptr: u32, req: u32) -> u32 {
        let op = self.read_guest_u8(req.wrapping_add(self.rq(REQ_OPERATION))).unwrap_or(0);
        let name = self.try_read_c_string(path_ptr, 256).unwrap_or_default();
        if op != OP_WRITE_FILE || name.is_empty() {
            return self.retail_operation(req);
        }
        let buffer = self.read_guest_u32(req.wrapping_add(self.rq(REQ_BUFFER))).unwrap_or(0);
        let length = self.read_guest_u32(req.wrapping_add(self.rq(REQ_LENGTH))).unwrap_or(0);
        let data = if length < MAX_TRANSFER {
            self.read_guest_bytes(buffer, length as usize)
        } else {
            None
        };
        let path = self.retail_save_path(&name);
        let written = data.is_some_and(|data| {
            path.parent().map_or(true, |p| fs::create_dir_all(p).is_ok()) && fs::write(&path, &data).is_ok()
        });
        info!(
            target: "EAPP_IMPORT",
            "retail write file {:?} area={} req={:#010x} len={} -> {} ok={}",
            name,
            area & 0xff,
            req,
            length,
            path.display(),
            written
        );
        self.write_guest_u32(req.wrapping_add(self.rq(REQ_SIZE_RESULT)), if written { length } else { 0 });
        self.write_guest_u32(
            req.wrapping_add(self.rq(REQ_STATUS)),
            if written { STATUS_OK } else { STATUS_FAILED },
        );
        self.retail_queue_completion(req);
        1
    }

    fn retail_operation(&mut self, req: u32) -> u32 {
        self.write_guest_u32(req.wrapping_add(self.rq(REQ_STATUS)), STATUS_OK);
        self.retail_queue_completion(req);
        1
    }

    fn retail_perform(&mut self, req: u32) -> u32 {
        let buffer = self.read_guest_u32(req.wrapping_add(self.rq(REQ_BUFFER))).unwrap_or(0);
        let length = self.read_guest_u32(req.wrapping_add(self.rq(REQ_LENGTH))).unwrap_or(0);
        let obj = self.read_guest_u32(req.wrapping_add(self.rq(REQ_FILE_OBJECT))).unwrap_or(0);
        let op = self.read_guest_u8(req.wrapping_add(self.rq(REQ_OPERATION))).unwrap_or(0);
        // RetailOS resolves the stream through the handle the game copies
        // into +0x2c (`0x180259a8` in the RLB library: `op+0x2c = [stream]`),
        // not through the file object, which titles reuse across files.
        let cached = self.read_guest_u32(req.wrapping_add(self.rq(REQ_HANDLE))).unwrap_or(0);
        let handle = if cached != 0 && (cached as usize) <= self.retail_io.files.len() {
            cached
        } else {
            self.retail_io.handle_by_object.get(&obj).copied().unwrap_or(0)
        };
        let got = if handle == 0 {
            0
        } else if op == OP_SEEK {
            let offset = self.read_guest_u32(req.wrapping_add(self.rq(REQ_SEEK_OFFSET))).unwrap_or(0) as i32;
            let whence = self.read_guest_u8(req.wrapping_add(self.rq(REQ_SEEK_WHENCE))).unwrap_or(0);
            let at = self.retail_file(handle).map_or(0, |f| {
                let size = f.bytes.len() as i64;
                let base = match whence {
                    1 => f.position as i64,
                    2 => size,
                    _ => 0,
                };
                f.position = (base + offset as i64).clamp(0, size) as usize;
                f.position as u32
            });
            self.write_guest_u32(req.wrapping_add(self.rq(REQ_POSITION_RESULT)), at);
            debug!(
                target: "EAPP_IMPORT",
                "retail seek req={:#010x} handle={} offset={} whence={} -> {}",
                req, handle, offset, whence, at
            );
            0
        } else if op == OP_WRITE {
            // The direction is the op's, never the open mode's: a save
            // opened in the user area is read back with op 3 like any file.
            let n = self.retail_write_from_guest(handle, buffer, length);
            let at = self.retail_file(handle).map_or(0, |f| f.position as u32);
            self.write_guest_u32(req.wrapping_add(self.rq(REQ_POSITION_RESULT)), at);
            n
        } else if buffer == 0 && length > 0 {
            self.retail_file(handle).map_or(0, |f| {
                let moved = (length as usize).min(f.bytes.len().saturating_sub(f.position));
                f.position += moved;
                moved as u32
            })
        } else {
            self.retail_read_into_guest(handle, buffer, length)
        };
        if obj != 0 && self.retail_completion_delivery() == CompletionDelivery::Call && !self.nano_abi {
            self.write_guest_u32(obj.wrapping_add(FILE_OBJECT_RESULT), got);
        }
        if op != OP_SEEK {
            // RetailOS's worker (`0x001e3788` table: op 3 `0x001e3d90`, op 4
            // `0x001e3e2c`) stores the transferred byte count at +0x24.
            self.write_guest_u32(req.wrapping_add(self.rq(REQ_SIZE_RESULT)), got);
        }
        // The nano builds ask for up to the end of the file (Brain Challenge
        // reads with length 0xffffffff); a transfer that stops there succeeds
        // with the count in +0x2c.
        let ok = op == OP_SEEK
            || length == 0
            || (got == length && got > 0)
            || (self.nano_abi && got > 0);
        debug!(
            target: "EAPP_IMPORT",
            "retail perform req={:#010x} op={} handle={} buf={:#010x} len={} -> {} ok={}",
            req, op, handle, buffer, length, got, ok
        );
        self.write_guest_u32(
            req.wrapping_add(self.rq(REQ_STATUS)),
            if ok { STATUS_OK } else { STATUS_FAILED },
        );
        self.retail_queue_completion(req);
        // Accepting the request is what the return reports (`0x001e36c8`
        // returns non-zero once queued); Royal Solitaire's seek wrapper only
        // marks the operation in flight on a non-zero answer and otherwise
        // resubmits forever. The answer is exactly 1, never the byte count
        // (nano 3G `0x081e3800` ends `mov r0, #1`): Phase stores `result ^ 1`
        // as its stream error flag, so any other value fails the read.
        u32::from(handle != 0)
    }

    fn retail_store_open(&mut self, path_ptr: u32, record: u32) -> u32 {
        let name = self.try_read_c_string(path_ptr, 256).unwrap_or_default();
        if name.is_empty() {
            return STORE_REFUSED;
        }
        let slot = match self.retail_io.store.iter().position(|e| !e.open) {
            Some(i) => i,
            None => {
                self.retail_io.store.push(StoreEntry::default());
                self.retail_io.store.len() - 1
            }
        };
        self.retail_io.store[slot] = StoreEntry { name: name.clone(), bytes: super::state::Shared::new(Vec::new()), open: true };
        if record != 0 {
            self.write_guest_u32(record, slot as u32 + 1);
        }
        info!(target: "EAPP_IMPORT", "retail store open {:?} -> {}", name, slot + 1);
        STORE_OK
    }

    fn retail_store_write(&mut self, handle: u32, data: u32, size: u32) -> u32 {
        if handle == 0 || data == 0 || size == 0 || size > MAX_TRANSFER {
            return STORE_REFUSED;
        }
        let Some(bytes) = self.read_guest_bytes(data, size as usize) else { return STORE_REFUSED };
        match self.retail_io.store.get_mut(handle as usize - 1) {
            Some(entry) if entry.open => {
                entry.bytes.extend_from_slice(&bytes);
                STORE_OK
            }
            _ => STORE_REFUSED,
        }
    }

    fn retail_store_close(&mut self, handle: u32) -> u32 {
        let Some(entry) = handle
            .checked_sub(1)
            .and_then(|i| self.retail_io.store.get_mut(i as usize))
            .filter(|e| e.open)
        else {
            return STORE_REFUSED;
        };
        entry.open = false;
        let name = entry.name.clone();
        let bytes = std::mem::take(&mut entry.bytes);
        if bytes.is_empty() {
            return STORE_OK;
        }
        let path = self.retail_save_path(&name);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(&path, &bytes) {
            Ok(()) => {
                info!(target: "EAPP_IMPORT", "retail store commit {} ({} bytes)", path.display(), bytes.len());
                STORE_OK
            }
            Err(_) => STORE_REFUSED,
        }
    }

    pub(super) fn handle_retail_async_import(&mut self, ordinal: u32, args: [u32; 4]) -> Option<u32> {
        let ret = match ordinal {
            0 => self.retail_open(args[0], args[1], args[3]),
            3 => self.retail_open(args[0], args[1], args[2]),
            1 => self.retail_operation(args[0]),
            4 => self.retail_path_write(args[0], args[1], args[2]),
            2 => self.retail_perform(args[0]),
            5 => self.retail_path_exists(args[0], args[1], args[2]),
            12 => self.retail_store_open(args[1], args[2]),
            14 => self.retail_store_close(args[0]),
            16 => self.retail_store_write(args[0], args[1], args[2]),
            _ => return None,
        };
        if super::env_os("FLIWHEEL_IO_TRACE").is_some() {
            let lr = self.cpu.reg_get(self.cpu.mode(), 14);
            let mut path = self.try_read_c_string(args[1], 128).unwrap_or_default();
            let req = match ordinal {
                4 | 5 => args[2],
                2 => args[0],
                _ => 0,
            };
            if ordinal == 2 {
                let handle = self.read_guest_u32(req.wrapping_add(self.rq(REQ_HANDLE))).unwrap_or(0);
                if let Some(f) = self.retail_file(handle) {
                    path = format!("{} user={}", f.name, f.user);
                }
            }
            let fields = if req != 0 {
                self.read_guest_bytes(req, 0x3c).unwrap_or_default()
            } else {
                Vec::new()
            };
            info!(
                target: "EAPP_IMPORT",
                "IO AsyncFileIO:{} r0={:#x} r1={:#x} {:?} r2={:#x} r3={:#x} lr={:#010x} frame={} req={:02x?} -> {:#x}",
                ordinal,
                args[0],
                args[1],
                path,
                args[2],
                args[3],
                lr,
                self.frame_counter,
                fields,
                ret
            );
        }
        Some(ret)
    }
}

#[cfg(test)]
mod tests {
    use super::is_save_name;

    #[test]
    fn recognizes_save_names() {
        for name in ["jdmgp.sav", "lost.sav0", "savefile.dat", "options.sav"] {
            assert!(is_save_name(name), "{}", name);
        }
        for name in ["jdmgsheets0", "c00bank/0.wav", "rserver.bin", "main.rlb"] {
            assert!(!is_save_name(name), "{}", name);
        }
    }
}
