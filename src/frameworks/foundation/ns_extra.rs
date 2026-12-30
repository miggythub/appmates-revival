/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Small bits of Foundation needed by iOS 4+ apps.

use super::ns_string::{from_rust_string, to_rust_string};
use super::{NSInteger, NSUInteger};
use crate::objc::{
    autorelease, id, msg, msg_class, nil, objc_classes, release, retain, ClassExports, HostObject, NSZonePtr,
};

struct DateComponents { v: [i32; 7] }
impl HostObject for DateComponents {}
struct NumFmt { style: NSUInteger }
impl HostObject for NumFmt {}
struct Exc { name: id, reason: id, info: id }
impl HostObject for Exc {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSCalendar: NSObject
+ (id)currentCalendar { let c: id = msg![env; this new]; autorelease(env, c) }
- (id)initWithCalendarIdentifier:(id)_i { this }
- (())setTimeZone:(id)_t {}
- (id)components:(NSUInteger)_units fromDate:(id)date {
    let t: f64 = msg![env; date timeIntervalSince1970];
    let tm = crate::libc::time::timestamp_to_calendar_date(t as i32);
    let c: id = msg_class![env; NSDateComponents new];
    env.objc.borrow_mut::<DateComponents>(c).v = tm.parts();
    autorelease(env, c)
}
- (id)components:(NSUInteger)units fromDate:(id)a toDate:(id)b options:(NSUInteger)_o {
    let x: f64 = msg![env; a timeIntervalSince1970];
    let y: f64 = msg![env; b timeIntervalSince1970];
    let mut s = (y - x) as i64;
    let c: id = msg_class![env; NSDateComponents new];
    let v = &mut env.objc.borrow_mut::<DateComponents>(c).v;
    for (bit, div, i) in [(16u32, 86400i64, 2usize), (32, 3600, 3), (64, 60, 4), (128, 1, 5)] {
        if units & bit != 0 { v[i] = (s / div) as i32; s %= div; }
    }
    autorelease(env, c)
}
@end

@implementation NSDateComponents: NSObject
+ (id)allocWithZone:(NSZonePtr)_z { env.objc.alloc_object(this, Box::new(DateComponents { v: [0; 7] }), &mut env.mem) }
- (NSInteger)year { env.objc.borrow::<DateComponents>(this).v[0] }
- (NSInteger)month { env.objc.borrow::<DateComponents>(this).v[1] }
- (NSInteger)day { env.objc.borrow::<DateComponents>(this).v[2] }
- (NSInteger)hour { env.objc.borrow::<DateComponents>(this).v[3] }
- (NSInteger)minute { env.objc.borrow::<DateComponents>(this).v[4] }
- (NSInteger)second { env.objc.borrow::<DateComponents>(this).v[5] }
- (NSInteger)weekday { env.objc.borrow::<DateComponents>(this).v[6] }
- (())setYear:(NSInteger)x { env.objc.borrow_mut::<DateComponents>(this).v[0] = x; }
- (())setMonth:(NSInteger)x { env.objc.borrow_mut::<DateComponents>(this).v[1] = x; }
- (())setDay:(NSInteger)x { env.objc.borrow_mut::<DateComponents>(this).v[2] = x; }
- (())setHour:(NSInteger)x { env.objc.borrow_mut::<DateComponents>(this).v[3] = x; }
- (())setMinute:(NSInteger)x { env.objc.borrow_mut::<DateComponents>(this).v[4] = x; }
- (())setSecond:(NSInteger)x { env.objc.borrow_mut::<DateComponents>(this).v[5] = x; }
@end

@implementation NSNumberFormatter: NSObject
+ (id)allocWithZone:(NSZonePtr)_z { env.objc.alloc_object(this, Box::new(NumFmt { style: 0 }), &mut env.mem) }
- (())setNumberStyle:(NSUInteger)s { env.objc.borrow_mut::<NumFmt>(this).style = s; }
- (())setLocale:(id)_l {}
- (())setFormatterBehavior:(NSUInteger)_l {}
- (())setPositiveFormat:(id)_l {}
- (())setGroupingSeparator:(id)_l {}
- (())setUsesGroupingSeparator:(bool)_l {}
- (())setMaximumFractionDigits:(NSUInteger)_l {}
- (())setMinimumFractionDigits:(NSUInteger)_l {}
- (())setMinimumIntegerDigits:(NSUInteger)_l {}
- (())setMultiplier:(id)_l {}
- (id)stringFromNumber:(id)n {
    let style = env.objc.borrow::<NumFmt>(this).style;
    let v: f64 = msg![env; n doubleValue];
    let digits = format!("{}", v.abs().trunc() as i64);
    let mut s = String::new();
    for (i, c) in digits.chars().enumerate() {
        if style != 0 && i > 0 && (digits.len() - i) % 3 == 0 { s.push(','); }
        s.push(c);
    }
    let f = v.abs().fract();
    if style == 2 { s = format!("${s}.{:02}", (f * 100.0).round() as i32); }
    else if f > 0.0005 { s.push_str(format!("{f:.3}").trim_start_matches('0').trim_end_matches('0')); }
    if v < 0.0 { s.insert(0, '-'); }
    let s = from_rust_string(env, s);
    autorelease(env, s)
}
- (id)numberFromString:(id)s {
    let v: f64 = to_rust_string(env, s).replace(',', "").trim().parse().unwrap_or(0.0);
    msg_class![env; NSNumber numberWithDouble:v]
}
@end

@implementation NSException: NSObject
+ (id)allocWithZone:(NSZonePtr)_z { env.objc.alloc_object(this, Box::new(Exc { name: nil, reason: nil, info: nil }), &mut env.mem) }
+ (id)exceptionWithName:(id)n reason:(id)r userInfo:(id)i {
    let e: id = msg![env; this alloc];
    let e: id = msg![env; e initWithName:n reason:r userInfo:i];
    autorelease(env, e)
}
- (id)initWithName:(id)n reason:(id)r userInfo:(id)i {
    for x in [n, r, i] { retain(env, x); }
    let h = env.objc.borrow_mut::<Exc>(this);
    h.name = n; h.reason = r; h.info = i;
    this
}
- (id)name { env.objc.borrow::<Exc>(this).name }
- (id)reason { env.objc.borrow::<Exc>(this).reason }
- (id)userInfo { env.objc.borrow::<Exc>(this).info }
- (())raise {
    let r = env.objc.borrow::<Exc>(this).reason;
    let s = if r != nil { to_rust_string(env, r).to_string() } else { String::new() };
    panic!("NSException raised: {s}");
}
- (())dealloc {
    let &Exc { name, reason, info } = env.objc.borrow(this);
    for x in [name, reason, info] { release(env, x); }
    env.objc.dealloc_object(this, &mut env.mem)
}
@end

@implementation NSOperationQueue: NSObject
- (())setMaxConcurrentOperationCount:(NSInteger)_n {}
@end

@implementation NSAssertionHandler: NSObject
+ (id)currentHandler { nil }
@end

};
