//! Boot RetailOS headless and save screenshots: `fwboot DATA_DIR OUT_DIR [script]`.
//! FWBOOT_LIBRARY names a games folder to put on the drive before it boots; FWBOOT_NANO=1 runs
//! the nano 3G.
//! The script is `;`-separated: `wait SECS`, `shot NAME`, `press BUTTON`, `hold BUTTON SECS`,
//! `turn STEPS`, `spin STEPS`, `drag STEPS`, `lift`.

use std::sync::atomic::Ordering;
use std::time::Duration;

use fliwheel_runtime::firmware::{self, FB_H, FB_W};
use fliwheel_runtime::nano3g;
use ipod_machine::WheelEvent;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = std::path::PathBuf::from(&args[0]);
    let out = std::path::PathBuf::from(&args[1]);
    let script = args.get(2).cloned().unwrap_or_else(|| "wait 20; shot boot".into());
    std::fs::create_dir_all(&out).unwrap();
    let fetch = |url: &str| {
        let o = std::process::Command::new("curl").args(["-sSfL", url]).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(o.stdout) } else { Err(String::from_utf8_lossy(&o.stderr).into()) }
    };
    // FWBOOT_LIBRARY: a games folder to copy onto the drive first, as the app does with its library.
    let games = std::env::var_os("FWBOOT_LIBRARY")
        .map(|f| fliwheel_runtime::library::scan(&[std::path::PathBuf::from(f)]))
        .unwrap_or_default();
    // FWBOOT_KEEP: a folder to keep the games RetailOS decrypts in, as the app does.
    if let Some(dir) = std::env::var_os("FWBOOT_KEEP") {
        fliwheel_runtime::unlocked::keep_in(dir.into(), || println!("kept a decrypted game"));
    }
    // FWBOOT_NANO=1: the nano 3G (its decrypted OS in DATA_DIR/firmware-nano3g) instead of the 5.5G.
    let nano = std::env::var("FWBOOT_NANO").is_ok_and(|v| v == "1");
    let (w, h) = if nano { (nano3g::FB_W, nano3g::FB_H) } else { (FB_W, FB_H) };
    let link = firmware::Link::new();
    let l2 = link.clone();
    let t = if nano {
        let dir = nano3g::dir(&data);
        let (drive, osos) = nano3g::prepare(&dir, &[], fetch).expect("prepare");
        let booted = nano3g::build(&drive, osos, &games).expect("build");
        println!("resumed: {}", booted.resumed);
        std::thread::spawn(move || nano3g::run(booted, &drive, l2))
    } else {
        let dir = firmware::dir(&data);
        let drive = firmware::prepare(&dir, fetch).expect("prepare");
        let booted = firmware::build(&drive, &games).expect("build");
        println!("resumed: {}", booted.resumed);
        std::thread::spawn(move || firmware::run(booted, &drive, l2))
    };
    let t0 = std::time::Instant::now();
    for cmd in script.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (verb, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match verb {
            "wait" => std::thread::sleep(Duration::from_secs_f64(arg.parse().unwrap())),
            "shot" => {
                let (_, rgba) = link.frame_since(u64::MAX).unwrap();
                let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                std::fs::write(out.join(format!("{arg}.png")), ipod_machine::png::encode(&rgb, w, h)).unwrap();
                println!("{:6.1}s shot {arg} speed {}%", t0.elapsed().as_secs_f64(), link.speed.load(Ordering::Relaxed));
            }
            "press" => {
                let b = firmware::wheel_button(arg).expect("button");
                link.push(WheelEvent::Button(b, true));
                link.push(WheelEvent::Button(b, false));
            }
            // hold BUTTON SECS: press it and let go after SECS.
            "hold" => {
                let (name, secs) = arg.split_once(' ').expect("hold BUTTON SECS");
                let b = firmware::wheel_button(name).expect("button");
                link.push(WheelEvent::Button(b, true));
                std::thread::sleep(Duration::from_secs_f64(secs.parse().unwrap()));
                link.push(WheelEvent::Button(b, false));
            }
            // spin N: N wheel steps the way the app sends them (the finger lifts when idle).
            "spin" => link.turn(arg.parse::<f64>().unwrap() / 2.0),
            // drag N: N steps by a finger that rests on the wheel until `lift`, as the screen's
            // wheel sends them: a step every 25 ms, a brisk finger. All at once they would be a
            // flick RetailOS accelerates by a varying amount.
            "drag" => {
                let n: i32 = arg.parse().unwrap();
                for _ in 0..n.abs() {
                    link.turn_finger(n.signum() as f64 / 2.0, true);
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
            "lift" => link.lift(),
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
