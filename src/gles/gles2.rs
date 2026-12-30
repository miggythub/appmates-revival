/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! OpenGL ES 2.0 context. Used both directly by the app and, with a tiny
//! fixed-function emulation, by the compositor and [super::present].
#![allow(clippy::all)]
#![allow(non_snake_case)]

use super::gles11_raw as gles11;
use super::gles11_raw::types::*;
use super::gles_generic::GLES;
use super::util::try_decode_pvrtc;
use super::GLESContext;
use crate::window::{GLContext, GLVersion, Window};
use std::ffi::{CStr, CString};
pub use touchHLE_gl_bindings::gles20;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether OpenGL ES 2.0 is used everywhere instead of 1.1.
pub static USE_ES2: AtomicBool = AtomicBool::new(false);
pub fn use_es2() -> bool {
    USE_ES2.load(Ordering::Relaxed)
}
/// Set while the app (rather than the compositor) is issuing GL calls.
pub static APP_CONTEXT_CURRENT: AtomicBool = AtomicBool::new(false);
/// Testing aid for slow software renderers: draw only every Nth frame.
pub static FRAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn skip_frame() -> bool {
    static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let n = *N.get_or_init(|| {
        std::env::var("TOUCHHLE_DRAW_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(1)
    });
    n > 1 && APP_CONTEXT_CURRENT.load(Ordering::Relaxed) && FRAME.load(Ordering::Relaxed) % n != 0
}
thread_local! {
    static SOFT_MAP: std::cell::RefCell<std::collections::HashMap<u32, Vec<u8>>> = Default::default();
}
/// Swap red and blue, since not every device can take BGRA.
unsafe fn bgra(p: *const GLvoid, w: GLsizei, h: GLsizei) -> Option<Vec<u8>> {
    if p.is_null() { return None; }
    let mut v = std::slice::from_raw_parts(p as *const u8, (w * h * 4) as usize).to_vec();
    for c in v.chunks_exact_mut(4) { c.swap(0, 2); }
    Some(v)
}
thread_local! { static SIZES: std::cell::RefCell<std::collections::HashMap<u32, Vec<(i32, i32, i32, u32, u32)>>> = std::cell::RefCell::default(); }
/// Debugging aid: remember what was uploaded to the bound texture.
unsafe fn note_upload(level: i32, w: i32, h: i32, format: u32) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("TOUCHHLE_DUMP").is_some()) { return; }
    let mut t = 0;
    gles20::GetIntegerv(gles20::TEXTURE_BINDING_2D, &mut t);
    let e = gles20::GetError();
    SIZES.with_borrow_mut(|m| {
        let v = m.entry(t as u32).or_default();
        if level == 0 { v.clear(); }
        v.push((w, h, level, format, e));
    });
}
/// Debugging aid: which draw call changes the pixel named in /tmp/thle_probe?
unsafe fn probe(count: i32) {
    use std::cell::Cell;
    thread_local! { static P: Cell<(i32, i32, [u8; 4], u32, u32)> = const { Cell::new((-1, 0, [0; 4], 0, 0)) }; }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("TOUCHHLE_DUMP").is_some()) || !APP_CONTEXT_CURRENT.load(Ordering::Relaxed) { return; }
    let mut p = P.get();
    let frame = FRAME.load(Ordering::Relaxed);
    if p.0 < 0 {
        if let Ok(s) = std::fs::read_to_string("/tmp/thle_tex") {
            let _ = std::fs::remove_file("/tmp/thle_tex");
            let mut old = 0;
            gles20::GetIntegerv(gles20::FRAMEBUFFER_BINDING, &mut old);
            let mut fb = 0;
            gles20::GenFramebuffers(1, &mut fb);
            gles20::BindFramebuffer(gles20::FRAMEBUFFER, fb);
            for t in s.split_whitespace().map(|x| x.parse::<u32>().unwrap()) {
                gles20::FramebufferTexture2D(gles20::FRAMEBUFFER, gles20::COLOR_ATTACHMENT0, gles20::TEXTURE_2D, t, 0);
                let st = gles20::CheckFramebufferStatus(gles20::FRAMEBUFFER);
                let size = SIZES.with_borrow(|m| m.get(&t).cloned());
                echo!("TEX {} status {:#x} uploads {:?}", t, st, size);
                if let Some((w, h, ..)) = size.as_ref().and_then(|v| v.first()) {
                    let mut px = vec![0u8; (*w * *h * 4) as usize];
                    gles20::ReadPixels(0, 0, *w, *h, gles20::RGBA, gles20::UNSIGNED_BYTE, px.as_mut_ptr() as *mut _);
                    let mut out = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
                    out.extend(px);
                    let _ = std::fs::write(format!("/tmp/tex{t}.pam"), out);
                }
            }
            gles20::BindFramebuffer(gles20::FRAMEBUFFER, old as _);
            gles20::DeleteFramebuffers(1, &fb);
        }
        let Ok(s) = std::fs::read_to_string("/tmp/thle_probe") else { return };
        let _ = std::fs::remove_file("/tmp/thle_probe");
        let v: Vec<i32> = s.split_whitespace().map(|x| x.parse().unwrap()).collect();
        p = (v[0], v[1], [0; 4], frame, 0);
        echo!("PROBE start");
        P.set(p);
    }
    if frame > p.3 && p.4 > 0 && p.4 < 5 { p.3 = frame; p.4 = 0; p.2 = [0; 4]; }
    let mut c = [0u8; 4];
    gles20::ReadPixels(p.0, p.1, 1, 1, gles20::RGBA, gles20::UNSIGNED_BYTE, c.as_mut_ptr() as *mut _);
    p.4 += 1;
    if c != p.2 {
        let (mut prog, mut at, mut fb) = (0, 0, 0);
        gles20::GetIntegerv(gles20::CURRENT_PROGRAM, &mut prog);
        gles20::GetIntegerv(gles20::ACTIVE_TEXTURE, &mut at);
        gles20::GetIntegerv(gles20::FRAMEBUFFER_BINDING, &mut fb);
        let mut t = Vec::new();
        for i in 0..4 {
            let (mut a, mut b) = (0, 0);
            gles20::ActiveTexture(gles20::TEXTURE0 + i);
            gles20::GetIntegerv(gles20::TEXTURE_BINDING_2D, &mut a);
            gles20::GetIntegerv(gles20::TEXTURE_BINDING_CUBE_MAP, &mut b);
            t.push((a, b));
        }
        gles20::ActiveTexture(at as _);
        let mut sh = [0u32; 2]; let mut n = 0;
        gles20::GetAttachedShaders(prog as _, 2, &mut n, sh.as_mut_ptr());
        echo!("PROBE draw {} fb {} count {} prog {} shaders {:?} tex {:?}: {:?} -> {:?}", p.4, fb, count, prog, sh, t, p.2, c);
        p.2 = c;
        for x in &sh[..n as usize] {
            let mut b = vec![0u8; 20000]; let mut l = 0;
            gles20::GetShaderSource(*x, 20000, &mut l, b.as_mut_ptr() as *mut _);
            let _ = std::fs::write(format!("/tmp/shader{}_{x}.txt", prog), &b[..l as usize]);
        }
        let mut n = 0;
        gles20::GetProgramiv(prog as _, gles20::ACTIVE_ATTRIBUTES, &mut n);
        for i in 0..n {
            let mut b = [0u8; 100]; let (mut l, mut sz, mut ty) = (0, 0, 0);
            gles20::GetActiveAttrib(prog as _, i as _, 100, &mut l, &mut sz, &mut ty, b.as_mut_ptr() as *mut _);
            let loc = gles20::GetAttribLocation(prog as _, b.as_ptr() as *const _);
            if loc < 0 { continue; }
            let mut v = [0; 6];
            for (k, e) in [gles20::VERTEX_ATTRIB_ARRAY_ENABLED, gles20::VERTEX_ATTRIB_ARRAY_SIZE, gles20::VERTEX_ATTRIB_ARRAY_TYPE, gles20::VERTEX_ATTRIB_ARRAY_STRIDE, gles20::VERTEX_ATTRIB_ARRAY_NORMALIZED, gles20::VERTEX_ATTRIB_ARRAY_BUFFER_BINDING].iter().enumerate() {
                gles20::GetVertexAttribiv(loc as _, *e, &mut v[k]);
            }
            let mut ptr = std::ptr::null_mut();
            gles20::GetVertexAttribPointerv(loc as _, gles20::VERTEX_ATTRIB_ARRAY_POINTER, &mut ptr);
            echo!("  attrib {} loc {} on/size/type/stride/norm/buf {:?} ptr {:?}", String::from_utf8_lossy(&b[..l as usize]), loc, v, ptr);
        }
        gles20::GetProgramiv(prog as _, gles20::ACTIVE_UNIFORMS, &mut n);
        for i in 0..n {
            let mut b = [0u8; 100]; let (mut l, mut sz, mut ty) = (0, 0, 0);
            gles20::GetActiveUniform(prog as _, i as _, 100, &mut l, &mut sz, &mut ty, b.as_mut_ptr() as *mut _);
            let loc = gles20::GetUniformLocation(prog as _, b.as_ptr() as *const _);
            let mut v = [0f32; 16];
            if ty == gles20::SAMPLER_2D { let mut q = 0; gles20::GetUniformiv(prog as _, loc, &mut q); v[0] = q as f32; } else { gles20::GetUniformfv(prog as _, loc, v.as_mut_ptr()); }
            echo!("  uniform {} {:x} {:?}", String::from_utf8_lossy(&b[..l as usize]), ty, &v[..if ty == gles20::FLOAT_MAT4 { 16 } else { 4 }]);
        }
    }
    if frame > p.3 { p.0 = -1; echo!("PROBE end"); }
    P.set(p);
}
static LOADED: AtomicBool = AtomicBool::new(false);

