/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Assorted functions from iOS 4-6: blocks, Grand Central Dispatch, ARC
//! runtime helpers and a few libc odds and ends.

use crate::abi::{CallFromHost, DotDotDot, GuestFunction, VaList};
use crate::dyld::{export_c_func, FunctionExports};
use crate::mem::{ConstPtr, ConstVoidPtr, GuestUSize, MutPtr, MutVoidPtr, Ptr};
use crate::objc::{autorelease, id, nil, release, retain, Class, SEL};
use crate::Environment;
use digest::Digest;
use sha1::Sha1;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct State {
    color_ring: u32,
    color_next: u32,
    pub main_queue: Vec<(GuestFunction, MutVoidPtr, Option<Instant>)>,
    pub block_refs: HashMap<u32, u32>,
    pub queues: HashMap<u32, u32>, // queue -> kind (1 main, 2 global, 3 custom)
    pub main_q: u32,
    pub global_q: u32,
    pub groups: HashMap<u32, i32>,
    pub sems: HashMap<u32, i32>,
    pub sha1: HashMap<u32, Sha1>,
    pub contexts: HashMap<u32, u32>,
}
fn st(env: &mut Environment) -> &mut State {
    &mut env.libc_state.extra
}

// ---- blocks ----
// struct { isa, flags, reserved, invoke, descriptor{reserved,size,copy,dispose} }
const NEEDS_FREE: u32 = 1 << 24;
const HAS_COPY: u32 = 1 << 25;
const IS_GLOBAL: u32 = 1 << 28;

fn rd(env: &Environment, a: u32) -> u32 {
    let p: ConstPtr<u32> = Ptr::from_bits(a);
    env.mem.read(p)
}
fn wr(env: &mut Environment, a: u32, v: u32) {
    let p: MutPtr<u32> = Ptr::from_bits(a);
    env.mem.write(p, v)
}

pub fn _Block_copy(env: &mut Environment, block: MutVoidPtr) -> MutVoidPtr {
    if block.is_null() {
        return block;
    }
    let b = block.to_bits();
    let flags = rd(env, b + 4);
    if flags & IS_GLOBAL != 0 {
        return block;
    }
    if flags & NEEDS_FREE != 0 {
        *st(env).block_refs.entry(b).or_insert(1) += 1;
        return block;
    }
    let desc = rd(env, b + 16);
    let size = rd(env, desc + 4);
    let new: MutVoidPtr = env.mem.alloc(size);
    env.mem.memmove(new, block.cast_const(), size);
    let n = new.to_bits();
    wr(env, n + 4, flags | NEEDS_FREE);
    st(env).block_refs.insert(n, 1);
    if flags & HAS_COPY != 0 {
        let copy = GuestFunction::from_addr_with_thumb_bit(rd(env, desc + 8));
        () = copy.call_from_host(env, (new, block));
    }
    new
}
pub fn _Block_release(env: &mut Environment, block: MutVoidPtr) {
    if block.is_null() {
        return;
    }
    let b = block.to_bits();
    let Some(r) = st(env).block_refs.get_mut(&b) else {
        return;
    };
    *r -= 1;
    if *r > 0 {
        return;
    }
    st(env).block_refs.remove(&b);
    let flags = rd(env, b + 4);
    let desc = rd(env, b + 16);
    if flags & HAS_COPY != 0 {
        let dispose = GuestFunction::from_addr_with_thumb_bit(rd(env, desc + 12));
        () = dispose.call_from_host(env, (block,));
    }
    env.mem.free(block);
}
/// Is this pointer a block rather than an Objective-C object?
pub fn is_block(env: &Environment, obj: id) -> bool {
    let isa = rd(env, obj.to_bits());
    env.dyld
        .stub_cells
        .iter()
        .any(|(n, a)| *a == isa && n.starts_with("__NSConcrete"))
}
fn _Block_object_assign(env: &mut Environment, dest: MutPtr<u32>, obj: u32, flags: i32) {
    let val = if flags & 128 != 0 {
        obj
    } else if flags & 8 != 0 {
        // __block variable: struct { isa, forwarding, flags, size, [copy, dispose], ... }
        let fwd = rd(env, obj + 4);
        let fl = rd(env, fwd + 8);
        if fl & NEEDS_FREE != 0 {
            *st(env).block_refs.entry(fwd).or_insert(1) += 1;
            fwd
        } else {
            let size = rd(env, fwd + 12);
            let new: MutVoidPtr = env.mem.alloc(size);
            let old: MutVoidPtr = Ptr::from_bits(fwd);
            env.mem.memmove(new, old.cast_const(), size);
            let n = new.to_bits();
            wr(env, n + 8, fl | NEEDS_FREE);
            wr(env, n + 4, n);
            wr(env, fwd + 4, n);
            st(env).block_refs.insert(n, 2);
            if fl & HAS_COPY != 0 {
                let f = GuestFunction::from_addr_with_thumb_bit(rd(env, fwd + 16));
                () = f.call_from_host(env, (new, old));
            }
            n
        }
    } else if flags & 7 == 7 {
        _Block_copy(env, Ptr::from_bits(obj)).to_bits()
    } else {
        retain(env, Ptr::from_bits(obj)).to_bits()
    };
    env.mem.write(dest, val);
}
fn _Block_object_dispose(env: &mut Environment, obj: u32, flags: i32) {
    if obj == 0 || flags & 128 != 0 {
    } else if flags & 8 != 0 {
        let fwd = rd(env, obj + 4);
        if let Some(r) = st(env).block_refs.get_mut(&fwd) {
            *r -= 1;
        } // leaked on purpose: harmless
    } else if flags & 7 == 7 {
        _Block_release(env, Ptr::from_bits(obj))
    } else {
        release(env, Ptr::from_bits(obj))
    }
}
fn objc_retainBlock(env: &mut Environment, b: MutVoidPtr) -> MutVoidPtr {
    _Block_copy(env, b)
}

