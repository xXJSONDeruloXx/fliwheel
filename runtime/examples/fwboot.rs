//! Boot RetailOS headless and save screenshots: `fwboot DATA_DIR OUT_DIR [script]`.
//! The script is `;`-separated: `wait SECS`, `shot NAME`, `press BUTTON`, `turn STEPS`, `spin STEPS`.

use std::sync::atomic::Ordering;
use std::time::Duration;

use fliwheel_runtime::firmware::{self, FB_H, FB_W};
use ipod_machine::WheelEvent;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = std::path::PathBuf::from(&args[0]);
    let out = std::path::PathBuf::from(&args[1]);
    let script = args.get(2).cloned().unwrap_or_else(|| "wait 20; shot boot".into());
    std::fs::create_dir_all(&out).unwrap();
    let dir = firmware::dir(&data);
    let drive = firmware::prepare(&dir, |url| {
        let o = std::process::Command::new("curl").args(["-sSfL", url]).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(o.stdout) } else { Err(String::from_utf8_lossy(&o.stderr).into()) }
    })
    .expect("prepare");
    let booted = firmware::build(&drive).expect("build");
    println!("resumed: {}", booted.resumed);
    let link = firmware::Link::new();
    let l2 = link.clone();
    let t = std::thread::spawn(move || firmware::run(booted, &drive, l2));
    let t0 = std::time::Instant::now();
    for cmd in script.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (verb, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match verb {
            "wait" => std::thread::sleep(Duration::from_secs_f64(arg.parse().unwrap())),
            "shot" => {
                let (_, rgba) = link.frame_since(u64::MAX).unwrap();
                let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                std::fs::write(out.join(format!("{arg}.png")), ipod_machine::png::encode(&rgb, FB_W, FB_H)).unwrap();
                println!("{:6.1}s shot {arg} speed {}%", t0.elapsed().as_secs_f64(), link.speed.load(Ordering::Relaxed));
            }
            "press" => {
                let b = firmware::wheel_button(arg).expect("button");
                link.push(WheelEvent::Button(b, true));
                link.push(WheelEvent::Button(b, false));
            }
            // spin N: N wheel steps the way the app sends them (the finger lifts when idle).
            "spin" => link.turn(arg.parse::<f64>().unwrap() / 2.0),
            "turn" => {
                let n: i32 = arg.parse().unwrap();
                link.push(WheelEvent::Touch);
                for _ in 0..n.abs() {
                    link.push(WheelEvent::Step(n.signum() as i8));
                }
                link.push(WheelEvent::Release);
            }
            _ => panic!("unknown step {cmd}"),
        }
        if let Some(e) = link.error.lock().unwrap().as_ref() {
            println!("error: {e}");
            break;
        }
    }
    link.quit.store(true, Ordering::Relaxed);
    t.join().unwrap();
}