type Mat = [f32; 16];
const IDENT: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

struct Fixed {
    program: GLuint,
    u: [GLint; 5],
    color: [f32; 4],
    mats: [Mat; 3],
    mode: usize,
    textured: bool,
    tex_array: bool,
    ptrs: [(GLint, GLenum, GLsizei, *const GLvoid, GLuint); 2],
}

pub struct GLES2Context {
    gl_ctx: GLContext,
    fixed: Fixed,
}

unsafe fn compile(kind: GLenum, src: &str) -> GLuint {
    let sh = gles20::CreateShader(kind);
    let c = CString::new(src).unwrap();
    gles20::ShaderSource(sh, 1, &c.as_ptr(), std::ptr::null());
    gles20::CompileShader(sh);
    let mut ok = 0;
    gles20::GetShaderiv(sh, gles20::COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut buf = [0u8; 1024];
        gles20::GetShaderInfoLog(sh, 1023, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _);
        panic!("compositor shader: {}", String::from_utf8_lossy(&buf));
    }
    sh
}

impl Fixed {
    fn new() -> Self {
        Fixed {
            program: 0,
            u: [0; 5],
            color: [1.0; 4],
            mats: [IDENT; 3],
            mode: 0,
            textured: false,
            tex_array: false,
            ptrs: [(2, gles11::FLOAT, 0, std::ptr::null(), 0); 2],
        }
    }
    unsafe fn setup(&mut self) {
        if self.program == 0 {
            let v = compile(
                gles20::VERTEX_SHADER,
                "#version 100\nattribute vec4 p; attribute vec4 t; uniform mat4 mp; uniform mat4 mv; uniform mat4 mt; varying vec2 uv; void main(){ uv=(mt*vec4(t.xy,0.0,1.0)).xy; gl_Position=mp*(mv*vec4(p.xy,0.0,1.0)); }",
            );
            let f = compile(
                gles20::FRAGMENT_SHADER,
                "#version 100\nprecision mediump float; varying highp vec2 uv; uniform vec4 c; uniform sampler2D s; uniform float on; void main(){ gl_FragColor = c * mix(vec4(1.0), texture2D(s, uv), on); }",
            );
            let p = gles20::CreateProgram();
            gles20::AttachShader(p, v);
            gles20::AttachShader(p, f);
            gles20::BindAttribLocation(p, 0, c"p".as_ptr() as *const _);
            gles20::BindAttribLocation(p, 1, c"t".as_ptr() as *const _);
            gles20::LinkProgram(p);
            self.u = [c"mp", c"mv", c"mt", c"c", c"on"]
                .map(|n| gles20::GetUniformLocation(p, n.as_ptr() as *const _));
            self.program = p;
        }
        gles20::UseProgram(self.program);
        gles20::UniformMatrix4fv(self.u[0], 1, 0, self.mats[1].as_ptr());
        gles20::UniformMatrix4fv(self.u[1], 1, 0, self.mats[0].as_ptr());
        gles20::UniformMatrix4fv(self.u[2], 1, 0, self.mats[2].as_ptr());
        gles20::Uniform4fv(self.u[3], 1, self.color.as_ptr());
        gles20::Uniform1f(self.u[4], if self.textured { 1.0 } else { 0.0 });
        let mut old = 0;
        gles20::GetIntegerv(gles20::ARRAY_BUFFER_BINDING, &mut old);
        for (i, &(size, ty, stride, ptr, buf)) in self.ptrs.iter().enumerate() {
            if i == 1 && !self.tex_array {
                gles20::DisableVertexAttribArray(1);
                continue;
            }
            gles20::BindBuffer(gles20::ARRAY_BUFFER, buf);
            gles20::EnableVertexAttribArray(i as _);
            gles20::VertexAttribPointer(i as _, size, ty, 0, stride, ptr);
        }
        gles20::BindBuffer(gles20::ARRAY_BUFFER, old as _);
    }
}