pub fn call_block3(env: &mut Environment, block: MutVoidPtr, a: u32, b: u32, c: u32) {
    let f = GuestFunction::from_addr_with_thumb_bit(rd(env, block.to_bits() + 12));
    () = f.call_from_host(env, (block, a, b, c));
}

// ---- ARC ----
fn objc_retain(env: &mut Environment, o: id) -> id {
    if o == nil { return o; }
    retain(env, o)
}
fn objc_release(env: &mut Environment, o: id) {
    if o != nil { release(env, o) }
}
fn objc_autorelease(env: &mut Environment, o: id) -> id {
    if o == nil { return o; }
    autorelease(env, o)
}
fn objc_retainAutorelease(env: &mut Environment, o: id) -> id {
    if o == nil { return o; }
    retain(env, o);
    autorelease(env, o)
}
fn objc_storeStrong(env: &mut Environment, loc: MutPtr<id>, o: id) {
    let old = env.mem.read(loc);
    if old == o { return; }
    if o != nil { retain(env, o); }
    env.mem.write(loc, o);
    if old != nil { release(env, old) }
}
fn setprop(env: &mut Environment, this: id, v: id, off: i32, copy: bool) {
    let ivar: MutPtr<id> = Ptr::from_bits(this.to_bits().wrapping_add_signed(off));
    let old = env.mem.read(ivar);
    if !copy && old == v { return; }
    let v = if v == nil { v } else if copy {
        crate::objc::msg![env; v copy]
    } else { retain(env, v) };
    env.mem.write(ivar, v);
    if old != nil { release(env, old) }
}
fn objc_setProperty_atomic(env: &mut Environment, t: id, _c: SEL, v: id, off: i32) {
    setprop(env, t, v, off, false)
}
fn objc_setProperty_atomic_copy(env: &mut Environment, t: id, _c: SEL, v: id, off: i32) {
    setprop(env, t, v, off, true)
}
fn objc_lookUpClass(env: &mut Environment, name: ConstPtr<u8>) -> Class {
    let n = env.mem.cstr_at_utf8(name).unwrap().to_string();
    log!("objc_lookUpClass {}", n);
    nil
}
fn objc_getClassList(_env: &mut Environment, _b: MutVoidPtr, _n: i32) -> i32 { 0 }
fn sel_getName(_env: &mut Environment, s: u32) -> u32 { s }
fn objc_enumerationMutation(_env: &mut Environment, _o: id) {}
fn objc_exception_throw(env: &mut Environment, o: id) {
    let name = env.objc.get_class_name(crate::objc::ObjC::read_isa(o, &env.mem)).to_string();
    let r: id = crate::objc::msg![env; o reason];
    let s = if r != nil { crate::frameworks::foundation::ns_string::to_rust_string(env, r).to_string() } else { String::new() };
    panic!("objc exception {name}: {s}");
}

