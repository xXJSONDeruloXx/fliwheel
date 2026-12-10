//! The nano 3G / classic framework ABI ("platform 2" builds).
//!
//! A bundle's `Manifest.plist` names one executable per platform. The 5G build
//! (platform 1) imports `OpenGLES`(179) `miscTBD`(15) `Audio`(61) `Metadata`(152)
//! ...; the platform 2/3 build imports a different table, the one RetailOS
//! 1.1.3 on the nano 3G exports (chain of descriptors at `0x08a3a20c`):
//! `AsyncFileIO` 17, `Audio` 54, `DebugUtil` 5, `InputEvents` 2,
//! `MemoryAlloc` 3, `Metadata` 169, `miscTBD` 13, `OpenGLES` 170,
//! `Settings` 1, `SoundEffect` 42, `Users` 10.
//!
//! Where a nano entry is the same operation as a 5G one it is translated and
//! served by the existing handler. The translations come from matching the
//! code around every import call in both builds of the 49 titles that ship
//! both (a call site whose surrounding instructions are identical in the two
//! builds calls the same function), and from the nano firmware itself:
//! `MemoryAlloc` #0/#1/#2 wrap the eApp heap's allocate/free/reallocate, the
//! old `miscTBD` #0/#1/#2.
//!
//! `OpenGLES` on the nano is Vincent, the software OpenGL ES 1.1 Common
//! profile renderer (Hans-Martin Will), behind wrappers that fetch the GL
//! context and forward the arguments. Its export order follows the Khronos
//! `GLES/gl.h` lite block with each float variant before its fixed twin;
//! `glColor4ub` is absent and 26 extension entries are interleaved.

use super::Eapp;

/// Nano `OpenGLES` ordinal -> GL ES 1.1 function, from the header order
/// aligned against each wrapper's argument count. Inside runs of equal arity
/// the order is provisional until a title's arguments confirm it.
pub(super) const NANO_GL_NAMES: [&str; 170] = [
    "glActiveTexture", "glAlphaFunc", "glAlphaFuncx", "glBindBuffer", "glBindTexture", "glBlendFunc",
    "glBufferData", "glBufferSubData", "glClear", "glClearColor", "glClearColorx", "glClearDepthf",
    "glClearDepthx", "glClearStencil", "glClientActiveTexture", "glClipPlanef", "glClipPlanex", "glColor4f",
    "glColor4x", "glColorMask", "glColorPointer", "glCompressedTexImage2D", "glCompressedTexSubImage2D", "glCopyTexImage2D",
    "glCopyTexSubImage2D", "glCullFace", "glDeleteBuffers", "glDeleteTextures", "glDepthFunc", "glDepthMask",
    "glDepthRangef", "glDepthRangex", "glDisable", "glDisableClientState", "glDrawArrays", "glDrawElements",
    "glEnable", "glEnableClientState", "glFinish", "glFlush", "glFogf", "glFogx",
    "glFogfv", "glFogxv", "glFrontFace", "glFrustumf", "glFrustumx", "glGetBooleanv",
    "glGetBufferParameteriv", "glGetClipPlanef", "glGetClipPlanex", "glGenBuffers", "glGenTextures", "glGetError",
    "glGetFloatv", "glGetFixedv", "glGetIntegerv", "glGetLightfv", "glGetLightxv", "glGetMaterialfv",
    "glGetMaterialxv", "glGetPointerv", "glGetString", "glGetTexEnviv", "glGetTexEnvfv", "glGetTexEnvxv",
    "glGetTexParameteriv", "glGetTexParameterfv", "glGetTexParameterxv", "glHint", "glIsBuffer", "glIsEnabled",
    "glIsTexture", "glLightModelf", "glLightModelx", "glLightModelfv", "glLightModelxv", "glLightf",
    "glLightx", "glLightfv", "glLightxv", "glLineWidth", "glLineWidthx", "glLoadIdentity",
    "glLoadMatrixf", "glLoadMatrixx", "glLogicOp", "glMaterialf", "glMaterialx", "glMaterialfv",
    "glMaterialxv", "glMatrixMode", "glMultMatrixf", "glMultMatrixx", "glMultiTexCoord4f", "glMultiTexCoord4x",
    "glNormal3f", "glNormal3x", "glNormalPointer", "glOrthof", "glOrthox", "glPixelStorei",
    "glPointParameterf", "glPointParameterx", "glPointParameterfv", "glPointParameterxv", "glPointSize", "glPointSizex",
    "glPolygonOffset", "glPolygonOffsetx", "glPopMatrix", "glPushMatrix", "glReadPixels", "glRotatef",
    "glRotatex", "glSampleCoverage", "glSampleCoveragex", "glScalef", "glScalex", "glScissor",
    "glShadeModel", "glStencilFunc", "glStencilMask", "glStencilOp", "glTexCoordPointer", "ext125",
    "ext126", "glTexEnvi", "glTexEnvf", "glTexEnvx", "glTexEnviv", "glTexEnvfv",
    "glTexEnvxv", "glTexImage2D", "glTexParameteri", "glTexParameterf", "ext136", "ext137",
    "ext138", "glTexParameterx", "glTexParameteriv", "glTexParameterfv", "ext142", "ext143",
    "ext144", "glTexParameterxv", "ext146", "ext147", "ext148", "ext149",
    "glTexSubImage2D", "glTranslatef", "ext152", "glTranslatex", "ext154", "glVertexPointer",
    "ext156", "glViewport", "glPointSizePointerOES", "ext159", "ext160", "ext161",
    "ext162", "ext163", "ext164", "ext165", "ext166", "ext167",
    "ext168", "ext169",
];

