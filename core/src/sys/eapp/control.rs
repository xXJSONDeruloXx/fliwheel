//! Agent-native control channel.
//!
//! A line protocol on a local TCP socket that drives a running title without
//! going through the host window system. Every command is applied at a guest
//! frame boundary, so a press always spans whole guest frames and can never
//! fall between two `InputEvents` polls the way a short host key tap can.
//!
//! Start it with `eapp --control 127.0.0.1:7777 ...` (or
//! `FLIWHEEL_CONTROL=...`) and talk to it with `fliwheel-ctl` or any client
//! that writes newline-terminated commands. Each command gets one reply line.
//!
//! ```text
//! frame                      -> "frame 1234"
//! press KEY [FRAMES]         hold action|menu|up|down|left|right (default 3)
//! wheel DELTA [FRAMES]       turn the wheel DELTA steps per frame (default 1 frame)
//! wait FRAMES                reply once that many guest frames have run
//! shot PATH                  write the presented 320x240 frame (.png or .ppm)
//! release                    drop every active hold
//! state save|load SLOT       save states kept in memory
//! statefile save|load PATH   save states in files
//! quit                       stop the emulator
//! ```
//! Several commands may be joined with `;` on one line; replies are joined
//! the same way.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Debug, Clone)]
pub(super) enum ControlCmd {
    Frame,
    Press { key: String, frames: u64 },
    Wheel { delta: f32, frames: u64 },
    Touch { position: u8, frames: u64 },
    Wait { frames: u64 },
    Shot { path: String },
    Release,
    Quit,
    /// Read guest memory: `peek ADDR [LEN]` (hex address, LEN bytes, 64 by default).
    Peek { addr: u32, len: u32 },
    /// Log the registers the next N times the guest reaches a PC: `trace ADDR [N]`.
    Trace { addr: u32, count: u32 },
    /// `state save|load SLOT`: save states held in memory.
    State { load: bool, slot: u32 },
    /// `statefile save|load PATH`: save states in files.
    StateFile { load: bool, path: String },
}

pub(super) struct ControlRequest {
    pub cmd: ControlCmd,
    pub reply: Sender<String>,
}

fn parse(line: &str) -> Result<ControlCmd, String> {
    let mut it = line.split_whitespace();
    let verb = it.next().unwrap_or("").to_ascii_lowercase();
    let num = |s: Option<&str>, default: u64| -> Result<u64, String> {
        match s {
            None => Ok(default),
            Some(v) => v.parse::<u64>().map_err(|_| format!("bad number {v:?}")),
        }
    };
    match verb.as_str() {
        "frame" => Ok(ControlCmd::Frame),
        "press" | "hold" => {
            let key = it.next().ok_or("press needs a key")?.to_ascii_lowercase();
            if !matches!(
                key.as_str(),
                "action" | "select" | "menu" | "up" | "down" | "left" | "right" | "play" | "prev" | "next"
            ) {
                return Err(format!("unknown key {key:?}"));
            }
            Ok(ControlCmd::Press { key, frames: num(it.next(), 3)?.max(1) })
        }
        "wheel" => {
            let delta = it
                .next()
                .ok_or("wheel needs a delta")?
                .parse::<f32>()
                .map_err(|_| "bad wheel delta".to_string())?;
            Ok(ControlCmd::Wheel { delta, frames: num(it.next(), 1)?.max(1) })
        }
        "touch" => {
            // The position byte the poll reports: an angle counter-clockwise from three
            // o'clock (right 0, top 64, left 128, bottom 192), or one of those names. This is
            // what LOST walks by ("touch the lower side of the wheel").
            let at = it.next().ok_or("touch needs a position")?.to_ascii_lowercase();
            let position = match at.as_str() {
                "right" | "next" => 0,
                "top" | "menu" => 64,
                "left" | "prev" => 128,
                "bottom" | "play" => 192,
                n => n.parse::<u8>().map_err(|_| format!("bad touch position {n:?}"))?,
            };
            Ok(ControlCmd::Touch { position, frames: num(it.next(), 1)?.max(1) })
        }
        "wait" => Ok(ControlCmd::Wait { frames: num(it.next(), 1)? }),
        "shot" | "screenshot" => {
            let path = it.collect::<Vec<_>>().join(" ");
            if path.is_empty() {
                return Err("shot needs a path".into());
            }
            Ok(ControlCmd::Shot { path })
        }
        "release" => Ok(ControlCmd::Release),
        "peek" | "trace" => {
            let a = it.next().ok_or("needs an address")?;
            let addr = u32::from_str_radix(a.trim_start_matches("0x"), 16).map_err(|_| format!("bad address {a:?}"))?;
            if verb == "peek" {
                Ok(ControlCmd::Peek { addr, len: num(it.next(), 64)?.min(4096) as u32 })
            } else {
                Ok(ControlCmd::Trace { addr, count: num(it.next(), 1)? as u32 })
            }
        }
        "quit" | "exit" => Ok(ControlCmd::Quit),
        "state" | "statefile" => {
            let load = match it.next() {
                Some("save") => false,
                Some("load") => true,
                _ => return Err(format!("{verb} save|load ...")),
            };
            if verb == "state" {
                Ok(ControlCmd::State { load, slot: num(it.next(), 0)? as u32 })
            } else {
                let path = it.collect::<Vec<_>>().join(" ");
                if path.is_empty() {
                    return Err("statefile needs a path".into());
                }
                Ok(ControlCmd::StateFile { load, path })
            }
        }
        other => Err(format!("unknown command {other:?}")),
    }
}

