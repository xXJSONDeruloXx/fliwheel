//! OpenGL ES 1.1 (Common profile) for the nano 3G builds.
//!
//! The nano runs Vincent, a software GL, behind its `OpenGLES` exports. This
//! is a fixed-function model of the same API, drawing into the 320x240 EGL
//! window surface that `eglSwapBuffers` presents.
//!
//! The export ordinals were named from the firmware itself (RetailOS 1.1.3,
//! table at `0x08a3a534`): the wrappers sit in the code in alphabetical order
//! of their GL names (`glFrustumx`, `glGenBuffers`, `glGenTextures`,
//! `glGetBooleanv`, ...), checked against each implementation's argument
//! count, the enums it tests (`glCompressedTexImage2D` the paletted formats,
//! `glGetBufferParameteriv` `GL_ARRAY_BUFFER`, `glLogicOp` `0x1500`...) and the
//! context fields it writes (`glGetPointerv` maps `GL_VERTEX_ARRAY_POINTER` to
//! `ctx[0x56]`, which #136 writes, so #136 is `glVertexPointer`). EGL is a
//! separate block (`0x082bb6b0`...).

use super::Eapp;

/// GL ordinal -> function, from the firmware's code order.
pub(super) fn nano_gl_name(ordinal: u32) -> &'static str {
    match ordinal {
        0 => "glActiveTexture", 1 => "glAlphaFunc", 2 => "glAlphaFuncx", 3 => "glBindBuffer",
        4 => "glBindTexture", 5 => "glBlendFunc", 6 => "glBufferData", 7 => "glBufferSubData",
        8 => "glClear", 9 => "glClearColor", 10 => "glClearColorx", 11 => "glClearDepthf",
        12 => "glClearDepthx", 13 => "glClearStencil", 14 => "glClientActiveTexture",
        16 => "glClipPlanef", 15 => "glClipPlanex", 17 => "glColor4f", 18 => "glColor4x",
        19 => "glColorMask", 20 => "glColorPointer", 21 => "glCompressedTexImage2D",
        22 => "glCompressedTexSubImage2D", 23 => "glCopyTexImage2D", 24 => "glCopyTexSubImage2D",
        25 => "glCullFace", 26 => "glDeleteBuffers", 27 => "glDeleteTextures", 28 => "glDepthFunc",
        29 => "glDepthMask", 30 => "glDepthRangef", 31 => "glDepthRangex", 32 => "glDisable",
        33 => "glDisableClientState", 34 => "glDrawArrays", 35 => "glDrawElements", 36 => "glEnable",
        37 => "glEnableClientState", 38 => "glFinish", 39 => "glFlush", 40 => "glFogf", 41 => "glFogfv",
        42 => "glFogx", 43 => "glFogxv", 44 => "glFrontFace", 45 => "glFrustumf", 46 => "glFrustumx",
        51 => "glGenBuffers", 52 => "glGenTextures", 47 => "glGetBooleanv", 48 => "glGetBufferParameteriv",
        49 => "glGetClipPlanef", 50 => "glGetClipPlanex", 53 => "glGetError", 54 => "glGetFixedv",
        55 => "glGetFloatv", 56 => "glGetIntegerv", 57 => "glGetLightfv", 58 => "glGetLightxv",
        59 => "glGetMaterialfv", 60 => "glGetMaterialxv", 61 => "glGetPointerv", 62 => "glGetString",
        64 => "glGetTexEnvfv", 63 => "glGetTexEnviv", 65 => "glGetTexEnvxv", 67 => "glGetTexParameterfv",
        66 => "glGetTexParameteriv", 68 => "glGetTexParameterxv", 69 => "glHint", 70 => "glIsBuffer",
        71 => "glIsEnabled", 72 => "glIsTexture", 73 => "glLightModelf", 74 => "glLightModelfv",
        75 => "glLightModelx", 76 => "glLightModelxv", 77 => "glLightf", 78 => "glLightfv", 79 => "glLightx",
        80 => "glLightxv", 81 => "glLineWidth", 82 => "glLineWidthx", 83 => "glLoadIdentity",
        84 => "glLoadMatrixf", 85 => "glLoadMatrixx", 86 => "glLogicOp", 87 => "glMaterialf",
        88 => "glMaterialfv", 89 => "glMaterialx", 90 => "glMaterialxv", 91 => "glMatrixMode",
        92 => "glMultMatrixf", 93 => "glMultMatrixx", 94 => "glMultiTexCoord4f", 95 => "glMultiTexCoord4x",
        96 => "glNormal3f", 97 => "glNormal3x", 98 => "glNormalPointer", 99 => "glOrthof", 100 => "glOrthox",
        101 => "glPixelStorei", 102 => "glPointParameterf", 103 => "glPointParameterfv",
        104 => "glPointParameterx", 105 => "glPointParameterxv", 106 => "glPointSize", 107 => "glPointSizex",
        108 => "glPolygonOffset", 109 => "glPolygonOffsetx", 110 => "glPopMatrix", 111 => "glPushMatrix",
        138 => "glQueryMatrixxOES", 112 => "glReadPixels", 168 => "glRegisterBinaryShaderAPPLE",
        113 => "glRotatef", 114 => "glRotatex", 115 => "glSampleCoverage", 116 => "glSampleCoveragex",
        117 => "glScalef", 118 => "glScalex", 119 => "glScissor", 120 => "glShadeModel",
        121 => "glStencilFunc", 122 => "glStencilMask", 123 => "glStencilOp", 124 => "glTexCoordPointer",
        125 => "glTexEnvf", 126 => "glTexEnvfv", 127 => "glTexEnvi", 128 => "glTexEnvx",
        129 => "glTexImage2D", 131 => "glTexParameterf", 130 => "glTexParameteri", 132 => "glTexParameterx",
        133 => "glTexSubImage2D", 134 => "glTranslatef", 135 => "glTranslatex",
        169 => "glUnregisterBinaryShaderAPPLE", 136 => "glVertexPointer", 137 => "glViewport",
        140 => "eglGetDisplay", 139 => "eglGetError", 141 => "eglInitialize", 158 => "eglMakeCurrent",
        159 => "eglGetCurrentContext", 160 => "eglGetCurrentSurface", 161 => "eglGetCurrentDisplay",
        163 => "eglWaitGL", 164 => "eglWaitNative", 165 => "eglSwapBuffers",
        _ => "egl?",
    }
}

pub(super) const SURFACE_W: usize = 320;
pub(super) const SURFACE_H: usize = 240;

type Mat = [f32; 16];

const IDENTITY: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

fn mat_mul(a: &Mat, b: &Mat) -> Mat {
    // column-major, as GL
    let mut r = [0f32; 16];
    for c in 0..4 {
        for row in 0..4 {
            r[c * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[c * 4 + k]).sum();
        }
    }
    r
}