const NANO_FB_BYTES: u32 = 320 * 240 * 2;

/// One entry of the iPod's own user list (`Users`). In guest memory a user
/// is the firmware's 0x20-byte object: name pointer at +0x04, two 10-byte
/// fields at +0x08 and +0x12 (the created / last-used stamps), id at +0x1c.
#[derive(Debug, Clone)]
pub(super) struct NanoUser {
    id: u16,
    name: String,
    addr: u32,
}

#[derive(Debug, Default)]
pub(super) struct NanoUsers {
    loaded: bool,
    users: Vec<NanoUser>,
    next_id: u16,
}

impl NanoUsers {
    /// System-wide, like the iPod's: `$FLIWHEEL_SAVE_ROOT/users.txt` for a
    /// test run, else beside `keys.txt` (`<data dir>/fliwheel/users.txt`).
    fn path() -> Option<std::path::PathBuf> {
        if let Some(root) = super::fliwheel_var_os("SAVE_ROOT") {
            return Some(std::path::PathBuf::from(root).join("users.txt"));
        }
        super::fairplay::KeyStore::default_path()
            .and_then(|p| p.parent().map(|d| d.join("users.txt")))
    }

    fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text: String = self.users.iter().map(|u| format!("{}\t{}\n", u.id, u.name)).collect();
        let _ = std::fs::write(path, text);
    }
}
const NANO_EGL_DISPLAY: u32 = 1;
const NANO_EGL_SURFACE: u32 = 1;

impl Eapp {
    /// Before every nano frame: the screen buffer the game draws into.
    ///
    /// The frame pump hands it over in the manager at `+0x38`: Brain
    /// Challenge's frame vector (`0x180481d8`) loads `[r0+0x38]` into its
    /// buffer swap (`0x180091c4`: `[0] = new, [4] = old`), draws 320x240
    /// RGB565 into it in software, and at its present (`0x18006ec8`) first
    /// copies the previous frame forward, then calls `eglSwapBuffers`. Two
    /// buffers alternate, as the swap expects.
    pub(super) fn nano_prepare_frame(&mut self) {
        if self.nano_fb[0] == 0 {
            self.nano_fb[0] = self.alloc_zeroed(NANO_FB_BYTES);
            self.nano_fb[1] = self.alloc_zeroed(NANO_FB_BYTES);
        }
        self.nano_fb_index ^= 1;
        let fb = self.nano_fb[self.nano_fb_index];
        if self.app_object != 0 && fb != 0 {
            self.write_guest_u32(self.app_object.wrapping_add(0x38), fb);
        }
    }

