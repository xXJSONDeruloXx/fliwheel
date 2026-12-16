//! Retail OpenGLES model: a GL state machine and software rasteriser.
//!
//! Ported from siggifly/ipod-emulator `tools/ipod-machine/src/lib.rs`
//! (`upload_*`, `attr`, `project`, `draw_*`, `fill_triangle` and the
//! `Stub::Gl*` handlers), GPL-3.0-or-later. That implementation was built up
//! draw call by draw call against the real titles; the comments that explain
//! each measured rule are kept with the code they justify.
//!
//! fliwheel's older live-GL path infers which upload a draw uses; this model
//! follows the API instead: textures by name through `glBindTexture`, vertex
//! arrays through `glVertexAttribPointer`, and a projection from the game's own
//! matrix uniform. Select it with `FLIWHEEL_EAPP_GL_MODEL=retail|live`.

use std::collections::{HashMap, HashSet};

use crate::memory::Memory;

pub const FB_WIDTH: usize = 320;
pub const FB_HEIGHT: usize = 240;

/// Guest memory as the renderer sees it: unmapped reads are zero.
pub struct GuestMem<'a, M: Memory>(pub &'a mut M);

impl<'a, M: Memory> GuestMem<'a, M> {
    fn read8(&mut self, a: u32) -> u8 {
        self.0.r8(a).unwrap_or(0)
    }
    fn read16(&mut self, a: u32) -> u16 {
        self.0.r16(a).unwrap_or(0)
    }
    fn read32(&mut self, a: u32) -> u32 {
        self.0.r32(a).unwrap_or(0)
    }
    fn write32(&mut self, a: u32, v: u32) {
        let _ = self.0.w32(a, v);
    }
}