impl GLES2Context {
    pub fn create(window: &mut Window) -> Result<Self, String> {
        let gl_ctx = window
            .create_gl_context(GLVersion::GLES20)
            .or_else(|_| window.create_gl_context(GLVersion::GL21Compat))?;
        Ok(Self {
            gl_ctx,
            fixed: Fixed::new(),
        })
    }
}
impl GLESContext for GLES2Context {
    fn description() -> &'static str {
        "OpenGL ES 2.0"
    }
    fn new(window: &mut Window) -> Result<Self, String> {
        Self::create(window)
    }
    fn make_current<'gl_ctx, 'win: 'gl_ctx>(
        &'gl_ctx mut self,
        window: &'win mut Window,
    ) -> Box<dyn GLES + 'gl_ctx> {
        APP_CONTEXT_CURRENT.store(true, Ordering::Relaxed);
        if !self.gl_ctx.is_current() {
            unsafe { window.make_gl_context_current(&self.gl_ctx) };
        }
        if !LOADED.swap(true, Ordering::Relaxed) {
            gles20::load_with(|s| window.gl_get_proc_address(s));
        }
        Box::new(GLES2 { fixed: &mut self.fixed })
    }
    unsafe fn make_current_unchecked_for_window<'gl_ctx>(
        &'gl_ctx mut self,
        make_current_fn: &mut dyn FnMut(&GLContext),
        loader_fn: &mut dyn FnMut(&'static str) -> *const std::ffi::c_void,
    ) -> Box<dyn GLES + 'gl_ctx> {
        APP_CONTEXT_CURRENT.store(false, Ordering::Relaxed);
        if !self.gl_ctx.is_current() {
            make_current_fn(&self.gl_ctx);
        }
        if !LOADED.swap(true, Ordering::Relaxed) {
            gles20::load_with(loader_fn);
        }
        Box::new(GLES2 { fixed: &mut self.fixed })
    }
}

pub struct GLES2<'a> {
    fixed: &'a mut Fixed,
}
impl GLES2<'_> {
    unsafe fn no_program(&self) -> bool {
        // Compositor textures have no mipmaps in this implementation.
        !super::gles2::APP_CONTEXT_CURRENT.load(Ordering::Relaxed)
    }
    unsafe fn prep(&mut self) {
        // The app always has a program bound when it draws. The compositor
        // context never sees any program except ours.
        let mut p = 0;
        gles20::GetIntegerv(gles20::CURRENT_PROGRAM, &mut p);
        if p == 0 || p as GLuint == self.fixed.program {
            self.fixed.setup();
        }
    }
}