#[derive(Debug, Clone, Default)]
#[derive(serde::Serialize, serde::Deserialize)]
struct Array {
    enabled: bool,
    size: u32,
    ty: u32,
    stride: u32,
    ptr: u32,
    buffer: u32,
}

#[derive(Debug, Clone, Default)]
#[derive(serde::Serialize, serde::Deserialize)]
struct Texture {
    w: usize,
    h: usize,
    rgba: super::state::Shared<Vec<[u8; 4]>>,
    linear: bool,
    clamp_s: bool,
    clamp_t: bool,
}

#[derive(Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct NanoGl {
    pub(super) surface: Vec<[u8; 4]>,
    pub(super) drew: bool,
    viewport: [i32; 4],
    scissor: [i32; 4],
    clear_color: [f32; 4],
    color: [f32; 4],
    matrix_mode: u32,
    modelview: Vec<Mat>,
    projection: Vec<Mat>,
    texture_m: Vec<Mat>,
    vertex: Array,
    colors: Array,
    normal: Array,
    texcoord: [Array; 2],
    client_active: usize,
    active: usize,
    textures: std::collections::HashMap<u32, Texture>,
    bound_tex: [u32; 2],
    buffers: std::collections::HashMap<u32, Vec<u8>>,
    array_buffer: u32,
    element_buffer: u32,
    enabled: std::collections::HashSet<u32>,
    tex2d: [bool; 2],
    tex_env: [u32; 2],
    env_color: [f32; 4],
    blend: (u32, u32),
    alpha_func: (u32, f32),
    error: u32,
    strings: std::collections::HashMap<u32, u32>,
    unpack_align: u32,
}

impl Default for NanoGl {
    fn default() -> Self {
        NanoGl {
            surface: vec![[0, 0, 0, 255]; SURFACE_W * SURFACE_H],
            drew: false,
            viewport: [0, 0, SURFACE_W as i32, SURFACE_H as i32],
            scissor: [0, 0, SURFACE_W as i32, SURFACE_H as i32],
            clear_color: [0.0; 4],
            color: [1.0; 4],
            matrix_mode: GL_MODELVIEW,
            modelview: vec![IDENTITY],
            projection: vec![IDENTITY],
            texture_m: vec![IDENTITY],
            vertex: Array::default(),
            colors: Array::default(),
            normal: Array::default(),
            texcoord: [Array::default(), Array::default()],
            client_active: 0,
            active: 0,
            textures: Default::default(),
            bound_tex: [0; 2],
            buffers: Default::default(),
            array_buffer: 0,
            element_buffer: 0,
            enabled: Default::default(),
            tex2d: [false; 2],
            tex_env: [GL_MODULATE; 2],
            env_color: [0.0; 4],
            blend: (GL_ONE, GL_ZERO),
            alpha_func: (GL_ALWAYS, 0.0),
            error: 0,
            strings: Default::default(),
            unpack_align: 4,
        }
    }
}

const GL_MODELVIEW: u32 = 0x1700;
const GL_PROJECTION: u32 = 0x1701;
const GL_TEXTURE: u32 = 0x1702;
const GL_MODULATE: u32 = 0x2100;
const GL_DECAL: u32 = 0x2101;
const GL_REPLACE: u32 = 0x1e01;
const GL_ADD: u32 = 0x0104;
const GL_BLEND_ENV: u32 = 0x0be2;
const GL_ONE: u32 = 1;
const GL_ZERO: u32 = 0;
const GL_ALWAYS: u32 = 0x0207;
const GL_TEXTURE_2D: u32 = 0x0de1;
const GL_BLEND: u32 = 0x0be2;
const GL_ALPHA_TEST: u32 = 0x0bc0;
const GL_SCISSOR_TEST: u32 = 0x0c11;
const GL_VERTEX_ARRAY: u32 = 0x8074;
const GL_NORMAL_ARRAY: u32 = 0x8075;
const GL_COLOR_ARRAY: u32 = 0x8076;
const GL_TEXTURE_COORD_ARRAY: u32 = 0x8078;
const GL_ARRAY_BUFFER: u32 = 0x8892;

fn fixed(v: u32) -> f32 {
    v as i32 as f32 / 65536.0
}

fn flt(v: u32) -> f32 {
    f32::from_bits(v)
}

impl NanoGl {
    fn stack(&mut self) -> &mut Vec<Mat> {
        match self.matrix_mode {
            GL_PROJECTION => &mut self.projection,
            GL_TEXTURE => &mut self.texture_m,
            _ => &mut self.modelview,
        }
    }

    fn top(&mut self) -> &mut Mat {
        self.stack().last_mut().unwrap()
    }

    fn mult(&mut self, m: &Mat) {
        let t = *self.top();
        *self.top() = mat_mul(&t, m);
    }

    fn ortho(&mut self, l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) {
        let m = [
            2. / (r - l), 0., 0., 0.,
            0., 2. / (t - b), 0., 0.,
            0., 0., -2. / (f - n), 0.,
            -(r + l) / (r - l), -(t + b) / (t - b), -(f + n) / (f - n), 1.,
        ];
        self.mult(&m);
    }

    fn frustum(&mut self, l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) {
        let m = [
            2. * n / (r - l), 0., 0., 0.,
            0., 2. * n / (t - b), 0., 0.,
            (r + l) / (r - l), (t + b) / (t - b), -(f + n) / (f - n), -1.,
            0., 0., -2. * f * n / (f - n), 0.,
        ];
        self.mult(&m);
    }

    fn rotate(&mut self, a: f32, x: f32, y: f32, z: f32) {
        let len = (x * x + y * y + z * z).sqrt();
        if len == 0.0 {
            return;
        }
        let (x, y, z) = (x / len, y / len, z / len);
        let (s, c) = a.to_radians().sin_cos();
        let ic = 1.0 - c;
        let m = [
            x * x * ic + c, y * x * ic + z * s, x * z * ic - y * s, 0.,
            x * y * ic - z * s, y * y * ic + c, y * z * ic + x * s, 0.,
            x * z * ic + y * s, y * z * ic - x * s, z * z * ic + c, 0.,
            0., 0., 0., 1.,
        ];
        self.mult(&m);
    }

    fn enable(&mut self, cap: u32, on: bool) {
        if cap == GL_TEXTURE_2D {
            self.tex2d[self.active] = on;
        }
        if on {
            self.enabled.insert(cap);
        } else {
            self.enabled.remove(&cap);
        }
    }

    fn client(&mut self, cap: u32, on: bool) {
        match cap {
            GL_VERTEX_ARRAY => self.vertex.enabled = on,
            GL_COLOR_ARRAY => self.colors.enabled = on,
            GL_NORMAL_ARRAY => self.normal.enabled = on,
            GL_TEXTURE_COORD_ARRAY => self.texcoord[self.client_active].enabled = on,
            _ => {}
        }
    }
}

