//! Headless runner for the nano 3G machine: boot an `osos`, run, and report.
//!
//! n3g OSOS [--insns N] [--hist] [--floor] [--dump ADDR LEN FILE]...

use std::io::Write;

use armv4t_emu::{reg, Mode};
use n3g::Machine;

struct Log(log::LevelFilter);

impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= self.0
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("{:5} {}", r.level(), r.args());
        }
    }
    fn flush(&self) {}
}

fn num(s: &str) -> u64 {
    let s = s.replace('_', "");
    if let Some(h) = s.strip_prefix("0x") {
        u64::from_str_radix(h, 16).unwrap()
    } else {
        s.parse().unwrap()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let level = match std::env::var("N3G_LOG").as_deref() {
        Ok("debug") => log::LevelFilter::Debug,
        Ok("trace") => log::LevelFilter::Trace,
        Ok("warn") => log::LevelFilter::Warn,
        _ => log::LevelFilter::Info,
    };
    log::set_boxed_logger(Box::new(Log(level))).unwrap();
    log::set_max_level(level);

    let osos = std::fs::read(&args[1]).expect("osos");
    let mut m = Machine::new();
    m.boot_osos(&osos);
    let mut insns = 100_000_000u64;
    let mut hist = false;
    let mut floor = false;
    let mut dumps = Vec::new();
    let mut screen: Option<String> = None;
    // Scripted input: (emulated seconds, action).
    let mut script: Vec<(f64, String)> = Vec::new();
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--insns" => {
                insns = num(&args[i + 1]);
                i += 1;
            }
            "--hist" => hist = true,
            "--do" => {
                // "cw N" / "ccw N" become N single clicks half a second apart.
                let t: f64 = args[i + 1].parse().unwrap();
                let mut w = args[i + 2].split_whitespace();
                match (w.next(), w.next().and_then(|n| n.parse::<u32>().ok())) {
                    (Some(v @ ("cw" | "ccw")), Some(n)) => {
                        for k in 0..n {
                            script.push((t + k as f64 * 0.5, v.to_string()));
                        }
                    }
                    _ => script.push((t, args[i + 2].clone())),
                }
                i += 2;
            }
            "--watch" => {
                m.watch.push(num(&args[i + 1]) as u32);
                i += 1;
            }
            "--pmu" => {
                m.bus.i2c.pmu.reg[num(&args[i + 1]) as usize] = num(&args[i + 2]) as u8;
                i += 2;
            }
            "--io" => {
                m.bus.regs.insert(num(&args[i + 1]) as u32, num(&args[i + 2]) as u32);
                i += 2;
            }
            "--floor" => floor = true,
            "--blocks" => m.first_seen = Some(Default::default()),
            "--screen" => {
                screen = Some(args[i + 1].clone());
                i += 1;
            }
            "--disk" => {
                m.disk = Some(n3g::disk::Disk::open(&args[i + 1]).expect("disk image"));
                i += 1;
            }
            "--dump" => {
                dumps.push((num(&args[i + 1]) as u32, num(&args[i + 2]) as u32, args[i + 3].clone()));
                i += 3;
            }
            a => panic!("unknown argument {a}"),
        }
        i += 1;
    }
    m.sample = hist;
    let t = std::time::Instant::now();
    let step = 2_000_000;
    let mut done = 0;
    script.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut script = std::collections::VecDeque::from(script);
    let mut release_at: Option<f64> = None;
    while done < insns {
        let n = step.min(insns - done);
        m.run(n);
        done += n;
        let secs = m.bus.now() / 12e6;
        if release_at.is_some_and(|t| secs >= t) {
            release_at = None;
            let now = m.bus.now();
            m.bus.wheel.set_buttons(0, now);
        }
        while script.front().is_some_and(|(t, _)| secs >= *t) {
            let (_, a) = script.pop_front().unwrap();
            let now = m.bus.now();
            let mut w = a.split_whitespace();
            let verb = w.next().unwrap_or("");
            let arg = w.next().unwrap_or("");
            eprintln!("[{:.2}s] {}", secs, a);
            use n3g::wheel::*;
            match verb {
                "select" | "menu" | "play" | "left" | "right" => {
                    let b = match verb { "select" => SELECT, "menu" => MENU, "play" => PLAY, "left" => LEFT, _ => RIGHT };
                    m.bus.wheel.set_buttons(b, now);
                    release_at = Some(secs + 0.15);
                }
                "cw" => m.bus.wheel.turn(6, now),
                "ccw" => m.bus.wheel.turn(-6, now),
                "shot" => write_ppm(&mut m, arg),
                _ => eprintln!("unknown action {}", a),
            }
        }
        if m.bus.reset_requested {
            eprintln!("reset requested after {} insns", m.bus.insns);
            break;
        }
    }
    let el = t.elapsed().as_secs_f64();
    eprintln!(
        "{} insns in {:.2}s ({:.1} MIPS), pc {:08x} mode {:?} cpsr {:08x} wfi {}",
        m.bus.insns,
        el,
        m.bus.insns as f64 / el / 1e6,
        m.cpu.pc(),
        m.cpu.mode(),
        m.cpu.reg_get(m.cpu.mode(), reg::CPSR),
        m.bus.wfi
    );
    let md = m.cpu.mode();
    let regs: Vec<String> = (0..16).map(|r| format!("r{}={:08x}", r, m.cpu.reg_get(md, r as u8))).collect();
    eprintln!("{}", regs.join(" "));
    eprintln!("lr_svc={:08x} lr_irq={:08x} sp_svc={:08x} sp_irq={:08x}",
        m.cpu.reg_get(Mode::Supervisor, reg::LR), m.cpu.reg_get(Mode::Irq, reg::LR),
        m.cpu.reg_get(Mode::Supervisor, reg::SP), m.cpu.reg_get(Mode::Irq, reg::SP));
    if hist {
        let mut v: Vec<_> = m.pc_hist.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        for (pc, n) in v.iter().take(25) {
            eprintln!("  pc {:08x} {}", pc, n);
        }
    }
    if floor {
        for (a, t) in &m.bus.floor {
            eprintln!("  io {:08x} r{} w{} last {:08x} pc {:08x}", a, t.reads, t.writes, t.last_val, t.last_pc);
        }
    }
    if let Some(f) = &m.first_seen {
        let mut v: Vec<_> = f.iter().map(|(b, n)| (*n, *b << 6)).collect();
        v.sort();
        let lines: Vec<String> = v.iter().map(|(n, b)| format!("{} {:08x}", n, b)).collect();
        std::fs::write("blocks.txt", lines.join("\n")).unwrap();
    }
    eprintln!("lcd: display_on {} commands {} pixels {}", m.bus.lcd.display_on, m.bus.lcd.commands, m.bus.lcd.pixel_writes);
    let d = &m.bus.disp.reg;
    eprintln!("disp: control {:08x}", d[2]);
    eprintln!("  d0..f0: {:08x?}", &d[0xd0 / 4..0xf0 / 4]);
    eprintln!("  00..58: {:08x?}", &d[0..0x58 / 4]);
    for k in 0..5 {
        let b = (0x58 + k * 0x18) / 4;
        eprintln!("  slot {}: stride {:x} fmt {:08x} src {:08x} size {:08x} {:08x} pos {:08x}", k, d[b], d[b + 1], d[b + 2], d[b + 3], d[b + 4], d[b + 5]);
    }
    if let Some(p) = &screen {
        write_ppm(&mut m, p);
    }
    for (a, l, f) in dumps {
        let mut out = std::fs::File::create(&f).unwrap();
        let mut buf = Vec::with_capacity(l as usize);
        for o in (0..l).step_by(4) {
            buf.extend_from_slice(&m.bus.peek32(a + o).to_le_bytes());
        }
        out.write_all(&buf).unwrap();
    }
}

/// Write the LCD as a binary PPM.
fn write_ppm(m: &mut Machine, path: &str) {
    let (w, h) = (n3g::lcd::W, n3g::lcd::H);
    let mut out = format!("P6 {} {} 255 ", w, h).into_bytes();
    for p in &m.bus.screen() {
        let r = ((p >> 11) & 0x1f) as u8;
        let g = ((p >> 5) & 0x3f) as u8;
        let b = (p & 0x1f) as u8;
        out.extend_from_slice(&[(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]);
    }
    std::fs::write(path, out).unwrap();
}
