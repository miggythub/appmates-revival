/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! OpenGL ES 2.0-only functions exposed to the guest.
#![allow(clippy::too_many_arguments)]

use super::gles_guest::with_ctx_and_mem as with;
use crate::dyld::{export_c_func, FunctionExports};
use crate::gles::gles2::gles20 as gl;
use crate::mem::{ConstPtr, ConstVoidPtr, MutPtr};
use crate::Environment;

type E = u32;
type F = f32;

fn glCreateShader(env: &mut Environment, t: E) -> u32 {
    with(env, |_, _| unsafe { gl::CreateShader(t) })
}
fn glCreateProgram(env: &mut Environment) -> u32 {
    with(env, |_, _| unsafe { gl::CreateProgram() })
}
fn glShaderSource(env: &mut Environment, sh: u32, n: i32, strs: ConstPtr<ConstPtr<u8>>, lens: ConstPtr<i32>) {
    with(env, |_, mem| {
        let mut src: Vec<u8> = Vec::new();
        for i in 0..n as u32 {
            let p = mem.read(strs + i);
            let len = if lens.is_null() { -1 } else { mem.read(lens + i) };
            if len < 0 {
                src.extend_from_slice(mem.cstr_at(p));
            } else {
                src.extend_from_slice(mem.bytes_at(p, len as u32));
            }
        }
        let mut s = String::from_utf8_lossy(&src).into_owned();
        if !s.contains("#version") {
            s = format!("#version 100\n{s}");
        }
        if std::env::var_os("TOUCHHLE_DUMP_SHADERS").is_some() {
            echo!("---- shader {}\n{}", sh, s);
        }
        let l = s.len() as i32;
        unsafe { gl::ShaderSource(sh, 1, &(s.as_ptr() as *const _), &l) }
    })
}
fn glCompileShader(env: &mut Environment, sh: u32) {
    with(env, |_, _| unsafe {
        gl::CompileShader(sh);
        let mut ok = 0;
        gl::GetShaderiv(sh, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = [0u8; 2048];
            gl::GetShaderInfoLog(sh, 2047, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _);
            let mut src = vec![0u8; 20000];
            gl::GetShaderSource(sh, 19999, std::ptr::null_mut(), src.as_mut_ptr() as *mut _);
            let z = |b: &[u8]| String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]).into_owned();
            log!("Shader {} failed: {}\n{}", sh, z(&buf), z(&src));
        }
    })
}
fn glLinkProgram(env: &mut Environment, p: u32) {
    with(env, |_, _| unsafe {
        gl::LinkProgram(p);
        let mut ok = 0;
        gl::GetProgramiv(p, gl::LINK_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = [0u8; 2048];
            gl::GetProgramInfoLog(p, 2047, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _);
            log!("Program {} failed: {}", p, String::from_utf8_lossy(&buf).trim_end_matches('\0'));
        }
    })
}
fn glAttachShader(env: &mut Environment, p: u32, s: u32) { with(env, |_, _| unsafe { gl::AttachShader(p, s) }) }
fn glDetachShader(env: &mut Environment, p: u32, s: u32) { with(env, |_, _| unsafe { gl::DetachShader(p, s) }) }
fn glUseProgram(env: &mut Environment, p: u32) { with(env, |_, _| unsafe { gl::UseProgram(p) }) }
fn glDeleteProgram(env: &mut Environment, p: u32) { with(env, |_, _| unsafe { gl::DeleteProgram(p) }) }
fn glDeleteShader(env: &mut Environment, p: u32) { with(env, |_, _| unsafe { gl::DeleteShader(p) }) }
fn glValidateProgram(env: &mut Environment, p: u32) { with(env, |_, _| unsafe { gl::ValidateProgram(p) }) }
fn glEnableVertexAttribArray(env: &mut Environment, i: u32) { with(env, |_, _| unsafe { gl::EnableVertexAttribArray(i) }) }
fn glDisableVertexAttribArray(env: &mut Environment, i: u32) { with(env, |_, _| unsafe { gl::DisableVertexAttribArray(i) }) }
fn glBindAttribLocation(env: &mut Environment, p: u32, i: u32, name: ConstPtr<u8>) {
    with(env, |_, mem| {
        let mut n = mem.cstr_at(name).to_vec();
        n.push(0);
        unsafe { gl::BindAttribLocation(p, i, n.as_ptr() as *const _) }
    })
}
fn loc(env: &mut Environment, p: u32, name: ConstPtr<u8>, uniform: bool) -> i32 {
    with(env, |_, mem| {
        let mut n = mem.cstr_at(name).to_vec();
        n.push(0);
        unsafe {
            if uniform {
                gl::GetUniformLocation(p, n.as_ptr() as *const _)
            } else {
                gl::GetAttribLocation(p, n.as_ptr() as *const _)
            }
        }
    })
}
fn glGetUniformLocation(env: &mut Environment, p: u32, n: ConstPtr<u8>) -> i32 { loc(env, p, n, true) }
fn glGetAttribLocation(env: &mut Environment, p: u32, n: ConstPtr<u8>) -> i32 { loc(env, p, n, false) }
fn active(env: &mut Environment, p: u32, i: u32, max: i32, len: MutPtr<i32>, size: MutPtr<i32>, ty: MutPtr<u32>, name: MutPtr<u8>, uniform: bool) {
    with(env, |_, mem| {
        let (mut l, mut s, mut t) = (0, 0, 0);
        let mut buf = vec![0u8; max.max(1) as usize];
        unsafe {
            let f = if uniform { gl::GetActiveUniform } else { gl::GetActiveAttrib };
            f(p, i, max, &mut l, &mut s, &mut t, buf.as_mut_ptr() as *mut _);
        }
        if !len.is_null() { mem.write(len, l); }
        if !size.is_null() { mem.write(size, s); }
        if !ty.is_null() { mem.write(ty, t); }
        let n = (l as usize + 1).min(buf.len());
        mem.bytes_at_mut(name, n as u32).copy_from_slice(&buf[..n]);
    })
}
fn glGetActiveUniform(env: &mut Environment, p: u32, i: u32, max: i32, len: MutPtr<i32>, size: MutPtr<i32>, ty: MutPtr<u32>, name: MutPtr<u8>) {
    active(env, p, i, max, len, size, ty, name, true)
}
fn glGetActiveAttrib(env: &mut Environment, p: u32, i: u32, max: i32, len: MutPtr<i32>, size: MutPtr<i32>, ty: MutPtr<u32>, name: MutPtr<u8>) {
    active(env, p, i, max, len, size, ty, name, false)
}
fn glGetProgramiv(env: &mut Environment, p: u32, n: E, out: MutPtr<i32>) {
    with(env, |_, mem| { let mut v = 0; unsafe { gl::GetProgramiv(p, n, &mut v) }; mem.write(out, v); })
}
fn glGetShaderiv(env: &mut Environment, p: u32, n: E, out: MutPtr<i32>) {
    with(env, |_, mem| { let mut v = 0; unsafe { gl::GetShaderiv(p, n, &mut v) }; mem.write(out, v); })
}
fn info(env: &mut Environment, p: u32, max: i32, len: MutPtr<i32>, out: MutPtr<u8>, f: unsafe fn(u32, i32, *mut i32, *mut std::ffi::c_char)) {
    with(env, |_, mem| {
        let mut l = 0;
        let mut buf = vec![0u8; max.max(1) as usize];
        unsafe { f(p, max, &mut l, buf.as_mut_ptr() as *mut _) };
        if !len.is_null() { mem.write(len, l); }
        if max > 0 { mem.bytes_at_mut(out, max as u32).copy_from_slice(&buf); }
    })
}
fn glGetShaderInfoLog(env: &mut Environment, p: u32, m: i32, l: MutPtr<i32>, o: MutPtr<u8>) {
    info(env, p, m, l, o, |a, b, c, d| unsafe { gl::GetShaderInfoLog(a, b, c, d as *mut _) })
}
fn glGetProgramInfoLog(env: &mut Environment, p: u32, m: i32, l: MutPtr<i32>, o: MutPtr<u8>) {
    info(env, p, m, l, o, |a, b, c, d| unsafe { gl::GetProgramInfoLog(a, b, c, d as *mut _) })
}
fn glGetShaderSource(env: &mut Environment, p: u32, m: i32, l: MutPtr<i32>, o: MutPtr<u8>) {
    info(env, p, m, l, o, |a, b, c, d| unsafe { gl::GetShaderSource(a, b, c, d as *mut _) })
}
fn glVertexAttribPointer(env: &mut Environment, i: u32, size: i32, ty: E, norm: u8, stride: i32, p: ConstVoidPtr) {
    with(env, |gles, mem| unsafe {
        let p = super::gles_guest::translate_pointer_or_offset_to_host(gles, mem, p, gl::ARRAY_BUFFER_BINDING);
        gl::VertexAttribPointer(i, size, ty, norm, stride, p as *const _)
    })
}
fn glVertexAttrib4f(env: &mut Environment, i: u32, a: F, b: F, c: F, d: F) { with(env, |_, _| unsafe { gl::VertexAttrib4f(i, a, b, c, d) }) }
fn glVertexAttrib4fv(env: &mut Environment, i: u32, v: ConstPtr<F>) { with(env, |_, m| unsafe { gl::VertexAttrib4fv(i, m.ptr_at(v, 4)) }) }
fn glUniform1i(env: &mut Environment, l: i32, v: i32) { with(env, |_, _| unsafe { gl::Uniform1i(l, v) }) }
fn glUniform1f(env: &mut Environment, l: i32, v: F) { with(env, |_, _| unsafe { gl::Uniform1f(l, v) }) }
fn glUniform4f(env: &mut Environment, l: i32, a: F, b: F, c: F, d: F) { with(env, |_, _| unsafe { gl::Uniform4f(l, a, b, c, d) }) }
fn glUniform1iv(env: &mut Environment, l: i32, n: i32, v: ConstPtr<i32>) { with(env, |_, m| unsafe { gl::Uniform1iv(l, n, m.ptr_at(v, n as u32)) }) }
fn glUniform1fv(env: &mut Environment, l: i32, n: i32, v: ConstPtr<F>) { with(env, |_, m| unsafe { gl::Uniform1fv(l, n, m.ptr_at(v, n as u32)) }) }
fn glUniform2fv(env: &mut Environment, l: i32, n: i32, v: ConstPtr<F>) { with(env, |_, m| unsafe { gl::Uniform2fv(l, n, m.ptr_at(v, 2 * n as u32)) }) }
fn glUniform3fv(env: &mut Environment, l: i32, n: i32, v: ConstPtr<F>) { with(env, |_, m| unsafe { gl::Uniform3fv(l, n, m.ptr_at(v, 3 * n as u32)) }) }
fn glUniform4fv(env: &mut Environment, l: i32, n: i32, v: ConstPtr<F>) { with(env, |_, m| unsafe { gl::Uniform4fv(l, n, m.ptr_at(v, 4 * n as u32)) }) }
fn glUniformMatrix3fv(env: &mut Environment, l: i32, n: i32, t: u8, v: ConstPtr<F>) { with(env, |_, m| unsafe { gl::UniformMatrix3fv(l, n, t, m.ptr_at(v, 9 * n as u32)) }) }
fn glUniformMatrix4fv(env: &mut Environment, l: i32, n: i32, t: u8, v: ConstPtr<F>) { with(env, |_, m| unsafe { gl::UniformMatrix4fv(l, n, t, m.ptr_at(v, 16 * n as u32)) }) }
fn glBlendFuncSeparate(env: &mut Environment, a: E, b: E, c: E, d: E) { with(env, |_, _| unsafe { gl::BlendFuncSeparate(a, b, c, d) }) }
fn glBlendEquationSeparate(env: &mut Environment, a: E, b: E) { with(env, |_, _| unsafe { gl::BlendEquationSeparate(a, b) }) }
fn glBlendEquation(env: &mut Environment, a: E) { with(env, |_, _| unsafe { gl::BlendEquation(a) }) }
fn glBlendColor(env: &mut Environment, a: F, b: F, c: F, d: F) { with(env, |_, _| unsafe { gl::BlendColor(a, b, c, d) }) }
fn glStencilFuncSeparate(env: &mut Environment, a: E, b: E, c: i32, d: u32) { with(env, |_, _| unsafe { gl::StencilFuncSeparate(a, b, c, d) }) }
fn glStencilOpSeparate(env: &mut Environment, a: E, b: E, c: E, d: E) { with(env, |_, _| unsafe { gl::StencilOpSeparate(a, b, c, d) }) }
fn glStencilMaskSeparate(env: &mut Environment, a: E, b: u32) { with(env, |_, _| unsafe { gl::StencilMaskSeparate(a, b) }) }
fn glDiscardFramebufferEXT(_env: &mut Environment, _t: E, _n: i32, _a: ConstPtr<E>) {}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(glCreateShader(_)),
    export_c_func!(glCreateProgram()),
    export_c_func!(glShaderSource(_, _, _, _)),
    export_c_func!(glCompileShader(_)),
    export_c_func!(glLinkProgram(_)),
    export_c_func!(glAttachShader(_, _)),
    export_c_func!(glDetachShader(_, _)),
    export_c_func!(glUseProgram(_)),
    export_c_func!(glDeleteProgram(_)),
    export_c_func!(glDeleteShader(_)),
    export_c_func!(glValidateProgram(_)),
    export_c_func!(glEnableVertexAttribArray(_)),
    export_c_func!(glDisableVertexAttribArray(_)),
    export_c_func!(glBindAttribLocation(_, _, _)),
    export_c_func!(glGetUniformLocation(_, _)),
    export_c_func!(glGetAttribLocation(_, _)),
    export_c_func!(glGetActiveUniform(_, _, _, _, _, _, _)),
    export_c_func!(glGetActiveAttrib(_, _, _, _, _, _, _)),
    export_c_func!(glGetProgramiv(_, _, _)),
    export_c_func!(glGetShaderiv(_, _, _)),
    export_c_func!(glGetShaderInfoLog(_, _, _, _)),
    export_c_func!(glGetProgramInfoLog(_, _, _, _)),
    export_c_func!(glGetShaderSource(_, _, _, _)),
    export_c_func!(glVertexAttribPointer(_, _, _, _, _, _)),
    export_c_func!(glVertexAttrib4f(_, _, _, _, _)),
    export_c_func!(glVertexAttrib4fv(_, _)),
    export_c_func!(glUniform1i(_, _)),
    export_c_func!(glUniform1f(_, _)),
    export_c_func!(glUniform4f(_, _, _, _, _)),
    export_c_func!(glUniform1iv(_, _, _)),
    export_c_func!(glUniform1fv(_, _, _)),
    export_c_func!(glUniform2fv(_, _, _)),
    export_c_func!(glUniform3fv(_, _, _)),
    export_c_func!(glUniform4fv(_, _, _)),
    export_c_func!(glUniformMatrix3fv(_, _, _, _)),
    export_c_func!(glUniformMatrix4fv(_, _, _, _)),
    export_c_func!(glBlendFuncSeparate(_, _, _, _)),
    export_c_func!(glBlendEquationSeparate(_, _)),
    export_c_func!(glBlendEquation(_)),
    export_c_func!(glBlendColor(_, _, _, _)),
    export_c_func!(glStencilFuncSeparate(_, _, _, _)),
    export_c_func!(glStencilOpSeparate(_, _, _, _)),
    export_c_func!(glStencilMaskSeparate(_, _)),
    export_c_func!(glDiscardFramebufferEXT(_, _, _)),
];