struct Vertex {
    x: f32,
    y: f32,
    u: f32,
    w: f32,
    rgb: [f32; 3],
    a: f32,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Texture {
    w: usize,
    h: usize,
    rgba: super::state::Shared<Vec<u8>>,
    /// A `GL_ALPHA` upload supplies coverage only: GL's texture environment
    /// leaves `Cv = Cp` for a one-component alpha texture.
    alpha_only: bool,
}

/// `FLIWHEEL_RETAIL_GL_DUMP=DIR`: write each uploaded texture to
/// `DIR/tex<name>_<w>x<h>.rgba` (raw RGBA) for inspection.
fn dump_texture(name: u32, w: usize, h: usize, rgba: &[u8]) {
    if let Some(dir) = std::env::var_os("FLIWHEEL_RETAIL_GL_DUMP") {
        let path = std::path::Path::new(&dir).join(format!("tex{}_{}x{}.rgba", name, w, h));
        let _ = std::fs::write(path, rgba);
    }
}

#[derive(Debug, Clone, Copy)]
#[derive(serde::Serialize, serde::Deserialize)]
struct VertexArray {
    ty: u32,
    size: usize,
    stride: usize,
    /// A guest address, or an offset into `buffer` when that is non-zero.
    ptr: u32,
    /// The array buffer bound when the pointer was set (0 = client memory).
    buffer: u32,
}

const GL_ARRAY_BUFFER: u32 = 0x8892;
const GL_ELEMENT_ARRAY_BUFFER: u32 = 0x8893;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatrixOp {
    Translate,
    Scale,
    Rotate,
    Mult,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct RetailGl {
    /// RGB, top row first.
    pub framebuffer: Vec<u8>,
    textures: HashMap<u32, Texture>,
    bound_texture: u32,
    bound_texture_u0: u32,
    bound_texture_u1: u32,
    active_texture_unit: u32,
    next_texture_name: u32,
    arrays: [Option<VertexArray>; 8],
    attr_enabled: [bool; 8],
    /// Buffer objects by name (Spore keeps its sprite quads in them).
    buffers: HashMap<u32, Vec<u8>>,
    next_buffer_name: u32,
    bound_array_buffer: u32,
    bound_element_buffer: u32,
    mvp: Option<[f32; 16]>,
    /// The game already works in top-left screen coordinates.
    pub proj_flips_y: bool,
    modulate: [f32; 4],
    clear_color: [f32; 4],
    pipeline: u32,
    /// The constant colour register at uniform location 4 is ignored by
    /// default; see `RetailGl::new`.
    pub no_modulate: bool,
    pub ignore_colour_key: bool,
    pub additive_pipes: HashSet<u32>,
    /// Each paletted texture's indices, for palette-only re-uploads.
    paletted_indices: HashMap<u32, (usize, usize, Vec<u8>)>,
    pub draws_this_frame: usize,
    pub frames_presented: u64,
    /// `FLIWHEEL_RETAIL_GL_TRACE`: log every draw to stderr.
    trace: bool,
}

impl RetailGl {
    /// Everything the model holds, for a save state.
    pub fn save(&self) -> Option<Vec<u8>> {
        bincode::serialize(self).ok()
    }

    /// A model [`RetailGl::save`] kept.
    pub fn load(b: &[u8]) -> Option<RetailGl> {
        bincode::deserialize(b).ok()
    }


    /// The model as `title` (a [`super::canonical_title`]) needs it.
    pub fn for_title(title: &str) -> RetailGl {
        let mut gl = RetailGl::new();
        // Cubis 2 tints its grey cube texture with the colour register (a
        // yellow, orange, pink or green cube is the same texture and a
        // different register), so the register must modulate there. LOST
        // and the Sims set the register to unrelated values, so the
        // default ignores it.
        if title == "99999" || title.starts_with("fp-cubis2_") {
            gl.no_modulate = false;
        }
        gl
    }

    pub fn new() -> RetailGl {
        RetailGl {
            framebuffer: vec![0; FB_WIDTH * FB_HEIGHT * 3],
            textures: HashMap::new(),
            bound_texture: 0,
            bound_texture_u0: 0,
            bound_texture_u1: 0,
            active_texture_unit: 0,
            next_texture_name: 0,
            arrays: [None; 8],
            attr_enabled: [false; 8],
            buffers: HashMap::new(),
            next_buffer_name: 0,
            bound_array_buffer: 0,
            bound_element_buffer: 0,
            mvp: None,
            proj_flips_y: false,
            modulate: [1.0; 4],
            clear_color: [0.0; 4],
            pipeline: 0,
            // Measured default (ipg-player): LOST sets the register to pure
            // green before almost every draw and Sims Bowling to a 3% grey in
            // its bowling scene; with it ignored both render in full, while
            // Tetris and Zuma are unchanged. What location 4 means is open.
            no_modulate: true,
            ignore_colour_key: false,
            // Built-in pipeline 17 adds its texture (times the colour
            // register) onto the frame: Peggle's peg glows and score sparks
            // are black-backed sprites that only brighten what is under them.
            additive_pipes: [17u32].iter().copied().collect(),
            paletted_indices: HashMap::new(),
            draws_this_frame: 0,
            frames_presented: 0,
            trace: std::env::var_os("FLIWHEEL_RETAIL_GL_TRACE").is_some(),
        }
    }

    /// Handle one OpenGLES import. `regs` are r0..r3 and `sp` the guest stack
    /// pointer at the call. Returns `None` for ordinals this model does not
    /// own, so the caller can answer them.
    pub fn call<M: Memory>(
        &mut self,
        mem: &mut GuestMem<M>,
        ordinal: u32,
        regs: [u32; 4],
        sp: u32,
    ) -> Option<u32> {
        if self.trace && !matches!(ordinal, 37 | 38) {
            eprintln!(
                "GLCALL {} {:#x} {:#x} {:#x} {:#x} sp0={:#x} sp1={:#x}",
                ordinal,
                regs[0],
                regs[1],
                regs[2],
                regs[3],
                mem.read32(sp),
                mem.read32(sp.wrapping_add(4))
            );
        }
        let ret = match ordinal {
            0 => {
                let unit = regs[0].wrapping_sub(0x84C0);
                if unit > 2 {
                    0x0500
                } else {
                    self.active_texture_unit = unit;
                    0
                }
            }
            // glBindBuffer(target, buffer).
            3 => {
                match regs[0] {
                    GL_ARRAY_BUFFER => self.bound_array_buffer = regs[1],
                    GL_ELEMENT_ARRAY_BUFFER => self.bound_element_buffer = regs[1],
                    _ => {}
                }
                0
            }
            // glBufferData(target, size, data, usage) and
            // glBufferSubData(target, offset, size, data).
            10 | 11 => {
                let name = match regs[0] {
                    GL_ARRAY_BUFFER => self.bound_array_buffer,
                    GL_ELEMENT_ARRAY_BUFFER => self.bound_element_buffer,
                    _ => 0,
                };
                let (offset, size, data) = if ordinal == 10 {
                    (0, regs[1] as usize, regs[2])
                } else {
                    (regs[1] as usize, regs[2] as usize, regs[3])
                };
                if name != 0 && size <= 16 << 20 {
                    let buf = self.buffers.entry(name).or_default();
                    if ordinal == 10 {
                        buf.clear();
                    }
                    if buf.len() < offset + size {
                        buf.resize(offset + size, 0);
                    }
                    if data != 0 {
                        for i in 0..size {
                            buf[offset + i] = mem.read8(data.wrapping_add(i as u32));
                        }
                    }
                }
                0
            }
            4 => {
                let tex = regs[1];
                self.bound_texture = tex;
                match self.active_texture_unit {
                    0 => self.bound_texture_u0 = tex,
                    1 => self.bound_texture_u1 = tex,
                    _ => {}
                }
                0
            }
            12 => {
                const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
                if regs[0] & GL_COLOR_BUFFER_BIT != 0 {
                    let px = [
                        (self.clear_color[0].clamp(0.0, 1.0) * 255.0) as u8,
                        (self.clear_color[1].clamp(0.0, 1.0) * 255.0) as u8,
                        (self.clear_color[2].clamp(0.0, 1.0) * 255.0) as u8,
                    ];
                    for chunk in self.framebuffer.chunks_exact_mut(3) {
                        chunk.copy_from_slice(&px);
                    }
                }
                0
            }
            13 => {
                for i in 0..4 {
                    self.clear_color[i] = f32::from_bits(regs[i]);
                }
                0
            }
            19 => {
                let w = regs[3] as usize;
                let h = mem.read32(sp) as usize;
                let data = mem.read32(sp.wrapping_add(12));
                if self.trace {
                    eprintln!(
                        "GLTRACE compressed level={} {}x{} border={} size={} data={:#x}",
                        regs[1] as i32,
                        w,
                        h,
                        mem.read32(sp.wrapping_add(4)),
                        mem.read32(sp.wrapping_add(8)),
                        data
                    );
                }
                let image_size = mem.read32(sp.wrapping_add(8));
                self.upload_paletted(mem, w, h, data, regs[2], image_size);
                0
            }
            21 => {
                let x = regs[3] as i64;
                let y = mem.read32(sp) as i64;
                let w = mem.read32(sp.wrapping_add(4)) as usize;
                let h = mem.read32(sp.wrapping_add(8)) as usize;
                self.copy_framebuffer_to_texture(x, y, w, h);
                0
            }
            35 | 101 | 153 | 160 | 164 | 168 => {
                if matches!(ordinal, 35 | 101) {
                    0
                } else {
                    1
                }
            }
            36 => {
                if let Some(e) = self.attr_enabled.get_mut(regs[0] as usize) {
                    *e = false;
                }
                0
            }
            37 => {
                self.draw_arrays(mem, regs[0], regs[1], regs[2]);
                0
            }
            38 => {
                self.draw_elements(mem, regs[0], regs[1], regs[2], regs[3]);
                0
            }
            40 => {
                if let Some(e) = self.attr_enabled.get_mut(regs[0] as usize) {
                    *e = true;
                }
                0
            }
            45 => {
                let (n, out) = (regs[0], regs[1]);
                for i in 0..n.min(256) {
                    self.next_texture_name += 1;
                    if out != 0 {
                        mem.write32(out + i * 4, self.next_texture_name);
                    }
                }
                0
            }
            // glGenBuffers(n, out).
            44 => {
                let (n, out) = (regs[0], regs[1]);
                for i in 0..n.min(256) {
                    self.next_buffer_name += 1;
                    if out != 0 {
                        mem.write32(out + i * 4, self.next_buffer_name);
                    }
                }
                0
            }
            53 => 0,
            84 => {
                if matches!(regs[1], 1 | 2 | 4 | 8) {
                    0
                } else {
                    0x0501
                }
            }
            99 => {
                let w = regs[3] as usize;
                let h = mem.read32(sp) as usize;
                let format = mem.read32(sp.wrapping_add(8));
                let ty = mem.read32(sp.wrapping_add(12));
                let data = mem.read32(sp.wrapping_add(16));
                self.upload_plain(mem, w, h, format, ty, data);
                0
            }
            105 => {
                let (x, y) = (regs[2] as usize, regs[3] as usize);
                let w = mem.read32(sp) as usize;
                let h = mem.read32(sp.wrapping_add(4)) as usize;
                let format = mem.read32(sp.wrapping_add(8));
                let ty = mem.read32(sp.wrapping_add(12));
                let data = mem.read32(sp.wrapping_add(16));
                self.upload_sub(mem, x, y, w, h, format, ty, data);
                0
            }
            120 | 148 => {
                let fixed = ordinal == 148;
                let (loc, count, ptr) = (regs[0] as i32, regs[1], regs[2]);
                if loc == 4 && ptr != 0 && count > 0 {
                    let mut v = [0f32; 4];
                    for (i, o) in v.iter_mut().enumerate() {
                        let w = mem.read32(ptr + i as u32 * 4);
                        *o = if fixed {
                            w as i32 as f32 / 65536.0
                        } else {
                            f32::from_bits(w)
                        };
                    }
                    self.modulate = v;
                }
                0
            }
            125 => {
                // glUniformMatrix4fv(location, count, transpose, value).
                let p = regs[3];
                if p != 0 {
                    let m5 = f32::from_bits(mem.read32(p + 5 * 4));
                    if m5 < 0.0 {
                        self.proj_flips_y = true;
                    }
                    // Location 0 is the MVP: every built-in vertex program
                    // computes `position = MVP * attribute0`.
                    if regs[0] == 0 {
                        let mut m = [0f32; 16];
                        for (i, o) in m.iter_mut().enumerate() {
                            *o = f32::from_bits(mem.read32(p + (i as u32) * 4));
                        }
                        self.mvp = Some(m);
                    }
                }
                0
            }
            137 => {
                let idx = regs[0] as usize;
                if idx < 8 {
                    self.arrays[idx] = Some(VertexArray {
                        size: regs[1] as usize,
                        ty: regs[2],
                        stride: mem.read32(sp) as usize,
                        ptr: mem.read32(sp.wrapping_add(4)),
                        buffer: self.bound_array_buffer,
                    });
                }
                0
            }
            147 => {
                if regs[0] as i32 == 4 {
                    let fx = |w: u32| w as i32 as f32 / 65536.0;
                    self.modulate = [fx(regs[1]), fx(regs[2]), fx(regs[3]), fx(mem.read32(sp))];
                }
                0
            }
            149 => {
                let (loc, p) = (regs[0], regs[3]);
                if p != 0 && loc == 0 {
                    let mut m = [0f32; 16];
                    for (i, o) in m.iter_mut().enumerate() {
                        *o = mem.read32(p + (i as u32) * 4) as i32 as f32 / 65536.0;
                    }
                    if m[5] < 0.0 {
                        self.proj_flips_y = true;
                    }
                    self.mvp = Some(m);
                }
                0
            }
            152 => {
                // Start the render server; the out-parameters are 1 and 2 and
                // 0 would mean "the renderer failed to start".
                for (r, p) in [(1u32, regs[1]), (2u32, regs[2])] {
                    if p != 0 {
                        mem.write32(p, r);
                    }
                }
                1
            }
            157 => {
                self.frames_presented += 1;
                0
            }
            158 => 0x3000,
            159 => {
                self.pipeline = regs[0];
                1
            }
            165 | 166 => {
                let m = regs[0];
                if m != 0 {
                    let one = if ordinal == 166 {
                        0x1_0000
                    } else {
                        1.0f32.to_bits()
                    };
                    for i in 0..16u32 {
                        mem.write32(m + i * 4, if i % 5 == 0 { one } else { 0 });
                    }
                }
                0
            }
            167 => {
                let m = regs[0];
                let f = f32::from_bits;
                let (l, r, b) = (f(regs[1]), f(regs[2]), f(regs[3]));
                let t = f(mem.read32(sp));
                let zn = f(mem.read32(sp + 4));
                let zf = f(mem.read32(sp + 8));
                if m != 0 && r != l && t != b && zf != zn {
                    let mut o = [0f32; 16];
                    o[0] = 2.0 / (r - l);
                    o[5] = 2.0 / (t - b);
                    o[10] = -2.0 / (zf - zn);
                    o[12] = -(r + l) / (r - l);
                    o[13] = -(t + b) / (t - b);
                    o[14] = -(zf + zn) / (zf - zn);
                    o[15] = 1.0;
                    for (i, v) in o.iter().enumerate() {
                        mem.write32(m + (i as u32) * 4, v.to_bits());
                    }
                    if o[5] < 0.0 {
                        self.proj_flips_y = true;
                    }
                }
                0
            }
            169 | 171 | 173 | 175 => {
                let op = match ordinal {
                    169 => MatrixOp::Translate,
                    171 => MatrixOp::Scale,
                    173 => MatrixOp::Rotate,
                    _ => MatrixOp::Mult,
                };
                self.matrix_op(mem, op, regs, sp);
                0
            }
            _ => {
                if self.trace {
                    eprintln!("GLUNH {} {:#x} {:#x} {:#x} {:#x}", ordinal, regs[0], regs[1], regs[2], regs[3]);
                }
                return None;
            }
        };
        Some(ret)
    }

    fn matrix_op<M: Memory>(
        &mut self,
        mem: &mut GuestMem<M>,
        op: MatrixOp,
        regs: [u32; 4],
        sp: u32,
    ) {
        let rd = |m: &mut GuestMem<M>, base: u32| -> [f32; 16] {
            let mut v = [0f32; 16];
            for (i, o) in v.iter_mut().enumerate() {
                *o = f32::from_bits(m.read32(base + (i as u32) * 4));
            }
            v
        };
        // Column-major: element (row r, col c) is v[c * 4 + r].
        let mul = |a: &[f32; 16], b: &[f32; 16]| {
            let mut o = [0f32; 16];
            for c in 0..4 {
                for r in 0..4 {
                    o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
                }
            }
            o
        };
        let dst = regs[0];
        if dst == 0 {
            return;
        }
        let out = if op == MatrixOp::Mult {
            let (pa, pb) = (regs[1], regs[2]);
            if pa == 0 || pb == 0 {
                None
            } else {
                let (a, b) = (rd(mem, pa), rd(mem, pb));
                Some(mul(&a, &b))
            }
        } else {
            let m = rd(mem, dst);
            let f = |r: usize| f32::from_bits(regs[r]);
            let mut t = [0f32; 16];
            t[0] = 1.0;
            t[5] = 1.0;
            t[10] = 1.0;
            t[15] = 1.0;
            match op {
                MatrixOp::Translate => {
                    t[12] = f(1);
                    t[13] = f(2);
                    t[14] = f(3);
                }
                MatrixOp::Scale => {
                    t[0] = f(1);
                    t[5] = f(2);
                    t[10] = f(3);
                }
                MatrixOp::Rotate => {
                    let a = f(1).to_radians();
                    let (mut x, mut y) = (f(2), f(3));
                    let mut z = f32::from_bits(mem.read32(sp));
                    let len = (x * x + y * y + z * z).sqrt();
                    if len > 0.0 {
                        x /= len;
                        y /= len;
                        z /= len;
                    }
                    let (s, c) = (a.sin(), a.cos());
                    let ic = 1.0 - c;
                    t[0] = x * x * ic + c;
                    t[1] = y * x * ic + z * s;
                    t[2] = x * z * ic - y * s;
                    t[4] = x * y * ic - z * s;
                    t[5] = y * y * ic + c;
                    t[6] = y * z * ic + x * s;
                    t[8] = x * z * ic + y * s;
                    t[9] = y * z * ic - x * s;
                    t[10] = z * z * ic + c;
                }
                MatrixOp::Mult => unreachable!(),
            }
            Some(mul(&m, &t))
        };
        if let Some(o) = out {
            for (i, x) in o.iter().enumerate() {
                mem.write32(dst + (i as u32) * 4, x.to_bits());
            }
        }
    }

    /// Decode a `GL_PALETTE8_*_OES` image for the bound texture. The palette
    /// entry size sets both the colour decode and where the indices start.
    fn upload_paletted<M: Memory>(
        &mut self,
        mem: &mut GuestMem<M>,
        w: usize,
        h: usize,
        data: u32,
        ifmt: u32,
        image_size: u32,
    ) {
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return;
        }
        let entry = match ifmt {
            0x8b95 | 0x8b90 => 3,
            0x8b97 | 0x8b98 | 0x8b99 | 0x8b92 | 0x8b93 | 0x8b94 => 2,
            _ => 4,
        };
        // PALETTE4 formats carry 16 entries and pack two 4-bit indices per
        // byte, the first texel in the high nibble (OES_compressed_paletted_texture).
        let four_bit = (0x8b90..=0x8b94).contains(&ifmt);
        let entries = if four_bit { 16 } else { 256 };
        if super::env_os("FLIWHEEL_RETAIL_GL_TRACE").is_some() {
            eprintln!("GLTRACE paletted tex={} {}x{} ifmt={:#06x}", self.bound_texture, w, h, ifmt);
        }
        let palette: Vec<[u8; 4]> = (0..entries)
            .map(|i| {
                let a = data + (i * entry) as u32;
                match (entry, ifmt) {
                    (3, _) => [mem.read8(a), mem.read8(a + 1), mem.read8(a + 2), 0xff],
                    (2, 0x8b97) | (2, 0x8b92) => {
                        let v = mem.read16(a);
                        let (r, g, b) = ((v >> 11) & 0x1f, (v >> 5) & 0x3f, v & 0x1f);
                        [
                            ((r * 255 + 15) / 31) as u8,
                            ((g * 255 + 31) / 63) as u8,
                            ((b * 255 + 15) / 31) as u8,
                            0xff,
                        ]
                    }
                    (2, 0x8b98) | (2, 0x8b93) => {
                        let v = mem.read16(a);
                        let n = |x: u16| ((x * 255 + 7) / 15) as u8;
                        [
                            n((v >> 12) & 0xf),
                            n((v >> 8) & 0xf),
                            n((v >> 4) & 0xf),
                            n(v & 0xf),
                        ]
                    }
                    (2, _) => {
                        let v = mem.read16(a);
                        let (r, g, b) = ((v >> 11) & 0x1f, (v >> 6) & 0x1f, (v >> 1) & 0x1f);
                        let n = |x: u16| ((x * 255 + 15) / 31) as u8;
                        [n(r), n(g), n(b), if v & 1 != 0 { 0xff } else { 0 }]
                    }
                    _ => [
                        mem.read8(a),
                        mem.read8(a + 1),
                        mem.read8(a + 2),
                        mem.read8(a + 3),
                    ],
                }
            })
            .collect();
        let base = data + (entries * entry) as u32;
        // An upload whose size is the palette alone replaces only the
        // palette and keeps the texture's indices: Sonic animates its water
        // and scenery this way every frame.
        let palette_only = image_size as usize == entries * entry;
        let indices: Vec<u8> = match self.paletted_indices.get(&self.bound_texture) {
            Some((pw, ph, idx)) if palette_only && *pw == w && *ph == h => idx.clone(),
            _ => (0..w * h)
                .map(|i| {
                    if four_bit {
                        let byte = mem.read8(base + (i / 2) as u32);
                        if i % 2 == 0 {
                            byte >> 4
                        } else {
                            byte & 0xf
                        }
                    } else {
                        mem.read8(base + i as u32)
                    }
                })
                .collect(),
        };
        let mut rgba = Vec::with_capacity(w * h * 4);
        for &index in &indices {
            rgba.extend_from_slice(&palette[index as usize]);
        }
        self.paletted_indices.insert(self.bound_texture, (w, h, indices));
        dump_texture(self.bound_texture, w, h, &rgba);
        self.textures.insert(
            self.bound_texture,
            Texture {
                w,
                h,
                rgba: super::state::Shared::new(rgba),
                alpha_only: false,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_sub<M: Memory>(
        &mut self,
        mem: &mut GuestMem<M>,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        format: u32,
        ty: u32,
        data: u32,
    ) {
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return;
        }
        let name = self.bound_texture;
        let Some(dst) = self.textures.get(&name).map(|t| (t.w, t.h)) else {
            return;
        };
        const SCRATCH: u32 = u32::MAX;
        self.bound_texture = SCRATCH;
        self.upload_plain(mem, w, h, format, ty, data);
        let patch = self.textures.remove(&SCRATCH);
        self.bound_texture = name;
        let Some(patch) = patch else { return };
        let (dw, dh) = dst;
        if let Some(t) = self.textures.get_mut(&name) {
            for row in 0..h.min(dh.saturating_sub(y)) {
                for col in 0..w.min(dw.saturating_sub(x)) {
                    let si = (row * w + col) * 4;
                    let di = ((y + row) * dw + (x + col)) * 4;
                    t.rgba[di..di + 4].copy_from_slice(&patch.rgba[si..si + 4]);
                }
            }
        }
    }

    /// `glCopyTexImage2D`: GL's origin is bottom-left, so rows are taken
    /// bottom-up to match the flip the rasteriser applies when sampling.
    fn copy_framebuffer_to_texture(&mut self, x: i64, y: i64, w: usize, h: usize) {
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return;
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            let sy = FB_HEIGHT as i64 - 1 - (y + row as i64);
            for col in 0..w {
                let sx = x + col as i64;
                if sx < 0 || sy < 0 || sx >= FB_WIDTH as i64 || sy >= FB_HEIGHT as i64 {
                    rgba.extend_from_slice(&[0, 0, 0, 0xff]);
                    continue;
                }
                let o = ((sy as usize) * FB_WIDTH + sx as usize) * 3;
                rgba.extend_from_slice(&[
                    self.framebuffer[o],
                    self.framebuffer[o + 1],
                    self.framebuffer[o + 2],
                    0xff,
                ]);
            }
        }
        self.textures.insert(
            self.bound_texture,
            Texture {
                w,
                h,
                rgba: super::state::Shared::new(rgba),
                alpha_only: false,
            },
        );
    }

    fn upload_plain<M: Memory>(
        &mut self,
        mem: &mut GuestMem<M>,
        w: usize,
        h: usize,
        format: u32,
        ty: u32,
        data: u32,
    ) {
        const GL_ALPHA: u32 = 0x1906;
        const GL_LUMINANCE: u32 = 0x1909;
        const GL_LUMINANCE_ALPHA: u32 = 0x190a;
        const GL_RGB: u32 = 0x1907;
        const GL_RGBA: u32 = 0x1908;
        const GL_UNSIGNED_BYTE: u32 = 0x1401;
        const GL_UNSIGNED_SHORT_4_4_4_4: u32 = 0x8033;
        const GL_UNSIGNED_SHORT_5_5_5_1: u32 = 0x8034;
        const GL_UNSIGNED_SHORT_5_6_5: u32 = 0x8363;
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return;
        }
        if self.trace {
            eprintln!(
                "GLTRACE upload tex={} {}x{} format={:#06x} type={:#06x} data={:#x}",
                self.bound_texture, w, h, format, ty, data
            );
        }
        // A null pointer allocates the texture for later glTexSubImage2D
        // calls (musika builds its font and panels this way).
        if data == 0 {
            let rgba = vec![0; w * h * 4];
            self.textures.insert(
                self.bound_texture,
                Texture {
                    w,
                    h,
                    rgba: super::state::Shared::new(rgba),
                    alpha_only: format == GL_ALPHA,
                },
            );
            return;
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        match (format, ty) {
            (GL_RGB, GL_UNSIGNED_BYTE) => {
                for i in 0..w * h {
                    let a = data + (i * 3) as u32;
                    rgba.extend_from_slice(&[
                        mem.read8(a),
                        mem.read8(a + 1),
                        mem.read8(a + 2),
                        0xff,
                    ]);
                }
            }
            (GL_RGBA, GL_UNSIGNED_BYTE) => {
                for i in 0..w * h {
                    let a = data + (i * 4) as u32;
                    rgba.extend_from_slice(&[
                        mem.read8(a),
                        mem.read8(a + 1),
                        mem.read8(a + 2),
                        mem.read8(a + 3),
                    ]);
                }
            }
            (GL_LUMINANCE_ALPHA, GL_UNSIGNED_BYTE) => {
                for i in 0..w * h {
                    let a = data + (i * 2) as u32;
                    let (l, al) = (mem.read8(a), mem.read8(a + 1));
                    rgba.extend_from_slice(&[l, l, l, al]);
                }
            }
            (GL_LUMINANCE, GL_UNSIGNED_BYTE) => {
                for i in 0..w * h {
                    let l = mem.read8(data + i as u32);
                    rgba.extend_from_slice(&[l, l, l, 0xff]);
                }
            }
            (GL_ALPHA, GL_UNSIGNED_BYTE) => {
                for i in 0..w * h {
                    let a = mem.read8(data + i as u32);
                    rgba.extend_from_slice(&[0, 0, 0, a]);
                }
            }
            (_, GL_UNSIGNED_SHORT_5_6_5) => {
                for i in 0..w * h {
                    let p = mem.read16(data + (i * 2) as u32) as u32;
                    let (r, g, b) = ((p >> 11) & 0x1f, (p >> 5) & 0x3f, p & 0x1f);
                    rgba.extend_from_slice(&[
                        ((r * 255 + 15) / 31) as u8,
                        ((g * 255 + 31) / 63) as u8,
                        ((b * 255 + 15) / 31) as u8,
                        0xff,
                    ]);
                }
            }
            (_, GL_UNSIGNED_SHORT_5_5_5_1) => {
                for i in 0..w * h {
                    let p = mem.read16(data + (i * 2) as u32) as u32;
                    let (r, g, b, a) = ((p >> 11) & 0x1f, (p >> 6) & 0x1f, (p >> 1) & 0x1f, p & 1);
                    rgba.extend_from_slice(&[
                        ((r * 255 + 15) / 31) as u8,
                        ((g * 255 + 15) / 31) as u8,
                        ((b * 255 + 15) / 31) as u8,
                        if a == 1 { 0xff } else { 0 },
                    ]);
                }
            }
            (_, GL_UNSIGNED_SHORT_4_4_4_4) => {
                for i in 0..w * h {
                    let p = mem.read16(data + (i * 2) as u32) as u32;
                    let (r, g, b, a) = ((p >> 12) & 0xf, (p >> 8) & 0xf, (p >> 4) & 0xf, p & 0xf);
                    rgba.extend_from_slice(&[
                        (r * 17) as u8,
                        (g * 17) as u8,
                        (b * 17) as u8,
                        (a * 17) as u8,
                    ]);
                }
            }
            _ => {
                if self.trace {
                    eprintln!(
                        "GLTRACE upload unhandled {}x{} format={:#06x} type={:#06x}",
                        w, h, format, ty
                    );
                }
                debug!(target: "EAPP_GL", "retail texImage2D {}x{} unhandled format={:#06x} type={:#06x}", w, h, format, ty);
                return;
            }
        }
        let alpha_only = format == GL_ALPHA;
        dump_texture(self.bound_texture, w, h, &rgba);
        self.textures.insert(
            self.bound_texture,
            Texture {
                w,
                h,
                rgba: super::state::Shared::new(rgba),
                alpha_only,
            },
        );
    }

    /// One attribute component, in pixels. A stride of 0 means tightly packed.
    fn attr<M: Memory>(
        &self,
        mem: &mut GuestMem<M>,
        index: usize,
        vertex: u32,
        comp: usize,
    ) -> f32 {
        if !self.attr_enabled[index] {
            return 0.0;
        }
        let Some(a) = self.arrays[index].as_ref() else {
            return 0.0;
        };
        if comp >= a.size {
            return 0.0;
        }
        const GL_BYTE: u32 = 0x1400;
        const GL_UNSIGNED_BYTE: u32 = 0x1401;
        const GL_SHORT: u32 = 0x1402;
        const GL_UNSIGNED_SHORT: u32 = 0x1403;
        const GL_FLOAT: u32 = 0x1406;
        let width = match a.ty {
            GL_BYTE | GL_UNSIGNED_BYTE => 1,
            GL_SHORT | GL_UNSIGNED_SHORT => 2,
            _ => 4,
        };
        let stride = if a.stride == 0 {
            a.size * width
        } else {
            a.stride
        };
        let addr = a.ptr + vertex * stride as u32 + (comp * width) as u32;
        if a.buffer != 0 {
            let Some(buf) = self.buffers.get(&a.buffer) else { return 0.0 };
            let at = addr as usize;
            let Some(b) = buf.get(at..at + width) else { return 0.0 };
            return match a.ty {
                GL_BYTE => b[0] as i8 as f32,
                GL_UNSIGNED_BYTE => b[0] as f32,
                GL_SHORT => i16::from_le_bytes([b[0], b[1]]) as f32,
                GL_UNSIGNED_SHORT => u16::from_le_bytes([b[0], b[1]]) as f32,
                GL_FLOAT => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                _ => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 65536.0,
            };
        }
        match a.ty {
            GL_BYTE => mem.read8(addr) as i8 as f32,
            GL_UNSIGNED_BYTE => mem.read8(addr) as f32,
            GL_SHORT => mem.read16(addr) as i16 as f32,
            GL_UNSIGNED_SHORT => mem.read16(addr) as f32,
            GL_FLOAT => f32::from_bits(mem.read32(addr)),
            _ => mem.read32(addr) as i32 as f32 / 65536.0,
        }
    }

    fn transforming(&self) -> bool {
        const IDENTITY: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        self.mvp.is_some_and(|m| m != IDENTITY)
    }

    /// Transform by the MVP and the viewport. An identity MVP means the game
    /// supplies screen coordinates already.
    fn project(&self, x: f32, y: f32, z: f32, w: f32) -> (f32, f32) {
        let Some(m) = self.mvp else { return (x, y) };
        if !self.transforming() {
            return (x, y);
        }
        let v = [x, y, z, w];
        let mut o = [0f32; 4];
        for (r, out) in o.iter_mut().enumerate() {
            *out = (0..4).map(|c| m[c * 4 + r] * v[c]).sum();
        }
        let iw = if o[3].abs() > 1e-6 { 1.0 / o[3] } else { 1.0 };
        (
            (o[0] * iw + 1.0) * 0.5 * FB_WIDTH as f32,
            (o[1] * iw + 1.0) * 0.5 * FB_HEIGHT as f32,
        )
    }

    fn has_attr(&self, index: usize) -> bool {
        self.arrays[index].is_some() && self.attr_enabled[index]
    }

    fn draw_arrays<M: Memory>(&mut self, mem: &mut GuestMem<M>, mode: u32, first: u32, count: u32) {
        if !(3..=4096).contains(&count) {
            return;
        }
        let idx: Vec<u32> = (0..count).map(|i| first + i).collect();
        self.draw_indexed(mem, mode, &idx);
    }

    fn draw_elements<M: Memory>(
        &mut self,
        mem: &mut GuestMem<M>,
        mode: u32,
        count: u32,
        ty: u32,
        ptr: u32,
    ) {
        const GL_UNSIGNED_BYTE: u32 = 0x1401;
        const GL_UNSIGNED_INT: u32 = 0x1405;
        if self.bound_element_buffer != 0 {
            // Indices come from the bound element buffer; `ptr` is an offset.
            if !(3..=65536).contains(&count) {
                return;
            }
            let Some(buf) = self.buffers.get(&self.bound_element_buffer) else { return };
            let width = match ty {
                GL_UNSIGNED_BYTE => 1,
                GL_UNSIGNED_INT => 4,
                _ => 2,
            };
            let idx: Vec<u32> = (0..count as usize)
                .map_while(|i| {
                    let at = ptr as usize + i * width;
                    let b = buf.get(at..at + width)?;
                    Some(match width {
                        1 => b[0] as u32,
                        4 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                        _ => u16::from_le_bytes([b[0], b[1]]) as u32,
                    })
                })
                .collect();
            self.draw_indexed(mem, mode, &idx);
            return;
        }
        if !(3..=65536).contains(&count) || ptr == 0 {
            return;
        }
        let idx: Vec<u32> = (0..count)
            .map(|i| match ty {
                GL_UNSIGNED_BYTE => mem.read8(ptr + i) as u32,
                GL_UNSIGNED_INT => mem.read32(ptr + i * 4),
                _ => mem.read16(ptr + i * 2) as u32,
            })
            .collect();
        self.draw_indexed(mem, mode, &idx);
    }

    fn draw_indexed<M: Memory>(&mut self, mem: &mut GuestMem<M>, mode: u32, idx: &[u32]) {
        let count = idx.len();
        if count < 3 {
            return;
        }
        // Attribute 1 is (u,v) when size=2 and a colour when size=4.
        let attr1_is_colour = matches!(self.arrays[1], Some(a) if a.size == 4);
        // The texture-only pipelines read no colour attribute: Peggle leaves
        // a dark-blue colour array enabled from its background gradient, and
        // honouring it tinted every sprite drawn after.
        // Pipeline 10 (texture times the colour register) is one of them:
        // Spore leaves a colour array with zero alpha enabled, and honouring
        // it hid its green "Tutorial" banner. So is 25: Lode Runner draws its
        // levels with it while the battery icon's fill colour array is still
        // enabled, which tinted every level red (battery empty) or green.
        let has_colour = self.has_attr(2)
            && !matches!(self.pipeline, 8 | 10 | 13 | 14 | 16 | 17 | 18 | 21 | 25 | 39);
        // A four-component colour array carries alpha (iQuiz fades its
        // "Time's Up!" label in and out this way).
        let colour_alpha = matches!(self.arrays[2], Some(a) if a.size >= 4);
        let pos_size = self.arrays[0].map_or(4, |a| a.size);
        let v: Vec<Vertex> = idx
            .iter()
            .map(|&n| {
                let (rgb, a) = if attr1_is_colour {
                    (
                        [
                            self.attr(mem, 1, n, 0),
                            self.attr(mem, 1, n, 1),
                            self.attr(mem, 1, n, 2),
                        ],
                        self.attr(mem, 1, n, 3),
                    )
                } else if has_colour {
                    (
                        [
                            self.attr(mem, 2, n, 0),
                            self.attr(mem, 2, n, 1),
                            self.attr(mem, 2, n, 2),
                        ],
                        if colour_alpha {
                            self.attr(mem, 2, n, 3)
                        } else {
                            1.0
                        },
                    )
                } else {
                    ([1.0, 1.0, 1.0], 1.0)
                };
                let (ax, ay, az) = (
                    self.attr(mem, 0, n, 0),
                    self.attr(mem, 0, n, 1),
                    self.attr(mem, 0, n, 2),
                );
                let aw = if pos_size >= 4 {
                    self.attr(mem, 0, n, 3)
                } else {
                    1.0
                };
                let (vx, vy) = self.project(ax, ay, az, aw);
                Vertex {
                    x: vx,
                    y: vy,
                    u: self.attr(mem, 1, n, 0),
                    w: self.attr(mem, 1, n, 1),
                    rgb,
                    a,
                }
            })
            .collect();
        // Built-in pipeline 1 fills with the colour register and samples no
        // texture: Tamagotchi paints its sky bands with it while a texture
        // and a meaningless texcoord are still bound.
        let textured = self.pipeline != 1
            && self.has_attr(1)
            && !attr1_is_colour
            && self.textures.contains_key(&self.bound_texture_u0);

        // Mode 7 is Apple's quad list: independent groups of four.
        const GL_TRIANGLE_STRIP: u32 = 5;
        const QUAD_LIST: u32 = 7;
        let n = count;
        let tris: Vec<[usize; 3]> = if mode == GL_TRIANGLE_STRIP {
            (0..n - 2).map(|i| [i, i + 1, i + 2]).collect()
        } else if mode == QUAD_LIST && n >= 4 && n % 4 == 0 {
            (0..n / 4)
                .flat_map(|q| {
                    let b = q * 4;
                    [[b, b + 1, b + 2], [b, b + 2, b + 3]]
                })
                .collect()
        } else if mode == 4 {
            // GL_TRIANGLES
            (0..n / 3).map(|t| [t * 3, t * 3 + 1, t * 3 + 2]).collect()
        } else {
            (1..n - 1).map(|i| [0, i, i + 1]).collect()
        };
        // A 1:1 blit samples the nearest texel; scaled draws filter bilinearly.
        let one_to_one = textured && {
            let ext = |f: fn(&Vertex) -> f32| {
                let (lo, hi) = v
                    .iter()
                    .map(f)
                    .fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
                hi - lo
            };
            let (pw, ph) = (ext(|p| p.x), ext(|p| p.y));
            let (uw, vh) = (ext(|p| p.u), ext(|p| p.w));
            pw > 0.5 && ph > 0.5 && (uw / pw - 1.0).abs() < 0.02 && (vh / ph - 1.0).abs() < 0.02
        };
        if self.trace {
            let (lo_x, hi_x) = v
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
            let (lo_y, hi_y) = v
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
            let tex = self
                .textures
                .get(&self.bound_texture_u0)
                .map(|t| (t.w, t.h, t.alpha_only));
            eprintln!(
                "GLTRACEA a0={:?} a1={:?} a2={:?} en={:?} mvp={:?}",
                self.arrays[0], self.arrays[1], self.arrays[2], self.attr_enabled, self.mvp
            );
            eprintln!(
                "GLTRACE f={} d={} mode={} n={} box=({:.0},{:.0})-({:.0},{:.0}) tex={}:{:?} attr1col={} col2={} rgb0={:?} a0={:.2} reg={:?} pipe={} uv0=({:.1},{:.1}) u0={} u1={} known={:?}",
                self.frames_presented,
                self.draws_this_frame,
                mode,
                count,
                lo_x,
                lo_y,
                hi_x,
                hi_y,
                if textured { self.bound_texture_u0 as i64 } else { -1 },
                tex,
                attr1_is_colour,
                has_colour,
                v[0].rgb,
                v[0].a,
                self.modulate,
                self.pipeline,
                v[0].u,
                v[0].w,
                self.bound_texture_u0,
                self.bound_texture_u1,
                {
                    let mut k: Vec<_> = self.textures.keys().copied().collect();
                    k.sort();
                    k
                }
            );
        }
        if self.trace && std::env::var_os("FLIWHEEL_RETAIL_GL_TRACE_VERTS").is_some() {
            for p in &v {
                eprintln!("  v x={:.3} y={:.3} u={:.3} v={:.3}", p.x, p.y, p.u, p.w);
            }
            eprintln!("  one_to_one={one_to_one}");
        }
        for t in tris {
            self.fill_triangle(&v[t[0]], &v[t[1]], &v[t[2]], textured, one_to_one);
        }
        self.draws_this_frame += 1;
    }

    fn fill_triangle(
        &mut self,
        a: &Vertex,
        b: &Vertex,
        c: &Vertex,
        textured: bool,
        one_to_one: bool,
    ) {
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area.abs() < 1e-6 {
            return;
        }
        let min_x = a.x.min(b.x).min(c.x).floor().max(0.0) as usize;
        let max_x = (a.x.max(b.x).max(c.x).ceil()).min(FB_WIDTH as f32 - 1.0);
        let min_y = a.y.min(b.y).min(c.y).floor().max(0.0) as usize;
        let max_y = (a.y.max(b.y).max(c.y).ceil()).min(FB_HEIGHT as f32 - 1.0);
        if max_x < 0.0 || max_y < 0.0 {
            return;
        }
        let colour_array = self.attr_enabled[2] && self.arrays[2].is_some();
        let flip = !(self.proj_flips_y && !self.transforming());
        // The texels this triangle maps, so filtering never reaches past them. Titles cut large
        // sprites into tiles from one atlas, and a fixed-point projection (CSI Miami scales x by
        // 409/409.6) leaves a tile's last pixel a fraction past its edge: unclamped, that pixel
        // blended in the transparent atlas column beside the tile and drew a pale seam through
        // characters and panels. Axis-aligned quads split into two triangles each span the whole
        // quad's texture rectangle, so per-triangle bounds are the quad's.
        let tex_bounds = |lo: f32, hi: f32, size: usize| -> (usize, usize) {
            let last = size.saturating_sub(1);
            let lo_t = (lo.floor().max(0.0) as usize).min(last);
            let hi_t = ((hi.ceil() as isize - 1).max(lo_t as isize) as usize).min(last);
            (lo_t, hi_t)
        };
        // Whether this triangle copies texels 1:1, judged on its own corners. Deciding it once
        // per draw from the whole draw's extents failed for a background built from atlas tiles
        // in one draw (CSI Miami's crime scenes): the tiles' texture extents are unrelated to
        // their screen extents, so the answer flipped as the camera moved and the scene
        // alternated between sharp and blurred every other frame.
        let one_to_one = one_to_one || (textured && {
            let ext = |f: fn(&Vertex) -> f32| {
                let (lo, hi) = [a, b, c].iter().map(|p| f(p)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
                hi - lo
            };
            let (pw, ph) = (ext(|p| p.x), ext(|p| p.y));
            let (uw, vh) = (ext(|p| p.u), ext(|p| p.w));
            pw > 0.5 && ph > 0.5 && (uw / pw - 1.0).abs() < 0.02 && (vh / ph - 1.0).abs() < 0.02
        });
        let (u_rect, v_rect) = if textured {
            let t = &self.textures[&self.bound_texture_u0];
            (
                tex_bounds(a.u.min(b.u).min(c.u), a.u.max(b.u).max(c.u), t.w),
                tex_bounds(a.w.min(b.w).min(c.w), a.w.max(b.w).max(c.w), t.h),
            )
        } else {
            ((0, 0), (0, 0))
        };
        for py in min_y..=(max_y as usize) {
            for px in min_x..=(max_x as usize) {
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                let w0 = ((b.x - fx) * (c.y - fy) - (c.x - fx) * (b.y - fy)) / area;
                let w1 = ((c.x - fx) * (a.y - fy) - (a.x - fx) * (c.y - fy)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 || px >= FB_WIDTH || py >= FB_HEIGHT {
                    continue;
                }
                let lerp = |i: usize| {
                    ((w0 * a.rgb[i] + w1 * b.rgb[i] + w2 * c.rgb[i]).clamp(0.0, 1.0) * 255.0) as u8
                };
                let mut rgb = [lerp(0), lerp(1), lerp(2)];
                let mut tex_alpha_only = false;
                let vertex_alpha = (w0 * a.a + w1 * b.a + w2 * c.a).clamp(0.0, 1.0);
                let mut alpha: u8 = (vertex_alpha * 255.0) as u8;
                if alpha == 0 {
                    continue;
                }
                if textured {
                    let fu = w0 * a.u + w1 * b.u + w2 * c.u;
                    let fv = w0 * a.w + w1 * b.w + w2 * c.w;
                    let t = &self.textures[&self.bound_texture_u0];
                    // Coordinates are in texels on this driver whatever the
                    // target; sample bilinearly at texel centres, weighting
                    // colour by alpha so colour-keyed magenta drops out.
                    let sx = (fu - 0.5).max(u_rect.0 as f32).min(u_rect.1 as f32);
                    let sy = (fv - 0.5).max(v_rect.0 as f32).min(v_rect.1 as f32);
                    let (x0, y0) = (sx as usize, sy as usize);
                    let (x1, y1) = ((x0 + 1).min(u_rect.1), (y0 + 1).min(v_rect.1));
                    let (dx, dy) = (sx - x0 as f32, sy - y0 as f32);
                    let at = |x: usize, y: usize| (y * t.w + x) * 4;
                    let (p00, p10, p01, p11) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
                    let (dx, dy) = if one_to_one {
                        (
                            if dx >= 0.5 { 1.0 } else { 0.0 },
                            if dy >= 0.5 { 1.0 } else { 0.0 },
                        )
                    } else {
                        (dx, dy)
                    };
                    let w00 = (1.0 - dx) * (1.0 - dy);
                    let w10 = dx * (1.0 - dy);
                    let w01 = (1.0 - dx) * dy;
                    let w11 = dx * dy;
                    let (a00, a10, a01, a11) = (
                        t.rgba[p00 + 3] as f32,
                        t.rgba[p10 + 3] as f32,
                        t.rgba[p01 + 3] as f32,
                        t.rgba[p11 + 3] as f32,
                    );
                    let a_sum = w00 * a00 + w10 * a10 + w01 * a01 + w11 * a11;
                    let a_f = a_sum.round().clamp(0.0, 255.0) as u8;
                    if a_f < 8 && !self.ignore_colour_key {
                        continue;
                    }
                    // Texture alpha times the vertex alpha (1.0 unless a
                    // four-component colour array supplies one).
                    alpha = (a_f as f32 * vertex_alpha).round() as u8;
                    if alpha == 0 {
                        continue;
                    }
                    if t.alpha_only {
                        tex_alpha_only = true;
                    } else {
                        // The texture modulates the fragment colour: Cv = Cp * Cs.
                        let vtx = rgb;
                        let chan = |i: usize| -> u8 {
                            if a_sum <= 0.0 {
                                return 0;
                            }
                            let v = w00 * a00 * t.rgba[p00 + i] as f32
                                + w10 * a10 * t.rgba[p10 + i] as f32
                                + w01 * a01 * t.rgba[p01 + i] as f32
                                + w11 * a11 * t.rgba[p11 + i] as f32;
                            (v / a_sum).round().clamp(0.0, 255.0) as u8
                        };
                        rgb = [
                            ((chan(0) as u32 * vtx[0] as u32 + 127) / 255) as u8,
                            ((chan(1) as u32 * vtx[1] as u32 + 127) / 255) as u8,
                            ((chan(2) as u32 * vtx[2] as u32 + 127) / 255) as u8,
                        ];
                    }
                }
                // An all-zero colour register draws nothing when it is the
                // colour source (SAT Prep's full-screen font atlas). A draw
                // with a colour array takes its colour from the vertices:
                // iQuiz leaves the register at zero for its backgrounds and
                // text, which skipping turned into a black screen.
                // Built-in pipelines 13, 14 and 18 draw the texture alone:
                // Chess and Backgammon leaves the register at zero for its
                // backgrounds and panels on them.
                let texture_only = matches!(self.pipeline, 13 | 14 | 18 | 39);
                if self.modulate == [0.0; 4] && !colour_array && !texture_only {
                    continue;
                }
                // The register is the ink of an alpha-only texture when no
                // colour array supplies one (SAT Prep's black question text).
                // Built-in pipeline 16 is texture times the colour register:
                // UNO draws all its coloured text with it (highlighted menu
                // items, the name being typed); no title seen uses it with
                // an unrelated register.
                if self.modulate != [1.0; 4]
                    && (!self.no_modulate || matches!(self.pipeline, 1 | 8 | 10 | 16 | 17) || (tex_alpha_only && !colour_array))
                {
                    for (v, m) in rgb.iter_mut().zip(&self.modulate) {
                        *v = (*v as f32 * m).round().clamp(0.0, 255.0) as u8;
                    }
                    alpha = (alpha as f32 * self.modulate[3]).round().clamp(0.0, 255.0) as u8;
                    if alpha < 8 && !self.ignore_colour_key {
                        continue;
                    }
                }
                let row = if flip { FB_HEIGHT - 1 - py } else { py };
                let o = (row * FB_WIDTH + px) * 3;
                if self.additive_pipes.contains(&self.pipeline) {
                    let a = alpha as u32;
                    for (v, &dst) in rgb.iter_mut().zip(&self.framebuffer[o..o + 3]) {
                        let add = (*v as u32 * a + 127) / 255;
                        *v = (dst as u32 + add).min(255) as u8;
                    }
                    self.framebuffer[o..o + 3].copy_from_slice(&rgb);
                    continue;
                }
                if alpha < 255 {
                    let a = alpha as u32;
                    let inv = 255 - a;
                    for (v, &dst) in rgb.iter_mut().zip(&self.framebuffer[o..o + 3]) {
                        *v = ((*v as u32 * a + dst as u32 * inv + 127) / 255) as u8;
                    }
                }
                self.framebuffer[o..o + 3].copy_from_slice(&rgb);
            }
        }
    }
}