/// One transformed vertex, in window coordinates (y down) with 1/w kept for
/// perspective-correct interpolation.
#[derive(Debug, Clone, Copy)]
struct Vert {
    x: f32,
    y: f32,
    inv_w: f32,
    color: [f32; 4],
    tex: [f32; 2],
}

impl Eapp {
    fn gl_stack_arg(&mut self, n: u32) -> u32 {
        let sp = self.cpu.reg_get(self.cpu.mode(), 13);
        self.read_guest_u32(sp.wrapping_add(n * 4)).unwrap_or(0)
    }

    fn gl_read_matrix(&mut self, ptr: u32, is_fixed: bool) -> Mat {
        let mut m = IDENTITY;
        if let Some(b) = self.read_guest_bytes(ptr, 64) {
            for (i, c) in b.chunks_exact(4).enumerate() {
                let v = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                m[i] = if is_fixed { fixed(v) } else { flt(v) };
            }
        }
        m
    }

    fn gl_string(&mut self, name: u32) -> u32 {
        if let Some(&p) = self.nano_gl.strings.get(&name) {
            return p;
        }
        let s: &[u8] = match name {
            0x1f00 => b"Hans-Martin Will\0",
            0x1f01 => b"Software\0",
            0x1f02 => b"OpenGL ES-CM 1.1\0",
            0x1f03 => b"GL_OES_fixed_point GL_OES_single_precision GL_OES_read_format GL_OES_compressed_paletted_texture\0",
            _ => b"\0",
        };
        let p = self.alloc_zeroed(s.len() as u32);
        self.write_guest_bytes(p, s);
        self.nano_gl.strings.insert(name, p);
        p
    }