// ---- dispatch ----
fn invoke_of(env: &Environment, block: MutVoidPtr) -> GuestFunction {
    GuestFunction::from_addr_with_thumb_bit(rd(env, block.to_bits() + 12))
}
fn main_q(env: &mut Environment) -> u32 {
    env.dyld.stub_cells.iter().find(|(n, _)| n == "__dispatch_main_q").map_or(0, |c| c.1)
}
fn dispatch_get_global_queue(env: &mut Environment, _p: i32, _f: u32) -> u32 {
    if st(env).global_q == 0 {
        let q: MutVoidPtr = env.mem.alloc(16);
        st(env).global_q = q.to_bits();
    }
    st(env).global_q
}
fn dispatch_get_current_queue(env: &mut Environment) -> u32 {
    if env.current_thread == 0 { main_q(env) } else { dispatch_get_global_queue(env, 0, 0) }
}
fn dispatch_queue_create(env: &mut Environment, label: ConstPtr<u8>, _attr: u32) -> u32 {
    let q: MutVoidPtr = env.mem.alloc(16);
    if !label.is_null() {
        log!("dispatch_queue_create {:?}", env.mem.cstr_at_utf8(label));
    }
    st(env).queues.insert(q.to_bits(), 3);
    q.to_bits()
}
fn run_f(env: &mut Environment, q: u32, f: GuestFunction, arg: MutVoidPtr, at: Option<Instant>) {
    let m = main_q(env);
    if q == m || at.is_some() {
        st(env).main_queue.push((f, arg, at));
    } else if q == st(env).global_q {
        env.new_thread(f, arg, 512 * 1024);
    } else {
        () = f.call_from_host(env, (arg,));
    }
}
fn dispatch_async(env: &mut Environment, q: u32, block: MutVoidPtr) {
    let b = _Block_copy(env, block);
    let f = invoke_of(env, b);
    run_f(env, q, f, b, None);
}
fn dispatch_async_f(env: &mut Environment, q: u32, ctx: MutVoidPtr, f: GuestFunction) {
    run_f(env, q, f, ctx, None);
}
fn dispatch_sync(env: &mut Environment, _q: u32, block: MutVoidPtr) {
    let f = invoke_of(env, block);
    () = f.call_from_host(env, (block,));
}
fn dispatch_once(env: &mut Environment, pred: MutPtr<i32>, block: MutVoidPtr) {
    if env.mem.read(pred) != -1 {
        env.mem.write(pred, -1);
        dispatch_sync(env, 0, block);
    }
}
fn dispatch_apply(env: &mut Environment, n: u32, _q: u32, block: MutVoidPtr) {
    let f = invoke_of(env, block);
    for i in 0..n {
        () = f.call_from_host(env, (block, i));
    }
}
fn dispatch_time(_env: &mut Environment, _when: u64, delta: i64) -> u64 {
    delta.max(0) as u64
}
fn dispatch_after(env: &mut Environment, when: u64, q: u32, block: MutVoidPtr) {
    let b = _Block_copy(env, block);
    let f = invoke_of(env, b);
    let at = Instant::now() + Duration::from_nanos(when.min(3_600_000_000_000));
    run_f(env, q, f, b, Some(at));
}
fn dispatch_retain(_env: &mut Environment, _o: u32) {}
fn dispatch_release(_env: &mut Environment, _o: u32) {}
fn obj16(env: &mut Environment) -> u32 {
    let q: MutVoidPtr = env.mem.alloc(16);
    q.to_bits()
}
fn dispatch_group_create(env: &mut Environment) -> u32 { obj16(env) }
fn dispatch_group_async(env: &mut Environment, _g: u32, _q: u32, block: MutVoidPtr) {
    dispatch_sync(env, 0, block)
}
fn dispatch_group_notify(env: &mut Environment, _g: u32, q: u32, block: MutVoidPtr) {
    dispatch_async(env, q, block)
}
fn dispatch_group_wait(_env: &mut Environment, _g: u32, _t: u64) -> i32 { 0 }
fn dispatch_semaphore_create(env: &mut Environment, v: i32) -> u32 {
    let s = obj16(env);
    st(env).sems.insert(s, v);
    s
}
fn dispatch_semaphore_signal(env: &mut Environment, s: u32) -> i32 {
    *st(env).sems.entry(s).or_insert(0) += 1;
    0
}
fn dispatch_semaphore_wait(env: &mut Environment, s: u32, timeout: u64) -> i32 {
    let end = Instant::now() + Duration::from_nanos(timeout.min(3_600_000_000_000));
    loop {
        let v = st(env).sems.entry(s).or_insert(0);
        if *v > 0 {
            *v -= 1;
            return 0;
        }
        if Instant::now() >= end {
            return 1;
        }
        env.sleep(Duration::from_millis(1));
    }
}
fn dispatch_set_context(env: &mut Environment, o: u32, c: u32) {
    st(env).contexts.insert(o, c);
}
fn dispatch_get_context(env: &mut Environment, o: u32) -> u32 {
    st(env).contexts.get(&o).copied().unwrap_or(0)
}
fn dispatch_source_create(env: &mut Environment, _t: u32, _h: u32, _m: u32, _q: u32) -> u32 {
    obj16(env)
}

