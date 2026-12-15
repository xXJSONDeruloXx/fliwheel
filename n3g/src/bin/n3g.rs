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
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--insns" => {
                insns = num(&args[i + 1]);
                i += 1;
            }
            "--hist" => hist = true,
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
    let step = 10_000_000;
    let mut done = 0;
    while done < insns {
        let n = step.min(insns - done);
        m.run(n);
        done += n;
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