    /// Serve one nano GL / EGL call. `None` leaves it to the caller's default.
    pub(super) fn nano_gl_call(&mut self, ordinal: u32, a: [u32; 4]) -> Option<u32> {
        let name = nano_gl_name(ordinal);
        let g = &mut self.nano_gl;
        Some(match name {
            "glActiveTexture" => {
                g.active = (a[0].wrapping_sub(0x84c0) as usize).min(1);
                0
            }
            "glClientActiveTexture" => {
                g.client_active = (a[0].wrapping_sub(0x84c0) as usize).min(1);
                0
            }
            "glAlphaFunc" => {
                g.alpha_func = (a[0], flt(a[1]));
                0
            }
            "glAlphaFuncx" => {
                g.alpha_func = (a[0], fixed(a[1]));
                0
            }
            "glBindBuffer" => {
                if a[0] == GL_ARRAY_BUFFER {
                    g.array_buffer = a[1];
                } else {
                    g.element_buffer = a[1];
                }
                0
            }
            "glBindTexture" => {
                g.bound_tex[g.active] = a[1];
                g.textures.entry(a[1]).or_default();
                0
            }
            "glBlendFunc" => {
                g.blend = (a[0], a[1]);
                0
            }
            "glBufferData" | "glBufferSubData" => {
                let target = if a[0] == GL_ARRAY_BUFFER { g.array_buffer } else { g.element_buffer };
                let (offset, size, data) = if name == "glBufferData" { (0, a[1], a[2]) } else { (a[1], a[2], a[3]) };
                let bytes = if data != 0 { self.read_guest_bytes(data, size as usize) } else { None };
                let buf = self.nano_gl.buffers.entry(target).or_default();
                if name == "glBufferData" {
                    buf.clear();
                    buf.resize(size as usize, 0);
                } else if buf.len() < (offset + size) as usize {
                    buf.resize((offset + size) as usize, 0);
                }
                if let Some(b) = bytes {
                    buf[offset as usize..(offset + size) as usize].copy_from_slice(&b);
                }
                0
            }
            "glClear" => {
                if a[0] & 0x4000 != 0 {
                    self.gl_surface_load();
                    let g = &mut self.nano_gl;
                    let c = g.clear_color.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                    let [sx, sy, sw, sh] = if g.enabled.contains(&GL_SCISSOR_TEST) {
                        g.scissor
                    } else {
                        [0, 0, SURFACE_W as i32, SURFACE_H as i32]
                    };
                    for y in sy.max(0)..(sy + sh).min(SURFACE_H as i32) {
                        let row = SURFACE_H - 1 - y as usize;
                        for x in sx.max(0)..(sx + sw).min(SURFACE_W as i32) {
                            g.surface[row * SURFACE_W + x as usize] = c;
                        }
                    }
                    self.gl_surface_store();
                }
                0
            }
            "glClearColor" => {
                g.clear_color = [flt(a[0]), flt(a[1]), flt(a[2]), flt(a[3])];
                0
            }
            "glClearColorx" => {
                g.clear_color = [fixed(a[0]), fixed(a[1]), fixed(a[2]), fixed(a[3])];
                0
            }
            "glColor4f" => {
                g.color = [flt(a[0]), flt(a[1]), flt(a[2]), flt(a[3])];
                0
            }
            "glColor4x" => {
                g.color = [fixed(a[0]), fixed(a[1]), fixed(a[2]), fixed(a[3])];
                0
            }
            "glColorPointer" | "glVertexPointer" | "glTexCoordPointer" | "glNormalPointer" => {
                let buffer = g.array_buffer;
                let arr = if name == "glNormalPointer" {
                    Array { enabled: g.normal.enabled, size: 3, ty: a[0], stride: a[1], ptr: a[2], buffer }
                } else {
                    let cur = match name {
                        "glColorPointer" => &g.colors,
                        "glVertexPointer" => &g.vertex,
                        _ => &g.texcoord[g.client_active],
                    };
                    Array { enabled: cur.enabled, size: a[0], ty: a[1], stride: a[2], ptr: a[3], buffer }
                };
                match name {
                    "glColorPointer" => g.colors = arr,
                    "glVertexPointer" => g.vertex = arr,
                    "glNormalPointer" => g.normal = arr,
                    _ => {
                        let i = g.client_active;
                        g.texcoord[i] = arr;
                    }
                }
                0
            }
            "glDeleteTextures" | "glDeleteBuffers" => {
                let (n, p) = (a[0].min(256), a[1]);
                for i in 0..n {
                    let id = self.read_guest_u32(p.wrapping_add(i * 4)).unwrap_or(0);
                    if name == "glDeleteTextures" {
                        self.nano_gl.textures.remove(&id);
                    } else {
                        self.nano_gl.buffers.remove(&id);
                    }
                }
                0
            }
            "glDisable" | "glEnable" => {
                g.enable(a[0], name == "glEnable");
                0
            }
            "glDisableClientState" | "glEnableClientState" => {
                g.client(a[0], name == "glEnableClientState");
                0
            }
            "glDrawArrays" => {
                let idx: Vec<u32> = (a[1]..a[1].saturating_add(a[2].min(65536))).collect();
                self.gl_draw(a[0], &idx);
                0
            }
            "glDrawElements" => {
                let (mode, count, ty, ptr) = (a[0], a[1].min(65536) as usize, a[2], a[3]);
                let size = if ty == 0x1401 { 1 } else { 2 };
                let bytes = if self.nano_gl.element_buffer != 0 {
                    let b = self.nano_gl.buffers.get(&self.nano_gl.element_buffer).cloned().unwrap_or_default();
                    b.get(ptr as usize..(ptr as usize + count * size)).map(|s| s.to_vec())
                } else {
                    self.read_guest_bytes(ptr, count * size)
                };
                if let Some(b) = bytes {
                    let idx: Vec<u32> = if size == 1 {
                        b.iter().map(|&v| v as u32).collect()
                    } else {
                        b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32).collect()
                    };
                    self.gl_draw(mode, &idx);
                }
                0
            }
            "glFrustumf" | "glFrustumx" | "glOrthof" | "glOrthox" => {
                let n = self.gl_stack_arg(0);
                let f = self.gl_stack_arg(1);
                let conv = |v: u32| if name.ends_with('x') { fixed(v) } else { flt(v) };
                let v = [conv(a[0]), conv(a[1]), conv(a[2]), conv(a[3]), conv(n), conv(f)];
                let g = &mut self.nano_gl;
                if name.starts_with("glOrtho") {
                    g.ortho(v[0], v[1], v[2], v[3], v[4], v[5]);
                } else {
                    g.frustum(v[0], v[1], v[2], v[3], v[4], v[5]);
                }
                0
            }
            "glGenBuffers" | "glGenTextures" => {
                let (n, out) = (a[0].min(256), a[1]);
                for i in 0..n {
                    self.nano_next_name += 1;
                    let id = self.nano_next_name;
                    if name == "glGenTextures" {
                        self.nano_gl.textures.insert(id, Texture::default());
                    }
                    if out != 0 {
                        self.write_guest_u32(out.wrapping_add(i * 4), id);
                    }
                }
                0
            }
            "glGetError" => std::mem::take(&mut g.error),
            "glGetIntegerv" | "glGetBooleanv" | "glGetFixedv" | "glGetFloatv" if a[0] == 0x0b00 => {
                // GL_CURRENT_COLOR. Vincent answers glGetIntegerv with each
                // channel scaled so 1.0 is 0x7fffffff (`0x082443fc`); Zuma
                // reads it back as the modulation of its software blits.
                let c = g.color;
                let out = a[1];
                for (i, v) in c.iter().enumerate() {
                    let v = v.clamp(-1.0, 1.0);
                    if name == "glGetBooleanv" {
                        self.write_guest_bytes(out.wrapping_add(i as u32), &[(v != 0.0) as u8]);
                        continue;
                    }
                    let word = match name {
                        "glGetFixedv" => (v * 65536.0) as i32 as u32,
                        "glGetFloatv" => v.to_bits(),
                        _ => (v as f64 * 2147483647.0) as i64 as i32 as u32,
                    };
                    if out != 0 {
                        self.write_guest_u32(out.wrapping_add(i as u32 * 4), word);
                    }
                }
                0
            }
            "glGetIntegerv" | "glGetBooleanv" | "glGetFixedv" | "glGetFloatv" => {
                let v: Vec<i64> = match a[0] {
                    0x84e0 => vec![0x84c0 + g.active as i64],
                    0x84e1 => vec![0x84c0 + g.client_active as i64],
                    0x8069 => vec![g.bound_tex[g.active] as i64],
                    0x0d33 => vec![512],
                    0x84e2 => vec![2],
                    0x0ba2 => g.viewport.iter().map(|&x| x as i64).collect(),
                    0x0c10 => g.scissor.iter().map(|&x| x as i64).collect(),
                    0x0ba0 => vec![g.matrix_mode as i64],
                    0x0be1 => vec![g.blend.0 as i64],
                    0x0be0 => vec![g.blend.1 as i64],
                    0x8894 => vec![g.array_buffer as i64],
                    0x8895 => vec![g.element_buffer as i64],
                    0x0d32 => vec![32],
                    0x0d36 => vec![16],
                    0x0d3a => vec![SURFACE_W as i64, SURFACE_H as i64],
                    0x0d52..=0x0d55 => vec![if a[0] == 0x0d55 { 0 } else if a[0] == 0x0d53 { 6 } else { 5 }],
                    0x0d56 => vec![16],
                    0x8b9a | 0x8b9b => vec![if a[0] == 0x8b9a { 0x1401 } else { 0x1908 }],
                    p if g.enabled.contains(&p) => vec![1],
                    _ => vec![0],
                };
                let out = a[1];
                for (i, x) in v.iter().enumerate() {
                    let word = match name {
                        "glGetBooleanv" => {
                            self.write_guest_bytes(out.wrapping_add(i as u32), &[(*x != 0) as u8]);
                            continue;
                        }
                        "glGetFixedv" => (*x as i32).wrapping_shl(16) as u32,
                        "glGetFloatv" => (*x as f32).to_bits(),
                        _ => *x as u32,
                    };
                    if out != 0 {
                        self.write_guest_u32(out.wrapping_add(i as u32 * 4), word);
                    }
                }
                0
            }
            "glGetPointerv" => {
                let p = match a[0] {
                    0x808e => g.vertex.ptr,
                    0x808f => g.normal.ptr,
                    0x8090 => g.colors.ptr,
                    0x8092 => g.texcoord[g.client_active].ptr,
                    _ => 0,
                };
                if a[1] != 0 {
                    self.write_guest_u32(a[1], p);
                }
                0
            }
            "glGetString" => self.gl_string(a[0]),
            "glGetTexEnviv" | "glGetTexEnvfv" | "glGetTexEnvxv" => {
                let v = g.tex_env[g.active];
                let word = match name {
                    "glGetTexEnvfv" => (v as f32).to_bits(),
                    _ => v,
                };
                if a[2] != 0 {
                    self.write_guest_u32(a[2], word);
                }
                0
            }
            "glIsEnabled" => match a[0] {
                GL_TEXTURE_2D => g.tex2d[g.active] as u32,
                GL_VERTEX_ARRAY => g.vertex.enabled as u32,
                GL_COLOR_ARRAY => g.colors.enabled as u32,
                GL_TEXTURE_COORD_ARRAY => g.texcoord[g.client_active].enabled as u32,
                c => g.enabled.contains(&c) as u32,
            },
            "glIsTexture" => g.textures.contains_key(&a[0]) as u32,
            "glIsBuffer" => g.buffers.contains_key(&a[0]) as u32,
            "glLoadIdentity" => {
                *g.top() = IDENTITY;
                0
            }
            "glLoadMatrixf" | "glLoadMatrixx" | "glMultMatrixf" | "glMultMatrixx" => {
                let m = self.gl_read_matrix(a[0], name.ends_with('x'));
                let g = &mut self.nano_gl;
                if name.starts_with("glLoad") {
                    *g.top() = m;
                } else {
                    g.mult(&m);
                }
                0
            }
            "glMatrixMode" => {
                g.matrix_mode = a[0];
                0
            }
            "glPixelStorei" => {
                if a[0] == 0x0cf5 {
                    g.unpack_align = a[1].max(1);
                }
                0
            }
            "glPopMatrix" => {
                if g.stack().len() > 1 {
                    g.stack().pop();
                }
                0
            }
            "glPushMatrix" => {
                let t = *g.top();
                g.stack().push(t);
                0
            }
            "glRotatef" | "glRotatex" => {
                let c = |v: u32| if name.ends_with('x') { fixed(v) } else { flt(v) };
                g.rotate(c(a[0]), c(a[1]), c(a[2]), c(a[3]));
                0
            }
            "glScalef" | "glScalex" | "glTranslatef" | "glTranslatex" => {
                let c = |v: u32| if name.ends_with('x') { fixed(v) } else { flt(v) };
                let (x, y, z) = (c(a[0]), c(a[1]), c(a[2]));
                let m = if name.starts_with("glScale") {
                    [x, 0., 0., 0., 0., y, 0., 0., 0., 0., z, 0., 0., 0., 0., 1.]
                } else {
                    [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x, y, z, 1.]
                };
                g.mult(&m);
                0
            }
            "glScissor" | "glViewport" => {
                let r = [a[0] as i32, a[1] as i32, a[2] as i32, a[3] as i32];
                if name == "glScissor" {
                    g.scissor = r;
                } else {
                    g.viewport = r;
                }
                0
            }
            "glTexEnvi" | "glTexEnvf" | "glTexEnvx" => {
                if a[1] == 0x2200 {
                    let v = if name == "glTexEnvf" { flt(a[2]) as u32 } else { a[2] };
                    g.tex_env[g.active] = v;
                }
                0
            }
            "glTexEnvfv" | "glTexEnviv" | "glTexEnvxv" => {
                if a[1] == 0x2201 {
                    let mut c = [0f32; 4];
                    for (i, v) in c.iter_mut().enumerate() {
                        let w = self.read_guest_u32(a[2].wrapping_add(i as u32 * 4)).unwrap_or(0);
                        *v = if name == "glTexEnvfv" { flt(w) } else { fixed(w) };
                    }
                    self.nano_gl.env_color = c;
                } else if a[1] == 0x2200 {
                    let w = self.read_guest_u32(a[2]).unwrap_or(0);
                    let g = &mut self.nano_gl;
                    g.tex_env[g.active] = if name == "glTexEnvfv" { flt(w) as u32 } else { w };
                }
                0
            }
            "glTexParameteri" | "glTexParameterf" | "glTexParameterx" => {
                let v = if name == "glTexParameterf" { flt(a[2]) as u32 } else { a[2] };
                let id = g.bound_tex[g.active];
                let t = g.textures.entry(id).or_default();
                match a[1] {
                    0x2800 => t.linear = v == 0x2601,
                    0x2802 => t.clamp_s = v == 0x812f || v == 0x2900,
                    0x2803 => t.clamp_t = v == 0x812f || v == 0x2900,
                    _ => {}
                }
                0
            }
            "glTexImage2D" | "glTexSubImage2D" | "glCompressedTexImage2D" => {
                self.gl_tex_image(name, a);
                0
            }
            "glCopyTexSubImage2D" | "glCopyTexImage2D" => {
                self.gl_copy_tex(name, a);
                0
            }
            "glReadPixels" => {
                self.gl_surface_load();
                let (x, y, w, h) = (a[0] as i32, a[1] as i32, a[2] as i32, a[3] as i32);
                let format = self.gl_stack_arg(0);
                let ty = self.gl_stack_arg(1);
                let out = self.gl_stack_arg(2);
                let mut bytes = Vec::new();
                for row in y..y + h {
                    for col in x..x + w {
                        let px = if (0..SURFACE_W as i32).contains(&col) && (0..SURFACE_H as i32).contains(&row) {
                            // Rows come back top row first, as the window
                            // surface lies in memory: the SAT Prep 1.1 nano
                            // builds read the screen this way and flip their
                            // page blits to match, so GL's bottom-first order
                            // turned every question page upside down.
                            self.nano_gl.surface[row as usize * SURFACE_W + col as usize]
                        } else {
                            [0; 4]
                        };
                        if ty == 0x8363 {
                            let v = ((px[0] as u16 >> 3) << 11) | ((px[1] as u16 >> 2) << 5) | (px[2] as u16 >> 3);
                            bytes.extend_from_slice(&v.to_le_bytes());
                        } else if format == 0x1907 {
                            bytes.extend_from_slice(&px[..3]);
                        } else {
                            bytes.extend_from_slice(&px);
                        }
                    }
                }
                if out != 0 {
                    self.write_guest_bytes(out, &bytes);
                }
                0
            }
            // EGL: the OS made the context and window surface current.
            "eglGetDisplay" | "eglGetCurrentDisplay" => 1,
            "eglGetCurrentSurface" => 1,
            "eglGetCurrentContext" => 1,
            "eglGetError" => 0x3000,
            "eglInitialize" | "eglMakeCurrent" | "eglWaitGL" | "eglWaitNative" => 1,
            "eglSwapBuffers" => {
                self.nano_present();
                1
            }
            n if n.starts_with("egl") => 1,
            // State the model does not draw with: lighting, fog, depth,
            // stencil, materials, normals, line and point sizes, hints.
            _ => 0,
        })
    }

    fn gl_tex_image(&mut self, name: &str, a: [u32; 4]) {
        // TexImage2D(target, level, internalformat, width | height, border, format, type, pixels)
        // TexSubImage2D(target, level, xoffset, yoffset | width, height, format, type, pixels)
        // CompressedTexImage2D(target, level, internalformat, width | height, border, imageSize, data)
        let level = a[1];
        if level != 0 {
            return;
        }
        let s: Vec<u32> = (0..5).map(|i| self.gl_stack_arg(i)).collect();
        let (xo, yo, w, h, format, ty, data, internal) = match name {
            "glTexImage2D" => (0, 0, a[3] as usize, s[0] as usize, s[2], s[3], s[4], a[2]),
            "glTexSubImage2D" => (a[2] as usize, a[3] as usize, s[0] as usize, s[1] as usize, s[2], s[3], s[4], 0),
            _ => (0, 0, a[3] as usize, s[0] as usize, a[2], 0, s[3], a[2]),
        };
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return;
        }
        let pixels = if name == "glCompressedTexImage2D" {
            self.gl_decode_paletted(internal, w, h, data)
        } else {
            self.gl_decode_pixels(format, ty, w, h, data)
        };
        let id = self.nano_gl.bound_tex[self.nano_gl.active];
        let t = self.nano_gl.textures.entry(id).or_default();
        if name != "glTexSubImage2D" {
            t.w = w;
            t.h = h;
            t.rgba = super::state::Shared::new(vec![[0; 4]; w * h]);
        }
        if let Some(px) = pixels {
            for y in 0..h {
                for x in 0..w {
                    let (tx, ty) = (xo + x, yo + y);
                    if tx < t.w && ty < t.h {
                        t.rgba[ty * t.w + tx] = px[y * w + x];
                    }
                }
            }
        }
    }

    fn gl_decode_pixels(&mut self, format: u32, ty: u32, w: usize, h: usize, data: u32) -> Option<Vec<[u8; 4]>> {
        if data == 0 {
            return None;
        }
        let bpp = match (format, ty) {
            (_, 0x8363) | (_, 0x8033) | (_, 0x8034) => 2,
            (0x1908, _) => 4,
            (0x1907, _) => 3,
            (0x190a, _) => 2,
            _ => 1,
        };
        let align = self.nano_gl.unpack_align as usize;
        let row = (w * bpp + align - 1) / align * align;
        let bytes = self.read_guest_bytes(data, row * h)?;
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let p = &bytes[y * row + x * bpp..];
                let px = match (format, ty) {
                    (_, 0x8363) => {
                        let v = u16::from_le_bytes([p[0], p[1]]);
                        let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
                        [(r << 3 | r >> 2) as u8, (g << 2 | g >> 4) as u8, (b << 3 | b >> 2) as u8, 255]
                    }
                    (_, 0x8033) => {
                        let v = u16::from_le_bytes([p[0], p[1]]);
                        [(v >> 12) as u8 * 17, ((v >> 8) & 15) as u8 * 17, ((v >> 4) & 15) as u8 * 17, (v & 15) as u8 * 17]
                    }
                    (_, 0x8034) => {
                        let v = u16::from_le_bytes([p[0], p[1]]);
                        let c = |s: u16| { let x = (v >> s) & 31; (x << 3 | x >> 2) as u8 };
                        [c(11), c(6), c(1), if v & 1 != 0 { 255 } else { 0 }]
                    }
                    (0x1908, _) => [p[0], p[1], p[2], p[3]],
                    (0x1907, _) => [p[0], p[1], p[2], 255],
                    (0x190a, _) => [p[0], p[0], p[0], p[1]],
                    (0x1909, _) => [p[0], p[0], p[0], 255],
                    _ => [255, 255, 255, p[0]],
                };
                out.push(px);
            }
        }
        Some(out)
    }

    /// GL_OES_compressed_paletted_texture: a palette then indices.
    fn gl_decode_paletted(&mut self, internal: u32, w: usize, h: usize, data: u32) -> Option<Vec<[u8; 4]>> {
        let (bits, entries, pal_fmt) = match internal {
            0x8b90 => (4, 16, 0), 0x8b91 => (4, 16, 1), 0x8b92 => (4, 16, 2), 0x8b93 => (4, 16, 3), 0x8b94 => (4, 16, 4),
            0x8b95 => (8, 256, 0), 0x8b96 => (8, 256, 1), 0x8b97 => (8, 256, 2), 0x8b98 => (8, 256, 3), 0x8b99 => (8, 256, 4),
            _ => return None,
        };
        let pal_bpp = [3, 4, 2, 2, 2][pal_fmt];
        let pal_bytes = self.read_guest_bytes(data, entries * pal_bpp)?;
        let palette: Vec<[u8; 4]> = pal_bytes
            .chunks_exact(pal_bpp)
            .map(|p| match pal_fmt {
                0 => [p[0], p[1], p[2], 255],
                1 => [p[0], p[1], p[2], p[3]],
                2 => {
                    let v = u16::from_le_bytes([p[0], p[1]]);
                    let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
                    [(r << 3 | r >> 2) as u8, (g << 2 | g >> 4) as u8, (b << 3 | b >> 2) as u8, 255]
                }
                3 => {
                    let v = u16::from_le_bytes([p[0], p[1]]);
                    [(v >> 12) as u8 * 17, ((v >> 8) & 15) as u8 * 17, ((v >> 4) & 15) as u8 * 17, (v & 15) as u8 * 17]
                }
                _ => {
                    let v = u16::from_le_bytes([p[0], p[1]]);
                    let c = |s: u16| { let x = (v >> s) & 31; (x << 3 | x >> 2) as u8 };
                    [c(11), c(6), c(1), if v & 1 != 0 { 255 } else { 0 }]
                }
            })
            .collect();
        let idx_len = (w * h * bits + 7) / 8;
        let idx = self.read_guest_bytes(data.wrapping_add((entries * pal_bpp) as u32), idx_len)?;
        Some(
            (0..w * h)
                .map(|i| {
                    let v = if bits == 8 {
                        idx[i] as usize
                    } else {
                        let b = idx[i / 2];
                        (if i % 2 == 0 { b >> 4 } else { b & 15 }) as usize
                    };
                    palette.get(v).copied().unwrap_or([0; 4])
                })
                .collect(),
        )
    }

    fn gl_copy_tex(&mut self, name: &str, a: [u32; 4]) {
        // CopyTexImage2D(target, level, internalformat, x | y, width, height, border)
        // CopyTexSubImage2D(target, level, xoffset, yoffset | x, y, width, height)
        let s: Vec<u32> = (0..4).map(|i| self.gl_stack_arg(i)).collect();
        let (xo, yo, x, y, w, h) = if name == "glCopyTexImage2D" {
            (0, 0, a[3] as i32, s[0] as i32, s[1] as usize, s[2] as usize)
        } else {
            (a[2] as usize, a[3] as usize, s[0] as i32, s[1] as i32, s[2] as usize, s[3] as usize)
        };
        if w > 2048 || h > 2048 {
            return;
        }
        self.gl_surface_load();
        let surface = self.nano_gl.surface.clone();
        let id = self.nano_gl.bound_tex[self.nano_gl.active];
        let t = self.nano_gl.textures.entry(id).or_default();
        if name == "glCopyTexImage2D" {
            t.w = w;
            t.h = h;
            t.rgba = super::state::Shared::new(vec![[0; 4]; w * h]);
        }
        for row in 0..h {
            for col in 0..w {
                let (sx, sy) = (x + col as i32, y + row as i32);
                if !(0..SURFACE_W as i32).contains(&sx) || !(0..SURFACE_H as i32).contains(&sy) {
                    continue;
                }
                let (tx, ty) = (xo + col, yo + row);
                if tx < t.w && ty < t.h {
                    t.rgba[ty * t.w + tx] = surface[(SURFACE_H - 1 - sy as usize) * SURFACE_W + sx as usize];
                }
            }
        }
    }

    fn gl_fetch(&mut self, arr: &Array, i: u32, default: [f32; 4]) -> [f32; 4] {
        let comp = match arr.ty {
            0x1400 | 0x1401 => 1,
            0x1402 | 0x1403 => 2,
            _ => 4,
        };
        let stride = if arr.stride != 0 { arr.stride } else { arr.size * comp };
        let off = arr.ptr.wrapping_add(i.wrapping_mul(stride));
        let n = arr.size.min(4) as usize;
        let bytes = if arr.buffer != 0 {
            self.nano_gl
                .buffers
                .get(&arr.buffer)
                .and_then(|b| b.get(off as usize..off as usize + n * comp as usize).map(|s| s.to_vec()))
        } else {
            self.read_guest_bytes(off, n * comp as usize)
        };
        let Some(b) = bytes else { return default };
        let mut out = default;
        for (k, v) in out.iter_mut().enumerate().take(n) {
            let p = &b[k * comp as usize..];
            *v = match arr.ty {
                0x1400 => p[0] as i8 as f32,
                0x1401 => p[0] as f32,
                0x1402 => i16::from_le_bytes([p[0], p[1]]) as f32,
                0x1403 => u16::from_le_bytes([p[0], p[1]]) as f32,
                0x140c => fixed(u32::from_le_bytes([p[0], p[1], p[2], p[3]])),
                _ => flt(u32::from_le_bytes([p[0], p[1], p[2], p[3]])),
            };
        }
        out
    }

    fn gl_vertex(&mut self, i: u32, mvp: &Mat, tm: &Mat) -> Option<(Vert, [f32; 4])> {
        let vertex = self.nano_gl.vertex.clone();
        let p = self.gl_fetch(&vertex, i, [0., 0., 0., 1.]);
        let clip: Vec<f32> = (0..4).map(|r| (0..4).map(|k| mvp[k * 4 + r] * p[k]).sum()).collect();
        let color = if self.nano_gl.colors.enabled {
            let colors = self.nano_gl.colors.clone();
            let c = self.gl_fetch(&colors, i, [1.0; 4]);
            if colors.ty == 0x1401 {
                c.map(|v| v / 255.0)
            } else {
                c
            }
        } else {
            self.nano_gl.color
        };
        let tex = if self.nano_gl.texcoord[0].enabled {
            let tc = self.nano_gl.texcoord[0].clone();
            let t = self.gl_fetch(&tc, i, [0., 0., 0., 1.]);
            let s = (0..4).map(|k| tm[k * 4] * t[k]).sum::<f32>();
            let tt = (0..4).map(|k| tm[k * 4 + 1] * t[k]).sum::<f32>();
            [s, tt]
        } else {
            [0.0, 0.0]
        };
        Some((Vert { x: 0.0, y: 0.0, inv_w: 0.0, color, tex }, [clip[0], clip[1], clip[2], clip[3]]))
    }

    /// The EGL window surface is the screen buffer the frame pump handed the
    /// game at `app+0x38` (RGB565): PAC-MAN draws its sprites into it in
    /// software and erases it with `glClear`, so GL works on that memory.
    fn gl_surface_load(&mut self) {
        let fb = self.nano_fb[self.nano_fb_index];
        if fb == 0 {
            return;
        }
        if let Some(b) = self.read_guest_bytes(fb, SURFACE_W * SURFACE_H * 2) {
            for (dst, px) in self.nano_gl.surface.iter_mut().zip(b.chunks_exact(2)) {
                let v = u16::from_le_bytes([px[0], px[1]]);
                let (r, g, bl) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
                *dst = [(r << 3 | r >> 2) as u8, (g << 2 | g >> 4) as u8, (bl << 3 | bl >> 2) as u8, 255];
            }
        }
    }

    fn gl_surface_store(&mut self) {
        let fb = self.nano_fb[self.nano_fb_index];
        if fb == 0 {
            return;
        }
        let mut out = Vec::with_capacity(SURFACE_W * SURFACE_H * 2);
        for p in &self.nano_gl.surface {
            let v = ((p[0] as u16 >> 3) << 11) | ((p[1] as u16 >> 2) << 5) | (p[2] as u16 >> 3);
            out.extend_from_slice(&v.to_le_bytes());
        }
        self.write_guest_bytes(fb, &out);
    }

    fn gl_draw(&mut self, mode: u32, idx: &[u32]) {
        if !self.nano_gl.vertex.enabled || idx.is_empty() {
            return;
        }
        self.gl_surface_load();
        self.gl_draw_into_surface(mode, idx);
        self.gl_surface_store();
    }

    fn gl_draw_into_surface(&mut self, mode: u32, idx: &[u32]) {
        let mvp = mat_mul(self.nano_gl.projection.last().unwrap(), self.nano_gl.modelview.last().unwrap());
        let tm = *self.nano_gl.texture_m.last().unwrap();
        let [vx, vy, vw, vh] = self.nano_gl.viewport;
        let mut verts = Vec::with_capacity(idx.len());
        for &i in idx {
            let Some((mut v, c)) = self.gl_vertex(i, &mvp, &tm) else { return };
            let w = if c[3].abs() < 1e-6 { 1e-6 } else { c[3] };
            let (nx, ny) = (c[0] / w, c[1] / w);
            v.x = vx as f32 + (nx + 1.0) * 0.5 * vw as f32;
            v.y = SURFACE_H as f32 - (vy as f32 + (ny + 1.0) * 0.5 * vh as f32);
            v.inv_w = 1.0 / w;
            verts.push((v, w > 0.0));
        }
        self.nano_gl.drew = true;
        let tri = |s: &mut Self, a: usize, b: usize, c: usize| {
            if verts[a].1 && verts[b].1 && verts[c].1 {
                s.gl_triangle(&verts[a].0, &verts[b].0, &verts[c].0);
            }
        };
        match mode {
            4 => {
                for t in 0..verts.len() / 3 {
                    tri(self, t * 3, t * 3 + 1, t * 3 + 2);
                }
            }
            5 => {
                for t in 2..verts.len() {
                    if t % 2 == 0 {
                        tri(self, t - 2, t - 1, t);
                    } else {
                        tri(self, t - 1, t - 2, t);
                    }
                }
            }
            6 => {
                for t in 2..verts.len() {
                    tri(self, 0, t - 1, t);
                }
            }
            0 => {
                for v in &verts {
                    self.gl_plot(v.0.x as i32, v.0.y as i32, v.0.color);
                }
            }
            1..=3 => {
                let n = verts.len();
                let pairs: Vec<(usize, usize)> = match mode {
                    1 => (0..n / 2).map(|i| (2 * i, 2 * i + 1)).collect(),
                    2 => (0..n).map(|i| (i, (i + 1) % n)).collect(),
                    _ => (1..n).map(|i| (i - 1, i)).collect(),
                };
                for (a, b) in pairs {
                    let (p, q) = (verts[a].0, verts[b].0);
                    let steps = ((q.x - p.x).abs().max((q.y - p.y).abs()) as i32).max(1);
                    for s in 0..=steps {
                        let t = s as f32 / steps as f32;
                        self.gl_plot((p.x + (q.x - p.x) * t) as i32, (p.y + (q.y - p.y) * t) as i32, p.color);
                    }
                }
            }
            _ => {}
        }
    }

    fn gl_plot(&mut self, x: i32, y: i32, color: [f32; 4]) {
        if (0..SURFACE_W as i32).contains(&x) && (0..SURFACE_H as i32).contains(&y) {
            let i = y as usize * SURFACE_W + x as usize;
            let src = color.map(|v| v.clamp(0.0, 1.0));
            self.nano_gl.surface[i] = self.gl_blend(self.nano_gl.surface[i], src);
        }
    }

    fn gl_sample(t: &Texture, s: f32, tt: f32) -> [f32; 4] {
        if t.w == 0 || t.h == 0 {
            return [1.0; 4];
        }
        let wrap = |v: f32, n: usize, clamp: bool| -> usize {
            let f = if clamp { v.clamp(0.0, 1.0) * n as f32 } else { (v - v.floor()) * n as f32 };
            (f as usize).min(n - 1)
        };
        let (x, y) = (wrap(s, t.w, t.clamp_s), wrap(tt, t.h, t.clamp_t));
        let p = t.rgba[y * t.w + x];
        p.map(|v| v as f32 / 255.0)
    }

    fn gl_blend(&self, dst: [u8; 4], src: [f32; 4]) -> [u8; 4] {
        let g = &self.nano_gl;
        let d = dst.map(|v| v as f32 / 255.0);
        let out = if g.enabled.contains(&GL_BLEND) {
            let factor = |f: u32, i: usize| -> f32 {
                match f {
                    0 => 0.0,
                    1 => 1.0,
                    0x0300 => src[i],
                    0x0301 => 1.0 - src[i],
                    0x0302 => src[3],
                    0x0303 => 1.0 - src[3],
                    0x0304 => d[3],
                    0x0305 => 1.0 - d[3],
                    0x0306 => d[i],
                    0x0307 => 1.0 - d[i],
                    0x0308 => src[3].min(1.0 - d[3]),
                    _ => 1.0,
                }
            };
            let mut o = [0f32; 4];
            for i in 0..4 {
                o[i] = (src[i] * factor(g.blend.0, i) + d[i] * factor(g.blend.1, i)).clamp(0.0, 1.0);
            }
            o
        } else {
            src
        };
        out.map(|v| (v * 255.0 + 0.5) as u8)
    }

    fn gl_triangle(&mut self, a: &Vert, b: &Vert, c: &Vert) {
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area.abs() < 1e-6 {
            return;
        }
        let [sx, sy, sw, sh] = if self.nano_gl.enabled.contains(&GL_SCISSOR_TEST) {
            let [x, y, w, h] = self.nano_gl.scissor;
            [x, SURFACE_H as i32 - (y + h), w, h]
        } else {
            [0, 0, SURFACE_W as i32, SURFACE_H as i32]
        };
        let min_x = (a.x.min(b.x).min(c.x).floor() as i32).max(sx).max(0);
        let max_x = (a.x.max(b.x).max(c.x).ceil() as i32).min(sx + sw - 1).min(SURFACE_W as i32 - 1);
        let min_y = (a.y.min(b.y).min(c.y).floor() as i32).max(sy).max(0);
        let max_y = (a.y.max(b.y).max(c.y).ceil() as i32).min(sy + sh - 1).min(SURFACE_H as i32 - 1);
        if min_x > max_x || min_y > max_y {
            return;
        }
        let textured = self.nano_gl.tex2d[0];
        let tex = if textured {
            self.nano_gl.textures.get(&self.nano_gl.bound_tex[0]).cloned()
        } else {
            None
        };
        let env = self.nano_gl.tex_env[0];
        let env_color = self.nano_gl.env_color;
        let alpha_test = self.nano_gl.enabled.contains(&GL_ALPHA_TEST).then_some(self.nano_gl.alpha_func);
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                let w0 = ((b.x - fx) * (c.y - fy) - (c.x - fx) * (b.y - fy)) / area;
                let w1 = ((c.x - fx) * (a.y - fy) - (a.x - fx) * (c.y - fy)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
                    continue;
                }
                let iw = w0 * a.inv_w + w1 * b.inv_w + w2 * c.inv_w;
                let (p0, p1, p2) = (w0 * a.inv_w / iw, w1 * b.inv_w / iw, w2 * c.inv_w / iw);
                let mut col = [0f32; 4];
                for i in 0..4 {
                    col[i] = p0 * a.color[i] + p1 * b.color[i] + p2 * c.color[i];
                }
                if let Some(t) = &tex {
                    let s = p0 * a.tex[0] + p1 * b.tex[0] + p2 * c.tex[0];
                    let tt = p0 * a.tex[1] + p1 * b.tex[1] + p2 * c.tex[1];
                    let tc = Self::gl_sample(t, s, tt);
                    col = match env {
                        GL_REPLACE => tc,
                        GL_DECAL => {
                            let mut o = col;
                            for i in 0..3 {
                                o[i] = col[i] * (1.0 - tc[3]) + tc[i] * tc[3];
                            }
                            o
                        }
                        GL_ADD => [
                            (col[0] + tc[0]).min(1.0),
                            (col[1] + tc[1]).min(1.0),
                            (col[2] + tc[2]).min(1.0),
                            col[3] * tc[3],
                        ],
                        GL_BLEND_ENV => {
                            let mut o = [0f32; 4];
                            for i in 0..3 {
                                o[i] = col[i] * (1.0 - tc[i]) + env_color[i] * tc[i];
                            }
                            o[3] = col[3] * tc[3];
                            o
                        }
                        _ => [col[0] * tc[0], col[1] * tc[1], col[2] * tc[2], col[3] * tc[3]],
                    };
                }
                if let Some((func, ref_v)) = alpha_test {
                    let a = col[3];
                    let pass = match func {
                        0x0200 => false,
                        0x0201 => a < ref_v,
                        0x0202 => (a - ref_v).abs() < 1e-6,
                        0x0203 => a <= ref_v,
                        0x0204 => a > ref_v,
                        0x0205 => (a - ref_v).abs() >= 1e-6,
                        0x0206 => a >= ref_v,
                        _ => true,
                    };
                    if !pass {
                        continue;
                    }
                }
                let i = py as usize * SURFACE_W + px as usize;
                let src = col.map(|v| v.clamp(0.0, 1.0));
                self.nano_gl.surface[i] = self.gl_blend(self.nano_gl.surface[i], src);
            }
        }
    }
}