/// Called from the main run loop.
pub fn drain_main_queue(env: &mut Environment) {
    if st(env).main_queue.is_empty() {
        return;
    }
    let now = Instant::now();
    let (ready, later): (Vec<_>, Vec<_>) = std::mem::take(&mut st(env).main_queue)
        .into_iter()
        .partition(|x| x.2.is_none_or(|t| t <= now));
    st(env).main_queue = later;
    for (f, a, _) in ready {
        () = f.call_from_host(env, (a,));
    }
}

// ---- libc ----
fn OSSpinLockLock(env: &mut Environment, l: MutPtr<i32>) {
    while env.mem.read(l) != 0 {
        env.sleep(Duration::from_micros(200));
    }
    env.mem.write(l, 1);
}
fn OSSpinLockUnlock(env: &mut Environment, l: MutPtr<i32>) {
    env.mem.write(l, 0);
}
fn OSSpinLockTry(env: &mut Environment, l: MutPtr<i32>) -> bool {
    if env.mem.read(l) != 0 { return false; }
    env.mem.write(l, 1);
    true
}
fn __snprintf_chk(
    env: &mut Environment, dest: MutPtr<u8>, n: GuestUSize, _fl: i32, _os: GuestUSize,
    format: ConstPtr<u8>, args: DotDotDot,
) -> i32 {
    super::stdio::printf::vsnprintf(env, dest, n, format, args.start())
}
fn __vsnprintf_chk(
    env: &mut Environment, dest: MutPtr<u8>, n: GuestUSize, _fl: i32, _os: GuestUSize,
    format: ConstPtr<u8>, arg: VaList,
) -> i32 {
    super::stdio::printf::vsnprintf(env, dest, n, format, arg)
}
fn bcopy(env: &mut Environment, src: ConstVoidPtr, dest: MutVoidPtr, n: GuestUSize) {
    env.mem.memmove(dest, src, n)
}
fn strtoll(env: &mut Environment, s: ConstPtr<u8>, e: MutPtr<MutPtr<u8>>, base: i32) -> i64 {
    super::stdlib::strtoull(env, s, e, base) as i64
}
fn posix_memalign(env: &mut Environment, out: MutPtr<MutVoidPtr>, align: u32, size: u32) -> i32 {
    let p = env.mem.alloc(size + align);
    // Freeing an offset pointer would fail, so rely on natural alignment.
    if p.to_bits() % align != 0 {
        env.mem.free(p);
        let p = env.mem.alloc(size.next_multiple_of(4096).max(4096));
        env.mem.write(out, p);
    } else {
        env.mem.write(out, p);
    }
    0
}
fn reallocf(env: &mut Environment, p: MutVoidPtr, size: u32) -> MutVoidPtr {
    if p.is_null() { return env.mem.alloc(size); }
    env.mem.realloc(p, size)
}
fn strtok_r(env: &mut Environment, s: MutPtr<u8>, sep: ConstPtr<u8>, save: MutPtr<MutPtr<u8>>) -> MutPtr<u8> {
    let seps = env.mem.cstr_at(sep).to_vec();
    let mut p = if s.is_null() { env.mem.read(save) } else { s };
    if p.is_null() { return p; }
    while seps.contains(&env.mem.read(p)) { p += 1; }
    if env.mem.read(p) == 0 {
        env.mem.write(save, Ptr::null());
        return Ptr::null();
    }
    let start = p;
    loop {
        let c = env.mem.read(p);
        if c == 0 { env.mem.write(save, Ptr::null()); break; }
        if seps.contains(&c) { env.mem.write(p, 0u8); env.mem.write(save, p + 1); break; }
        p += 1;
    }
    start
}
fn strnstr(env: &mut Environment, h: ConstPtr<u8>, n: ConstPtr<u8>, len: u32) -> ConstPtr<u8> {
    let nd = env.mem.cstr_at(n).to_vec();
    let mut hs = Vec::new();
    for i in 0..len { let c = env.mem.read(h + i); if c == 0 { break; } hs.push(c); }
    if nd.is_empty() { return h; }
    hs.windows(nd.len()).position(|w| w == &nd[..]).map_or(Ptr::null(), |i| h + i as u32)
}
fn abort(_env: &mut Environment) { panic!("abort() called"); }
fn __assert_rtn(env: &mut Environment, f: ConstPtr<u8>, file: ConstPtr<u8>, line: i32, e: ConstPtr<u8>) {
    let s = |env: &Environment, p: ConstPtr<u8>| if p.is_null() { String::new() } else { String::from_utf8_lossy(env.mem.cstr_at(p)).into_owned() };
    panic!("assert {} {}:{} {}", s(env, f), s(env, file), line, s(env, e));
}
fn __stack_chk_fail(_env: &mut Environment) { panic!("stack check failed"); }
fn getuid(_env: &mut Environment) -> u32 { 501 }
fn geteuid(_env: &mut Environment) -> u32 { 501 }
fn sched_get_priority_min(_env: &mut Environment, _p: i32) -> i32 { 15 }
fn sched_get_priority_max(_env: &mut Environment, _p: i32) -> i32 { 47 }
fn sys_icache_invalidate(env: &mut Environment, p: MutVoidPtr, n: u32) {
    env.cpu.invalidate_cache_range(p.to_bits(), n)
}
fn CC_SHA1_Init(env: &mut Environment, c: u32) -> i32 { st(env).sha1.insert(c, Sha1::new()); 1 }
fn CC_SHA1_Update(env: &mut Environment, c: u32, d: ConstVoidPtr, n: u32) -> i32 {
    let v = env.mem.bytes_at(d.cast(), n).to_vec();
    st(env).sha1.entry(c).or_insert_with(Sha1::new).update(&v); 1
}
fn CC_SHA1_Final(env: &mut Environment, md: MutPtr<u8>, c: u32) -> i32 {
    let h = st(env).sha1.remove(&c).unwrap_or_else(Sha1::new).finalize();
    env.mem.bytes_at_mut(md, 20).copy_from_slice(&h[..]); 1
}
/// Not real encryption: only the app itself reads this data back.
fn CCCrypt(
    env: &mut Environment, _op: u32, _alg: u32, _opt: u32, _key: ConstVoidPtr, _klen: u32,
    _iv: ConstVoidPtr, src: ConstVoidPtr, len: u32, out: MutVoidPtr, avail: u32, moved: MutPtr<u32>,
) -> i32 {
    if !moved.is_null() { env.mem.write(moved, len); }
    if avail < len { return -4301; }
    env.mem.memmove(out, src, len);
    0
}
fn CGColorGetComponents(env: &mut Environment, c: id) -> u32 {
    if c == nil { return 0; }
    let (r, g, b, a) = crate::frameworks::core_graphics::cg_color::to_rgba(&env.objc, c);
    if st(env).color_ring == 0 {
        let q: MutVoidPtr = env.mem.alloc(16 * 64);
        st(env).color_ring = q.to_bits();
    }
    let k = st(env).color_next;
    st(env).color_next = (k + 1) % 64;
    let p: MutPtr<f32> = Ptr::from_bits(st(env).color_ring + k * 16);
    for (i, v) in [r, g, b, a].into_iter().enumerate() {
        env.mem.write(p + i as u32, v);
    }
    p.to_bits()
}
fn CGColorGetNumberOfComponents(_env: &mut Environment, _c: id) -> u32 { 4 }
fn CGColorGetColorSpace(env: &mut Environment, _c: id) -> id {
    crate::frameworks::core_graphics::cg_color_space::CGColorSpaceCreateDeviceRGB(env)
}
fn pthread_condattr_init(_env: &mut Environment, _a: u32) -> i32 { 0 }
fn pthread_condattr_destroy(_env: &mut Environment, _a: u32) -> i32 { 0 }
fn CFGetTypeID(_env: &mut Environment, _o: u32) -> u32 { 1 }

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(_Block_copy(_)),
    export_c_func!(_Block_release(_)),
    export_c_func!(_Block_object_assign(_, _, _)),
    export_c_func!(_Block_object_dispose(_, _)),
    export_c_func!(objc_retainBlock(_)),
    export_c_func!(objc_retain(_)),
    export_c_func!(objc_release(_)),
    export_c_func!(objc_autorelease(_)),
    ("_objc_autoreleaseReturnValue", &(objc_autorelease as fn(&mut Environment, _) -> _)),
    ("_objc_retainAutoreleasedReturnValue", &(objc_retain as fn(&mut Environment, _) -> _)),
    ("_objc_retainAutoreleaseReturnValue", &(objc_retainAutorelease as fn(&mut Environment, _) -> _)),
    export_c_func!(objc_retainAutorelease(_)),
    export_c_func!(objc_storeStrong(_, _)),
    export_c_func!(objc_setProperty_atomic(_, _, _, _)),
    ("_objc_setProperty_nonatomic", &(objc_setProperty_atomic as fn(&mut Environment, _, _, _, _))),
    export_c_func!(objc_setProperty_atomic_copy(_, _, _, _)),
    ("_objc_setProperty_nonatomic_copy", &(objc_setProperty_atomic_copy as fn(&mut Environment, _, _, _, _))),
    export_c_func!(objc_lookUpClass(_)),
    export_c_func!(objc_getClassList(_, _)),
    export_c_func!(sel_getName(_)),
    export_c_func!(objc_enumerationMutation(_)),
    export_c_func!(objc_exception_throw(_)),
    export_c_func!(dispatch_get_global_queue(_, _)),
    export_c_func!(dispatch_get_current_queue()),
    export_c_func!(dispatch_queue_create(_, _)),
    export_c_func!(dispatch_async(_, _)),
    export_c_func!(dispatch_async_f(_, _, _)),
    export_c_func!(dispatch_sync(_, _)),
    export_c_func!(dispatch_once(_, _)),
    export_c_func!(dispatch_apply(_, _, _)),
    export_c_func!(dispatch_time(_, _)),
    export_c_func!(dispatch_after(_, _, _)),
    export_c_func!(dispatch_retain(_)),
    export_c_func!(dispatch_release(_)),
    export_c_func!(dispatch_group_create()),
    export_c_func!(dispatch_group_async(_, _, _)),
    export_c_func!(dispatch_group_notify(_, _, _)),
    export_c_func!(dispatch_group_wait(_, _)),
    export_c_func!(dispatch_semaphore_create(_)),
    export_c_func!(dispatch_semaphore_signal(_)),
    export_c_func!(dispatch_semaphore_wait(_, _)),
    export_c_func!(dispatch_set_context(_, _)),
    export_c_func!(dispatch_get_context(_)),
    export_c_func!(dispatch_source_create(_, _, _, _)),
    export_c_func!(OSSpinLockLock(_)),
    export_c_func!(OSSpinLockUnlock(_)),
    export_c_func!(OSSpinLockTry(_)),
    export_c_func!(__snprintf_chk(_, _, _, _, _, _)),
    export_c_func!(__vsnprintf_chk(_, _, _, _, _, _)),
    export_c_func!(bcopy(_, _, _)),
    export_c_func!(strtoll(_, _, _)),
    export_c_func!(posix_memalign(_, _, _)),
    export_c_func!(reallocf(_, _)),
    export_c_func!(strtok_r(_, _, _)),
    export_c_func!(strnstr(_, _, _)),
    export_c_func!(abort()),
    export_c_func!(__assert_rtn(_, _, _, _)),
    export_c_func!(__stack_chk_fail()),
    export_c_func!(getuid()),
    export_c_func!(geteuid()),
    export_c_func!(sched_get_priority_min(_)),
    export_c_func!(sched_get_priority_max(_)),
    export_c_func!(sys_icache_invalidate(_, _)),
    export_c_func!(CCCrypt(_, _, _, _, _, _, _, _, _, _, _)),
    export_c_func!(CGColorGetComponents(_)),
    export_c_func!(CGColorGetNumberOfComponents(_)),
    export_c_func!(CGColorGetColorSpace(_)),
    export_c_func!(CC_SHA1_Init(_)),
    export_c_func!(CC_SHA1_Update(_, _, _)),
    export_c_func!(CC_SHA1_Final(_, _)),
    export_c_func!(pthread_condattr_init(_)),
    export_c_func!(CFGetTypeID(_)),
    export_c_func!(pthread_condattr_destroy(_)),
];
