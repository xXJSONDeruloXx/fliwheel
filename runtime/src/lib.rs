//! fliwheel-runtime: what every frontend shares.
//!
//! - [`db`]: the shipped game database (status per model, wheel mode, renderer options).
//! - [`config`]: the player's settings, kept as JSON in the data folder.
//! - [`library`]: finding game bundles and `.ipg` packages in the player's folders.
//! - [`server`]: runs one game at a time and serves the UI, frames, audio and input over
//!   HTTP and a WebSocket. The desktop and Android apps show its page in a webview; the
//!   LAN server shows the same page on a phone.

#[macro_use]
extern crate log;

pub mod config;
mod drive_games;
mod title_host;
pub mod db;
pub mod firmware;
mod ipod_usb;
pub mod ipg;
pub mod library;
pub mod nano3g;
pub mod server;
pub mod states;
pub mod unlocked;
pub mod update;
mod usbip;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
