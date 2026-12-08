//! Client for eapp's agent control channel.
//!
//! ```text
//! fliwheel-ctl [--addr 127.0.0.1:7777] COMMAND [ARGS...] [; COMMAND ...]
//! fliwheel-ctl press action 3 ; wait 30 ; shot out.png
//! ```
//!
//! With no command, reads commands from stdin, one per line. The address
//! defaults to FLIWHEEL_CONTROL or 127.0.0.1:7777.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut addr =
        std::env::var("FLIWHEEL_CONTROL").unwrap_or_else(|_| "127.0.0.1:7777".to_string());
    if args.first().map(String::as_str) == Some("--addr") && args.len() >= 2 {
        addr = args[1].clone();
        args.drain(..2);
    }
    let stream = match TcpStream::connect(&addr) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("fliwheel-ctl: cannot connect to {}: {}", addr, e);
            std::process::exit(2);
        }
    };
    let mut writer = stream.try_clone().expect("clone stream");
    let mut reader = BufReader::new(stream);
    let mut send = |line: &str| -> bool {
        if writeln!(writer, "{}", line).is_err() {
            return false;
        }
        let mut reply = String::new();
        if reader.read_line(&mut reply).unwrap_or(0) == 0 {
            return false;
        }
        print!("{}", reply);
        !reply.contains("error")
    };
    let ok = if args.is_empty() {
        let mut all = true;
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                all &= send(&line);
            }
        }
        all
    } else {
        send(&args.join(" "))
    };
    std::process::exit(if ok { 0 } else { 1 });
}