/// Bind `addr` and serve connections on background threads. Requests arrive
/// on the returned receiver, which the emulator drains between frames.
pub(super) fn spawn(addr: &str) -> std::io::Result<Receiver<ControlRequest>> {
    let listener = TcpListener::bind(addr)?;
    let (tx, rx) = channel::<ControlRequest>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut out = match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let reader = BufReader::new(stream);
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    let mut replies = Vec::new();
                    for part in line.split(';').map(str::trim).filter(|p| !p.is_empty()) {
                        match parse(part) {
                            Err(e) => replies.push(format!("error {e}")),
                            Ok(cmd) => {
                                let (rtx, rrx) = channel();
                                if tx.send(ControlRequest { cmd, reply: rtx }).is_err() {
                                    replies.push("error emulator stopped".into());
                                    break;
                                }
                                replies.push(rrx.recv().unwrap_or_else(|_| "error no reply".into()));
                            }
                        }
                    }
                    if writeln!(out, "{}", replies.join("; ")).is_err() {
                        break;
                    }
                }
            });
        }
    });
    Ok(rx)
}

/// Emulator-side state for the channel.
pub(super) struct ControlState {
    pub rx: Receiver<ControlRequest>,
    /// (key, last guest frame the key stays down)
    pub holds: Vec<(String, u64)>,
    /// (delta per frame, last guest frame)
    pub wheel: Vec<(f32, u64)>,
    /// (guest frame to reach, reply)
    pub waiters: Vec<(u64, Sender<String>)>,
    /// Advance the guest only while a `wait` is pending.
    pub lockstep: bool,
    /// (position byte, last guest frame) for a resting finger.
    pub touch: Option<(u8, u64)>,
    /// (guest PC, hits left) whose registers are logged when reached.
    pub traces: Vec<(u32, u32)>,
    /// `state save N` slots, held in memory.
    pub states: std::collections::HashMap<u32, super::EmuState>,
}

impl ControlState {
    pub fn new(rx: Receiver<ControlRequest>, lockstep: bool) -> Self {
        ControlState { rx, holds: Vec::new(), wheel: Vec::new(), waiters: Vec::new(), lockstep, touch: None, traces: Vec::new(), states: Default::default() }
    }
}

/// Encode a 0RGB framebuffer as PNG (8-bit RGB, stored deflate blocks).
pub fn encode_png(pixels: &[u32], width: usize, height: usize) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn adler32(data: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in data {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    for row in pixels.chunks_exact(width).take(height) {
        raw.push(0);
        for &p in row {
            raw.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    let mut z = vec![0x78, 0x01];
    for (i, block) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        z.extend_from_slice(&(block.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        z.extend_from_slice(block);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands() {
        assert!(matches!(parse("press action 5"), Ok(ControlCmd::Press { frames: 5, .. })));
        assert!(matches!(parse("wheel -2"), Ok(ControlCmd::Wheel { frames: 1, .. })));
        assert!(matches!(parse("shot D:/x y.png"), Ok(ControlCmd::Shot { .. })));
        assert!(parse("press banana").is_err());
    }

    #[test]
    fn png_has_signature_and_iend() {
        let png = encode_png(&[0x00ff_0000; 4], 2, 2);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }
}