impl GLES for GLES2<'_> {
    fn is_es2(&self) -> bool {
        true
    }
    unsafe fn driver_description(&self) -> String {
        let s = |n| CStr::from_ptr(gles20::GetString(n) as *const _).to_string_lossy().into_owned();
        format!("{} / {} / {}", s(gles20::VERSION), s(gles20::VENDOR), s(gles20::RENDERER))
    }
    unsafe fn Enable(&mut self, cap: GLenum) {
        match cap {
            gles11::TEXTURE_2D => self.fixed.textured = true,
            gles20::BLEND | gles20::CULL_FACE | gles20::DEPTH_TEST | gles20::DITHER
            | gles20::POLYGON_OFFSET_FILL | gles20::SAMPLE_ALPHA_TO_COVERAGE
            | gles20::SAMPLE_COVERAGE | gles20::SCISSOR_TEST | gles20::STENCIL_TEST => gles20::Enable(cap),
            _ => log_once!("ES2: Enable of unknown capability"),
        }
    }
    unsafe fn Disable(&mut self, cap: GLenum) {
        match cap {
            gles11::TEXTURE_2D => self.fixed.textured = false,
            gles20::BLEND | gles20::CULL_FACE | gles20::DEPTH_TEST | gles20::DITHER
            | gles20::POLYGON_OFFSET_FILL | gles20::SAMPLE_ALPHA_TO_COVERAGE
            | gles20::SAMPLE_COVERAGE | gles20::SCISSOR_TEST | gles20::STENCIL_TEST => gles20::Disable(cap),
            _ => log_once!("ES2: Disable of unknown capability"),
        }
    }
    unsafe fn EnableClientState(&mut self, a: GLenum) {
        if a == gles11::TEXTURE_COORD_ARRAY { self.fixed.tex_array = true; }
    }
    unsafe fn DisableClientState(&mut self, a: GLenum) {
        if a == gles11::TEXTURE_COORD_ARRAY { self.fixed.tex_array = false; }
    }
    unsafe fn Color4f(&mut self, r: GLfloat, g: GLfloat, b: GLfloat, a: GLfloat) {
        self.fixed.color = [r, g, b, a];
    }
    unsafe fn VertexPointer(&mut self, size: GLint, ty: GLenum, stride: GLsizei, p: *const GLvoid) {
        let mut b = 0;
        gles20::GetIntegerv(gles20::ARRAY_BUFFER_BINDING, &mut b);
        self.fixed.ptrs[0] = (size, ty, stride, p, b as _);
    }
    unsafe fn TexCoordPointer(&mut self, size: GLint, ty: GLenum, stride: GLsizei, p: *const GLvoid) {
        let mut b = 0;
        gles20::GetIntegerv(gles20::ARRAY_BUFFER_BINDING, &mut b);
        self.fixed.ptrs[1] = (size, ty, stride, p, b as _);
    }
    unsafe fn DrawArrays(&mut self, mode: GLenum, first: GLint, count: GLsizei) {
        if skip_frame() { return; }
        self.prep();
        gles20::DrawArrays(mode, first, count)
    }
    unsafe fn DrawElements(&mut self, mode: GLenum, count: GLsizei, ty: GLenum, i: *const GLvoid) {
        if skip_frame() { return; }
        self.prep();
        gles20::DrawElements(mode, count, ty, i);
        probe(count);
    }
    unsafe fn TexParameteri(&mut self, target: GLenum, pname: GLenum, param: GLint) {
        if pname == gles11::GENERATE_MIPMAP { return; }
        let param = if target == gles20::TEXTURE_2D && pname == gles20::TEXTURE_MIN_FILTER
            && param == gles20::LINEAR_MIPMAP_LINEAR as GLint
            && self.no_program()
        { gles20::LINEAR as GLint } else { param };
        gles20::TexParameteri(target, pname, param)
    }
    unsafe fn CompressedTexImage2D(&mut self, target: GLenum, level: GLint, internalformat: GLenum, width: GLsizei, height: GLsizei, border: GLint, image_size: GLsizei, data: *const GLvoid) {
        let slice = std::slice::from_raw_parts(data.cast::<u8>(), image_size as usize);
        if try_decode_pvrtc(self, target, level, internalformat, width, height, border, slice) {
            return;
        }
        gles20::CompressedTexImage2D(target, level, internalformat, width, height, border, image_size, data);
        note_upload(level, width, height, internalformat);
    }
    unsafe fn MatrixMode(&mut self, mode: GLenum) {
        self.fixed.mode = match mode { gles11::MODELVIEW => 0, gles11::PROJECTION => 1, _ => 2 };
    }
    unsafe fn LoadIdentity(&mut self) { self.fixed.mats[self.fixed.mode] = IDENT; }
    unsafe fn LoadMatrixf(&mut self, m: *const GLfloat) {
        self.fixed.mats[self.fixed.mode] = *(m as *const Mat);
    }
    unsafe fn RenderbufferStorageOES(&mut self, target: GLenum, fmt: GLenum, w: GLsizei, h: GLsizei) {
        gles20::RenderbufferStorage(target, fmt, w, h);
        if gles20::GetError() != 0 {
            // Not every device can do this format.
            let alt = match fmt { gles11::RGBA8_OES => gles20::RGB565, 0x81A6 | 0x88F0 => gles20::DEPTH_COMPONENT16, f => f };
            log!("RenderbufferStorage: format {:#x} not supported, using {:#x}", fmt, alt);
            gles20::RenderbufferStorage(target, alt, w, h);
        }
    }
    unsafe fn MapBufferOES(&mut self, t: GLenum, a: GLenum) -> *mut GLvoid {
        if gles20::MapBufferOES::is_loaded() {
            return gles20::MapBufferOES(t, a) as *mut _;
        }
        let (mut id, mut size) = (0, 0);
        gles20::GetIntegerv(if t == gles20::ARRAY_BUFFER { gles20::ARRAY_BUFFER_BINDING } else { gles20::ELEMENT_ARRAY_BUFFER_BINDING }, &mut id);
        gles20::GetBufferParameteriv(t, gles20::BUFFER_SIZE, &mut size);
        SOFT_MAP.with_borrow_mut(|m| {
            let v = m.entry(id as u32).or_default();
            v.resize(size.max(1) as usize, 0);
            v.as_mut_ptr() as *mut _
        })
    }
    unsafe fn UnmapBufferOES(&mut self, t: GLenum) -> GLboolean {
        if gles20::MapBufferOES::is_loaded() {
            return gles20::UnmapBufferOES(t);
        }
        let (mut id, mut size) = (0, 0);
        gles20::GetIntegerv(if t == gles20::ARRAY_BUFFER { gles20::ARRAY_BUFFER_BINDING } else { gles20::ELEMENT_ARRAY_BUFFER_BINDING }, &mut id);
        gles20::GetBufferParameteriv(t, gles20::BUFFER_SIZE, &mut size);
        SOFT_MAP.with_borrow(|m| {
            if let Some(v) = m.get(&(id as u32)) {
                gles20::BufferSubData(t, 0, (size as usize).min(v.len()) as _, v.as_ptr() as *const _);
            }
        });
        1
    }
    unsafe fn GetError(&mut self) -> GLenum { gles20::GetError() }
    unsafe fn IsEnabled(&mut self, cap: GLenum) -> GLboolean { gles20::IsEnabled(cap) }
    unsafe fn ClientActiveTexture(&mut self, texture: GLenum) { let _ = (texture,); log_once!("ES2: ignored glClientActiveTexture"); }
    unsafe fn GetBooleanv(&mut self, pname: GLenum, params: *mut GLboolean) { gles20::GetBooleanv(pname, params) }
    unsafe fn GetFloatv(&mut self, pname: GLenum, params: *mut GLfloat) { gles20::GetFloatv(pname, params) }
    unsafe fn GetIntegerv(&mut self, pname: GLenum, params: *mut GLint) { gles20::GetIntegerv(pname, params) }
    unsafe fn GetTexEnviv(&mut self, target: GLenum, pname: GLenum, params: *mut GLint) { let _ = (target, pname, params,); log_once!("ES2: ignored glGetTexEnviv"); }
    unsafe fn GetTexEnvfv(&mut self, target: GLenum, pname: GLenum, params: *mut GLfloat) { let _ = (target, pname, params,); log_once!("ES2: ignored glGetTexEnvfv"); }
    unsafe fn GetPointerv(&mut self, pname: GLenum, params: *mut *const GLvoid) { let _ = (pname, params,); log_once!("ES2: ignored glGetPointerv"); }
    unsafe fn Hint(&mut self, target: GLenum, mode: GLenum) { let _ = (target, mode,); log_once!("ES2: ignored glHint"); }
    unsafe fn Finish(&mut self) { gles20::Finish() }
    unsafe fn Flush(&mut self) { gles20::Flush() }
    unsafe fn GetString(&mut self, name: GLenum) -> *const GLubyte { gles20::GetString(name) }
    unsafe fn AlphaFunc(&mut self, func: GLenum, ref_: GLclampf) { let _ = (func, ref_,); log_once!("ES2: ignored glAlphaFunc"); }
    unsafe fn AlphaFuncx(&mut self, func: GLenum, ref_: GLclampx) { let _ = (func, ref_,); log_once!("ES2: ignored glAlphaFuncx"); }
    unsafe fn BlendFunc(&mut self, sfactor: GLenum, dfactor: GLenum) { gles20::BlendFunc(sfactor, dfactor) }
    unsafe fn BlendEquationOES(&mut self, mode: GLenum) { gles20::BlendEquation(mode) }
    unsafe fn ColorMask(&mut self, red: GLboolean, green: GLboolean, blue: GLboolean, alpha: GLboolean) { gles20::ColorMask(red, green, blue, alpha) }
    unsafe fn ClipPlanef(&mut self, plane: GLenum, equation: *const GLfloat) { let _ = (plane, equation,); log_once!("ES2: ignored glClipPlanef"); }
    unsafe fn ClipPlanex(&mut self, plane: GLenum, equation: *const GLfixed) { let _ = (plane, equation,); log_once!("ES2: ignored glClipPlanex"); }
    unsafe fn CullFace(&mut self, mode: GLenum) { gles20::CullFace(mode) }
    unsafe fn DepthFunc(&mut self, func: GLenum) { gles20::DepthFunc(func) }
    unsafe fn DepthMask(&mut self, flag: GLboolean) { gles20::DepthMask(flag) }
    unsafe fn DepthRangef(&mut self, near: GLclampf, far: GLclampf) { gles20::DepthRangef(near, far) }
    unsafe fn DepthRangex(&mut self, near: GLclampx, far: GLclampx) { let _ = (near, far,); log_once!("ES2: ignored glDepthRangex"); }
    unsafe fn FrontFace(&mut self, mode: GLenum) { gles20::FrontFace(mode) }
    unsafe fn PolygonOffset(&mut self, factor: GLfloat, units: GLfloat) { gles20::PolygonOffset(factor, units) }
    unsafe fn PolygonOffsetx(&mut self, factor: GLfixed, units: GLfixed) { let _ = (factor, units,); log_once!("ES2: ignored glPolygonOffsetx"); }
    unsafe fn SampleCoverage(&mut self, value: GLclampf, invert: GLboolean) { gles20::SampleCoverage(value, invert) }
    unsafe fn SampleCoveragex(&mut self, value: GLclampx, invert: GLboolean) { let _ = (value, invert,); log_once!("ES2: ignored glSampleCoveragex"); }
    unsafe fn ShadeModel(&mut self, mode: GLenum) { let _ = (mode,); log_once!("ES2: ignored glShadeModel"); }
    unsafe fn Scissor(&mut self, x: GLint, y: GLint, width: GLsizei, height: GLsizei) { gles20::Scissor(x, y, width, height) }
    unsafe fn Viewport(&mut self, x: GLint, y: GLint, width: GLsizei, height: GLsizei) { gles20::Viewport(x, y, width, height) }
    unsafe fn LineWidth(&mut self, val: GLfloat) { gles20::LineWidth(val) }
    unsafe fn LineWidthx(&mut self, val: GLfixed) { let _ = (val,); log_once!("ES2: ignored glLineWidthx"); }
    unsafe fn StencilFunc(&mut self, func: GLenum, ref_: GLint, mask: GLuint) { gles20::StencilFunc(func, ref_, mask) }
    unsafe fn StencilOp(&mut self, sfail: GLenum, dpfail: GLenum, dppass: GLenum) { gles20::StencilOp(sfail, dpfail, dppass) }
    unsafe fn StencilMask(&mut self, mask: GLuint) { gles20::StencilMask(mask) }
    unsafe fn LogicOp(&mut self, opcode: GLenum) { let _ = (opcode,); log_once!("ES2: ignored glLogicOp"); }
    unsafe fn PointSize(&mut self, size: GLfloat) { let _ = (size,); log_once!("ES2: ignored glPointSize"); }
    unsafe fn PointSizex(&mut self, size: GLfixed) { let _ = (size,); log_once!("ES2: ignored glPointSizex"); }
    unsafe fn PointParameterf(&mut self, pname: GLenum, param: GLfloat) { let _ = (pname, param,); log_once!("ES2: ignored glPointParameterf"); }
    unsafe fn PointParameterx(&mut self, pname: GLenum, param: GLfixed) { let _ = (pname, param,); log_once!("ES2: ignored glPointParameterx"); }
    unsafe fn PointParameterfv(&mut self, pname: GLenum, params: *const GLfloat) { let _ = (pname, params,); log_once!("ES2: ignored glPointParameterfv"); }
    unsafe fn PointParameterxv(&mut self, pname: GLenum, params: *const GLfixed) { let _ = (pname, params,); log_once!("ES2: ignored glPointParameterxv"); }
    unsafe fn Fogf(&mut self, pname: GLenum, param: GLfloat) { let _ = (pname, param,); log_once!("ES2: ignored glFogf"); }
    unsafe fn Fogx(&mut self, pname: GLenum, param: GLfixed) { let _ = (pname, param,); log_once!("ES2: ignored glFogx"); }
    unsafe fn Fogfv(&mut self, pname: GLenum, params: *const GLfloat) { let _ = (pname, params,); log_once!("ES2: ignored glFogfv"); }
    unsafe fn Fogxv(&mut self, pname: GLenum, params: *const GLfixed) { let _ = (pname, params,); log_once!("ES2: ignored glFogxv"); }
    unsafe fn Lightf(&mut self, light: GLenum, pname: GLenum, param: GLfloat) { let _ = (light, pname, param,); log_once!("ES2: ignored glLightf"); }
    unsafe fn Lightx(&mut self, light: GLenum, pname: GLenum, param: GLfixed) { let _ = (light, pname, param,); log_once!("ES2: ignored glLightx"); }
    unsafe fn Lightfv(&mut self, light: GLenum, pname: GLenum, params: *const GLfloat) { let _ = (light, pname, params,); log_once!("ES2: ignored glLightfv"); }
    unsafe fn Lightxv(&mut self, light: GLenum, pname: GLenum, params: *const GLfixed) { let _ = (light, pname, params,); log_once!("ES2: ignored glLightxv"); }
    unsafe fn LightModelf(&mut self, pname: GLenum, param: GLfloat) { let _ = (pname, param,); log_once!("ES2: ignored glLightModelf"); }
    unsafe fn LightModelx(&mut self, pname: GLenum, param: GLfixed) { let _ = (pname, param,); log_once!("ES2: ignored glLightModelx"); }
    unsafe fn LightModelfv(&mut self, pname: GLenum, params: *const GLfloat) { let _ = (pname, params,); log_once!("ES2: ignored glLightModelfv"); }
    unsafe fn LightModelxv(&mut self, pname: GLenum, params: *const GLfixed) { let _ = (pname, params,); log_once!("ES2: ignored glLightModelxv"); }
    unsafe fn Materialf(&mut self, face: GLenum, pname: GLenum, param: GLfloat) { let _ = (face, pname, param,); log_once!("ES2: ignored glMaterialf"); }
    unsafe fn Materialx(&mut self, face: GLenum, pname: GLenum, param: GLfixed) { let _ = (face, pname, param,); log_once!("ES2: ignored glMaterialx"); }
    unsafe fn Materialfv(&mut self, face: GLenum, pname: GLenum, params: *const GLfloat) { let _ = (face, pname, params,); log_once!("ES2: ignored glMaterialfv"); }
    unsafe fn Materialxv(&mut self, face: GLenum, pname: GLenum, params: *const GLfixed) { let _ = (face, pname, params,); log_once!("ES2: ignored glMaterialxv"); }
    unsafe fn IsBuffer(&mut self, buffer: GLuint) -> GLboolean { gles20::IsBuffer(buffer) }
    unsafe fn GenBuffers(&mut self, n: GLsizei, buffers: *mut GLuint) { gles20::GenBuffers(n, buffers) }
    unsafe fn DeleteBuffers(&mut self, n: GLsizei, buffers: *const GLuint) { gles20::DeleteBuffers(n, buffers) }
    unsafe fn BindBuffer(&mut self, target: GLenum, buffer: GLuint) { gles20::BindBuffer(target, buffer) }
    unsafe fn BufferData(&mut self, target: GLenum, size: GLsizeiptr, data: *const GLvoid, usage: GLenum) { gles20::BufferData(target, size, data, usage) }
    unsafe fn BufferSubData(&mut self, target: GLenum, offset: GLintptr, size: GLsizeiptr, data: *const GLvoid) { gles20::BufferSubData(target, offset, size, data) }
    unsafe fn Color4x(&mut self, red: GLfixed, green: GLfixed, blue: GLfixed, alpha: GLfixed) { let _ = (red, green, blue, alpha,); log_once!("ES2: ignored glColor4x"); }
    unsafe fn Color4ub(&mut self, red: GLubyte, green: GLubyte, blue: GLubyte, alpha: GLubyte) { let _ = (red, green, blue, alpha,); log_once!("ES2: ignored glColor4ub"); }
    unsafe fn Normal3f(&mut self, nx: GLfloat, ny: GLfloat, nz: GLfloat) { let _ = (nx, ny, nz,); log_once!("ES2: ignored glNormal3f"); }
    unsafe fn Normal3x(&mut self, nx: GLfixed, ny: GLfixed, nz: GLfixed) { let _ = (nx, ny, nz,); log_once!("ES2: ignored glNormal3x"); }
    unsafe fn ColorPointer(&mut self, size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid) { let _ = (size, type_, stride, pointer,); log_once!("ES2: ignored glColorPointer"); }
    unsafe fn NormalPointer(&mut self, type_: GLenum, stride: GLsizei, pointer: *const GLvoid) { let _ = (type_, stride, pointer,); log_once!("ES2: ignored glNormalPointer"); }
    unsafe fn Clear(&mut self, mask: GLbitfield) { if skip_frame() { return; } gles20::Clear(mask) }
    unsafe fn ClearColor(&mut self, red: GLclampf, green: GLclampf, blue: GLclampf, alpha: GLclampf) { gles20::ClearColor(red, green, blue, alpha) }
    unsafe fn ClearColorx(&mut self, red: GLclampx, green: GLclampx, blue: GLclampx, alpha: GLclampx) { let _ = (red, green, blue, alpha,); log_once!("ES2: ignored glClearColorx"); }
    unsafe fn ClearDepthf(&mut self, depth: GLclampf) { gles20::ClearDepthf(depth) }
    unsafe fn ClearDepthx(&mut self, depth: GLclampx) { let _ = (depth,); log_once!("ES2: ignored glClearDepthx"); }
    unsafe fn ClearStencil(&mut self, s: GLint) { gles20::ClearStencil(s) }
    unsafe fn PixelStorei(&mut self, pname: GLenum, param: GLint) { gles20::PixelStorei(pname, param) }
    unsafe fn ReadPixels(&mut self, x: GLint, y: GLint, width: GLsizei, height: GLsizei, format: GLenum, type_: GLenum, pixels: *mut GLvoid) { gles20::ReadPixels(x, y, width, height, format, type_, pixels) }
    unsafe fn GenTextures(&mut self, n: GLsizei, textures: *mut GLuint) { gles20::GenTextures(n, textures) }
    unsafe fn DeleteTextures(&mut self, n: GLsizei, textures: *const GLuint) { gles20::DeleteTextures(n, textures) }
    unsafe fn ActiveTexture(&mut self, texture: GLenum) { gles20::ActiveTexture(texture) }
    unsafe fn IsTexture(&mut self, texture: GLuint) -> GLboolean { gles20::IsTexture(texture) }
    unsafe fn BindTexture(&mut self, target: GLenum, texture: GLuint) { gles20::BindTexture(target, texture) }
    unsafe fn TexParameterf(&mut self, target: GLenum, pname: GLenum, param: GLfloat) { gles20::TexParameterf(target, pname, param) }
    unsafe fn TexParameterx(&mut self, target: GLenum, pname: GLenum, param: GLfixed) { let _ = (target, pname, param,); log_once!("ES2: ignored glTexParameterx"); }
    unsafe fn TexParameteriv(&mut self, target: GLenum, pname: GLenum, params: *const GLint) { gles20::TexParameteriv(target, pname, params) }
    unsafe fn TexParameterfv(&mut self, target: GLenum, pname: GLenum, params: *const GLfloat) { gles20::TexParameterfv(target, pname, params) }
    unsafe fn TexParameterxv(&mut self, target: GLenum, pname: GLenum, params: *const GLfixed) { let _ = (target, pname, params,); log_once!("ES2: ignored glTexParameterxv"); }
    unsafe fn TexImage2D(&mut self, target: GLenum, level: GLint, internalformat: GLint, width: GLsizei, height: GLsizei, border: GLint, format: GLenum, type_: GLenum, pixels: *const GLvoid) {
        if format == gles11::BGRA_EXT && type_ == gles20::UNSIGNED_BYTE {
            let v = bgra(pixels, width, height);
            let p = v.as_ref().map_or(std::ptr::null(), |v| v.as_ptr() as *const GLvoid);
            gles20::TexImage2D(target, level, gles20::RGBA as _, width, height, border, gles20::RGBA, type_, p);
            return note_upload(level, width, height, format);
        }
        // ES 2.0 wants these two to be the same.
        let internalformat = if internalformat as GLenum != format { format as GLint } else { internalformat };
        gles20::TexImage2D(target, level, internalformat, width, height, border, format, type_, pixels);
        note_upload(level, width, height, format);
    }
    unsafe fn TexSubImage2D(&mut self, target: GLenum, level: GLint, xoffset: GLint, yoffset: GLint, width: GLsizei, height: GLsizei, format: GLenum, type_: GLenum, pixels: *const GLvoid) {
        if format == gles11::BGRA_EXT && type_ == gles20::UNSIGNED_BYTE {
            if let Some(v) = bgra(pixels, width, height) {
                gles20::TexSubImage2D(target, level, xoffset, yoffset, width, height, gles20::RGBA, type_, v.as_ptr() as *const _);
            }
            return;
        }
        gles20::TexSubImage2D(target, level, xoffset, yoffset, width, height, format, type_, pixels)
    }
    unsafe fn CopyTexImage2D(&mut self, target: GLenum, level: GLint, internalformat: GLenum, x: GLint, y: GLint, width: GLsizei, height: GLsizei, border: GLint) { gles20::CopyTexImage2D(target, level, internalformat, x, y, width, height, border) }
    unsafe fn CopyTexSubImage2D(&mut self, target: GLenum, level: GLint, xoffset: GLint, yoffset: GLint, x: GLint, y: GLint, width: GLsizei, height: GLsizei) { gles20::CopyTexSubImage2D(target, level, xoffset, yoffset, x, y, width, height) }
    unsafe fn TexEnvf(&mut self, target: GLenum, pname: GLenum, param: GLfloat) { let _ = (target, pname, param,); log_once!("ES2: ignored glTexEnvf"); }
    unsafe fn TexEnvx(&mut self, target: GLenum, pname: GLenum, param: GLfixed) { let _ = (target, pname, param,); log_once!("ES2: ignored glTexEnvx"); }
    unsafe fn TexEnvi(&mut self, target: GLenum, pname: GLenum, param: GLint) { let _ = (target, pname, param,); log_once!("ES2: ignored glTexEnvi"); }
    unsafe fn TexEnvfv(&mut self, target: GLenum, pname: GLenum, params: *const GLfloat) { let _ = (target, pname, params,); log_once!("ES2: ignored glTexEnvfv"); }
    unsafe fn TexEnvxv(&mut self, target: GLenum, pname: GLenum, params: *const GLfixed) { let _ = (target, pname, params,); log_once!("ES2: ignored glTexEnvxv"); }
    unsafe fn TexEnviv(&mut self, target: GLenum, pname: GLenum, params: *const GLint) { let _ = (target, pname, params,); log_once!("ES2: ignored glTexEnviv"); }
    unsafe fn MultiTexCoord4f(&mut self, target: GLenum, s: GLfloat, t: GLfloat, r: GLfloat, q: GLfloat) { let _ = (target, s, t, r, q,); log_once!("ES2: ignored glMultiTexCoord4f"); }
    unsafe fn MultiTexCoord4x(&mut self, target: GLenum, s: GLfixed, t: GLfixed, r: GLfixed, q: GLfixed) { let _ = (target, s, t, r, q,); log_once!("ES2: ignored glMultiTexCoord4x"); }
    unsafe fn LoadMatrixx(&mut self, m: *const GLfixed) { let _ = (m,); log_once!("ES2: ignored glLoadMatrixx"); }
    unsafe fn MultMatrixf(&mut self, m: *const GLfloat) { let _ = (m,); log_once!("ES2: ignored glMultMatrixf"); }
    unsafe fn MultMatrixx(&mut self, m: *const GLfixed) { let _ = (m,); log_once!("ES2: ignored glMultMatrixx"); }
    unsafe fn PushMatrix(&mut self) { let _ = (); log_once!("ES2: ignored glPushMatrix"); }
    unsafe fn PopMatrix(&mut self) { let _ = (); log_once!("ES2: ignored glPopMatrix"); }
    unsafe fn Orthof(&mut self, left: GLfloat, right: GLfloat, bottom: GLfloat, top: GLfloat, near: GLfloat, far: GLfloat) { let _ = (left, right, bottom, top, near, far,); log_once!("ES2: ignored glOrthof"); }
    unsafe fn Orthox(&mut self, left: GLfixed, right: GLfixed, bottom: GLfixed, top: GLfixed, near: GLfixed, far: GLfixed) { let _ = (left, right, bottom, top, near, far,); log_once!("ES2: ignored glOrthox"); }
    unsafe fn Frustumf(&mut self, left: GLfloat, right: GLfloat, bottom: GLfloat, top: GLfloat, near: GLfloat, far: GLfloat) { let _ = (left, right, bottom, top, near, far,); log_once!("ES2: ignored glFrustumf"); }
    unsafe fn Frustumx(&mut self, left: GLfixed, right: GLfixed, bottom: GLfixed, top: GLfixed, near: GLfixed, far: GLfixed) { let _ = (left, right, bottom, top, near, far,); log_once!("ES2: ignored glFrustumx"); }
    unsafe fn Rotatef(&mut self, angle: GLfloat, x: GLfloat, y: GLfloat, z: GLfloat) { let _ = (angle, x, y, z,); log_once!("ES2: ignored glRotatef"); }
    unsafe fn Rotatex(&mut self, angle: GLfixed, x: GLfixed, y: GLfixed, z: GLfixed) { let _ = (angle, x, y, z,); log_once!("ES2: ignored glRotatex"); }
    unsafe fn Scalef(&mut self, x: GLfloat, y: GLfloat, z: GLfloat) { let _ = (x, y, z,); log_once!("ES2: ignored glScalef"); }
    unsafe fn Scalex(&mut self, x: GLfixed, y: GLfixed, z: GLfixed) { let _ = (x, y, z,); log_once!("ES2: ignored glScalex"); }
    unsafe fn Translatef(&mut self, x: GLfloat, y: GLfloat, z: GLfloat) { let _ = (x, y, z,); log_once!("ES2: ignored glTranslatef"); }
    unsafe fn Translatex(&mut self, x: GLfixed, y: GLfixed, z: GLfixed) { let _ = (x, y, z,); log_once!("ES2: ignored glTranslatex"); }
    unsafe fn GenFramebuffersOES(&mut self, n: GLsizei, framebuffers: *mut GLuint) { gles20::GenFramebuffers(n, framebuffers) }
    unsafe fn GenRenderbuffersOES(&mut self, n: GLsizei, renderbuffers: *mut GLuint) { gles20::GenRenderbuffers(n, renderbuffers) }
    unsafe fn IsFramebufferOES(&mut self, framebuffer: GLuint) -> GLboolean { gles20::IsFramebuffer(framebuffer) }
    unsafe fn IsRenderbufferOES(&mut self, renderbuffer: GLuint) -> GLboolean { gles20::IsRenderbuffer(renderbuffer) }
    unsafe fn BindFramebufferOES(&mut self, target: GLenum, framebuffer: GLuint) { gles20::BindFramebuffer(target, framebuffer) }
    unsafe fn BindRenderbufferOES(&mut self, target: GLenum, renderbuffer: GLuint) { gles20::BindRenderbuffer(target, renderbuffer) }
    unsafe fn FramebufferRenderbufferOES(&mut self, target: GLenum, attachment: GLenum, renderbuffertarget: GLenum, renderbuffer: GLuint) { gles20::FramebufferRenderbuffer(target, attachment, renderbuffertarget, renderbuffer) }
    unsafe fn FramebufferTexture2DOES(&mut self, target: GLenum, attachment: GLenum, textarget: GLenum, texture: GLuint, level: i32) { gles20::FramebufferTexture2D(target, attachment, textarget, texture, level) }
    unsafe fn GetFramebufferAttachmentParameterivOES(&mut self, target: GLenum, attachment: GLenum, pname: GLenum, params: *mut GLint) { gles20::GetFramebufferAttachmentParameteriv(target, attachment, pname, params) }
    unsafe fn GetRenderbufferParameterivOES(&mut self, target: GLenum, pname: GLenum, params: *mut GLint) { gles20::GetRenderbufferParameteriv(target, pname, params) }
    unsafe fn CheckFramebufferStatusOES(&mut self, target: GLenum) -> GLenum { gles20::CheckFramebufferStatus(target) }
    unsafe fn DeleteFramebuffersOES(&mut self, n: GLsizei, framebuffers: *const GLuint) { gles20::DeleteFramebuffers(n, framebuffers) }
    unsafe fn DeleteRenderbuffersOES(&mut self, n: GLsizei, renderbuffers: *const GLuint) { gles20::DeleteRenderbuffers(n, renderbuffers) }
    unsafe fn GenerateMipmapOES(&mut self, target: GLenum) { gles20::GenerateMipmap(target) }
    unsafe fn GetBufferParameteriv(&mut self, target: GLenum, pname: GLenum, params: *mut GLint) { gles20::GetBufferParameteriv(target, pname, params) }
}