    /// End of a nano frame (`eglSwapBuffers`): show the buffer drawn into.
    fn nano_present(&mut self) {
        self.nano_frames_presented += 1;
        let fb = self.nano_fb[self.nano_fb_index];
        if fb == 0 {
            return;
        }
        let Some(bytes) = self.read_guest_bytes(fb, NANO_FB_BYTES as usize) else { return };
        let mut frame = self.render_state.lock().unwrap();
        for (dst, px) in frame.iter_mut().zip(bytes.chunks_exact(2)) {
            let v = u16::from_le_bytes([px[0], px[1]]) as u32;
            let r = (v >> 11) & 0x1f;
            let g = (v >> 5) & 0x3f;
            let b = v & 0x1f;
            *dst = 0xff00_0000 | ((r << 3 | r >> 2) << 16) | ((g << 2 | g >> 4) << 8) | (b << 3 | b >> 2);
        }
    }

    fn nano_user_object(&mut self, id: u16, name: &str) -> u32 {
        let obj = self.alloc_zeroed(0x20);
        let text = self.alloc_zeroed(name.len() as u32 + 1);
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        self.write_guest_bytes(text, &bytes);
        self.write_guest_u32(obj.wrapping_add(4), text);
        self.write_guest_bytes(obj.wrapping_add(0x1c), &id.to_le_bytes());
        obj
    }

    fn nano_users_load(&mut self) {
        if self.nano_users.loaded {
            return;
        }
        self.nano_users.loaded = true;
        let text = NanoUsers::path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        for line in text.lines() {
            let Some((id, name)) = line.split_once('\t') else { continue };
            let Ok(id) = id.trim().parse::<u16>() else { continue };
            let addr = self.nano_user_object(id, name);
            self.nano_users.users.push(NanoUser { id, name: name.to_string(), addr });
            self.nano_users.next_id = self.nano_users.next_id.max(id.wrapping_add(1));
        }
    }

    /// The iPod's user list, as RetailOS 1.1.3 implements it (`Users` table
    /// at `0x08a3ac24`; the list object at `[0x080e75a4()]+0x54`, its count at
    /// +0x58, the next id at +0x6c):
    /// #0 count, #1 user at index, #2 user with id, #3 remove, #4 create from
    /// a name, #5 name, #6/#7 copy the 10-byte stamps at +0x08/+0x12, #8 id,
    /// #9 rename.
    fn handle_nano_users(&mut self, ordinal: u32, args: [u32; 4]) -> Option<u32> {
        self.nano_users_load();
        let by_addr = |u: &Vec<NanoUser>, a: u32| u.iter().position(|x| x.addr == a && a != 0);
        Some(match ordinal {
            0 => self.nano_users.users.len() as u32,
            1 => self.nano_users.users.get(args[0] as usize).map_or(0, |u| u.addr),
            2 => self
                .nano_users
                .users
                .iter()
                .find(|u| u.id as u32 == args[0] & 0xffff)
                .map_or(0, |u| u.addr),
            3 => {
                if let Some(i) = by_addr(&self.nano_users.users, args[0]) {
                    self.nano_users.users.remove(i);
                    self.nano_users.save();
                }
                0
            }
            4 => {
                if args[0] == 0 {
                    return Some(0);
                }
                let name = self.try_read_c_string(args[0], 64).unwrap_or_default();
                let id = self.nano_users.next_id;
                self.nano_users.next_id = id.wrapping_add(1);
                let addr = self.nano_user_object(id, &name);
                log::info!(target: "EAPP_IMPORT", "nano Users: created {:?} id {}", name, id);
                self.nano_users.users.push(NanoUser { id, name, addr });
                self.nano_users.save();
                addr
            }
            5 => {
                if args[0] == 0 {
                    0
                } else {
                    self.read_guest_u32(args[0].wrapping_add(4)).unwrap_or(0)
                }
            }
            6 | 7 => {
                if args[0] != 0 {
                    let field = if ordinal == 6 { 8 } else { 0x12 };
                    let bytes = if args[1] != 0 {
                        self.read_guest_bytes(args[1].wrapping_add(field), 10).unwrap_or_else(|| vec![0; 10])
                    } else {
                        vec![0; 10]
                    };
                    self.write_guest_bytes(args[0], &bytes);
                }
                0
            }
            8 => {
                if args[0] == 0 {
                    0
                } else {
                    self.read_guest_bytes(args[0].wrapping_add(0x1c), 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as u32)
                }
            }
            9 => {
                if let Some(i) = by_addr(&self.nano_users.users, args[0]) {
                    let name = self.try_read_c_string(args[1], 64).unwrap_or_default();
                    let text = self.alloc_zeroed(name.len() as u32 + 1);
                    let mut bytes = name.as_bytes().to_vec();
                    bytes.push(0);
                    self.write_guest_bytes(text, &bytes);
                    self.write_guest_u32(args[0].wrapping_add(4), text);
                    self.nano_users.users[i].name = name;
                    self.nano_users.save();
                }
                0
            }
            _ => return None,
        })
    }

