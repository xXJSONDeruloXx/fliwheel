//! The ARMv5TE instructions the nano 3G (ARM926) builds use, run one at a
//! time on the vendored interpreter.

use armv4t_emu::{reg, Cpu, ExampleMem, Memory, Mode};

fn run(inst: u32, regs: &[(u8, u32)], setup: impl FnOnce(&mut ExampleMem)) -> (Cpu, ExampleMem) {
    let mut mem = ExampleMem::new_with_data(&inst.to_le_bytes());
    setup(&mut mem);
    let mut cpu = Cpu::new();
    cpu.reg_set(Mode::User, reg::CPSR, 0x10);
    cpu.reg_set(Mode::User, reg::PC, 0);
    for &(r, v) in regs {
        cpu.reg_set(Mode::User, r, v);
    }
    cpu.step(&mut mem);
    (cpu, mem)
}

fn r(cpu: &Cpu, n: u8) -> u32 {
    cpu.reg_get(Mode::User, n)
}

#[test]
fn smulxy_selects_halves() {
    // SMULBB r0, r1, r2: 5 * -2
    let (c, _) = run(0xE160_0281, &[(1, 0x0003_0005), (2, 0x0007_FFFE)], |_| {});
    assert_eq!(r(&c, 0) as i32, -10);
    // SMULTB r0, r1, r2: 3 * -2
    let (c, _) = run(0xE160_02A1, &[(1, 0x0003_0005), (2, 0x0007_FFFE)], |_| {});
    assert_eq!(r(&c, 0) as i32, -6);
    // SMULBT r0, r1, r2: 5 * 7
    let (c, _) = run(0xE160_02C1, &[(1, 0x0003_0005), (2, 0x0007_FFFE)], |_| {});
    assert_eq!(r(&c, 0) as i32, 35);
}

#[test]
fn smlaxy_accumulates() {
    // SMLABB r0, r1, r2, r3: 5 * -2 + 100
    let (c, _) = run(0xE100_3281, &[(1, 5), (2, 0xFFFE), (3, 100)], |_| {});
    assert_eq!(r(&c, 0) as i32, 90);
}

#[test]
fn smulwy_and_smlawy() {
    // SMULWB r0, r1, r2: (0x20000 * -0x8000) >> 16
    let (c, _) = run(0xE120_02A1, &[(1, 0x2_0000), (2, 0x8000)], |_| {});
    assert_eq!(r(&c, 0) as i32, -0x10000);
    // SMLAWT r0, r1, r2, r3: (0x10000 * 3) >> 16 + 7
    let (c, _) = run(0xE120_32C1, &[(1, 0x1_0000), (2, 0x0003_0000), (3, 7)], |_| {});
    assert_eq!(r(&c, 0), 10);
}

#[test]
fn smlalxy_64bit_accumulate() {
    // SMLALBB r4 (lo), r5 (hi), r1, r2: hi:lo += -2 * 3
    let (c, _) = run(0xE145_4281, &[(1, 0xFFFE), (2, 3), (4, 10), (5, 0)], |_| {});
    assert_eq!(r(&c, 4), 4);
    assert_eq!(r(&c, 5), 0);
}

#[test]
fn qadd_saturates() {
    // QADD r0, r1, r2
    let (c, _) = run(0xE102_0051, &[(1, 0x7FFF_FFFF), (2, 1)], |_| {});
    assert_eq!(r(&c, 0), 0x7FFF_FFFF);
    assert_ne!(r(&c, reg::CPSR) & (1 << 27), 0);
    let (c, _) = run(0xE102_0051, &[(1, 40), (2, 2)], |_| {});
    assert_eq!(r(&c, 0), 42);
    // QSUB r0, r1, r2: 40 - 2
    let (c, _) = run(0xE122_0051, &[(1, 40), (2, 2)], |_| {});
    assert_eq!(r(&c, 0), 38);
}

#[test]
fn clz_counts_leading_zeros() {
    let (c, _) = run(0xE16F_0F11, &[(1, 0x0001_0000)], |_| {});
    assert_eq!(r(&c, 0), 15);
    let (c, _) = run(0xE16F_0F11, &[(1, 0)], |_| {});
    assert_eq!(r(&c, 0), 32);
}

#[test]
fn ldrd_and_strd() {
    // LDRD r2, [r0, #8]
    let (c, _) = run(0xE1C0_20D8, &[(0, 0x100)], |m| {
        m.w32(0x108, 0x1111_1111);
        m.w32(0x10C, 0x2222_2222);
    });
    assert_eq!(r(&c, 2), 0x1111_1111);
    assert_eq!(r(&c, 3), 0x2222_2222);
    // STRD r2, [r0, #8]
    let (_, mut m) = run(0xE1C0_20F8, &[(0, 0x100), (2, 0xAAAA_0001), (3, 0xBBBB_0002)], |_| {});
    assert_eq!(m.r32(0x108), 0xAAAA_0001);
    assert_eq!(m.r32(0x10C), 0xBBBB_0002);
    // LDRD r2, [r0], #8 (post-index writes back)
    let (c, _) = run(0xE0C0_20D8, &[(0, 0x100)], |m| m.w32(0x100, 7));
    assert_eq!(r(&c, 2), 7);
    assert_eq!(r(&c, 0), 0x108);
}

#[test]
fn blx_register_links_and_switches() {
    let (c, _) = run(0xE12F_FF31, &[(1, 0x2001)], |_| {});
    assert_eq!(r(&c, reg::LR), 4);
    assert_eq!(r(&c, reg::PC), 0x2000);
    assert!(c.thumb_mode());
}

#[test]
fn ldr_pc_interworks() {
    // LDR pc, [r0]
    let (c, _) = run(0xE590_F000, &[(0, 0x100)], |m| m.w32(0x100, 0x3001));
    assert_eq!(r(&c, reg::PC), 0x3000);
    assert!(c.thumb_mode());
}