    /// Whether the image imports the nano table (only it has `MemoryAlloc`).
    pub(super) fn detect_nano_abi(modules: &[String]) -> bool {
        modules.iter().any(|m| m == "MemoryAlloc")
    }

    /// Serve one nano import. Returns `None` for an entry with no known
    /// equivalent yet (logged once, answered 0 by the caller).
    pub(super) fn handle_nano_import(&mut self, module: &str, ordinal: u32, pc: u32, lr: u32, args: [u32; 4]) -> Option<u32> {
        Some(match (module, ordinal) {
            ("AsyncFileIO", o) => self.handle_async_file_io_import(o, args),
            ("InputEvents", o) => self.handle_input_events_import(o, args),
            ("Settings", 0) => self.handle_settings_import(0, args),
            // The eApp heap: allocate, free, reallocate (0x082bb13c / 0x082b7fc0 / 0x082bb168).
            ("MemoryAlloc", o @ 0..=2) => self.handle_misc_import(o, args),
            ("DebugUtil", 4) => self.handle_misc_import(3, args),
            ("DebugUtil", _) => 0,
            ("miscTBD", o) => {
                let old = match o {
                    1 => 5,
                    2 => 6,
                    3 => 7,
                    5 => 12,
                    6 => 13,
                    8 => 14,
                    12 => 9,
                    _ => return None,
                };
                self.handle_misc_import(old, args)
            }
            // The game's own sound effects: the 5G `Audio` low ordinals.
            ("SoundEffect", o @ 0..=18) => self.handle_audio_import(o, pc, lr, args),
            ("SoundEffect", 39) => self.handle_audio_import(37, pc, lr, args),
            ("SoundEffect", 41) => self.handle_audio_import(39, pc, lr, args),
            // The iPod's music player.
            ("Audio", 14) => self.handle_audio_import(40, pc, lr, args),
            ("Audio", 15) => self.handle_audio_import(41, pc, lr, args),
            ("Audio", 24) => self.handle_audio_import(59, pc, lr, args),
            ("OpenGLES", o) => return self.handle_nano_gl(o, args),
            ("Users", o) => return self.handle_nano_users(o, args),
            _ => return None,
        })
    }

    fn handle_nano_gl(&mut self, ordinal: u32, args: [u32; 4]) -> Option<u32> {
        // The tail of the table is Vincent's EGL. Brain Challenge's present
        // (`0x18006ec8`): #163(), then #165(#140(EGL_DEFAULT_DISPLAY),
        // #160(EGL_DRAW)) -- eglGetDisplay, eglGetCurrentSurface,
        // eglSwapBuffers.
        let name = match ordinal {
            140 => "eglGetDisplay",
            160 => "eglGetCurrentSurface",
            163 => "eglWaitGL",
            165 => "eglSwapBuffers",
            o => NANO_GL_NAMES.get(o as usize).copied().unwrap_or("?"),
        };
        if super::env_os("FLIWHEEL_NANO_GL_TRACE").is_some() {
            log::info!(
                target: "EAPP_GL",
                "nano GL:{} {} r0={:#x} r1={:#x} r2={:#x} r3={:#x}",
                ordinal, name, args[0], args[1], args[2], args[3]
            );
        }
        match name {
            "glGenTextures" | "glGenBuffers" => {
                let (n, out) = (args[0], args[1]);
                for i in 0..n.min(256) {
                    self.nano_next_name += 1;
                    if out != 0 {
                        self.write_guest_u32(out.wrapping_add(i * 4), self.nano_next_name);
                    }
                }
                Some(0)
            }
            "glGetError" => Some(0),
            "eglGetDisplay" => Some(NANO_EGL_DISPLAY),
            "eglGetCurrentSurface" => Some(NANO_EGL_SURFACE),
            "eglWaitGL" => Some(1),
            "eglSwapBuffers" => {
                self.nano_present();
                Some(1)
            }
            _ => None,
        }
    }
}
