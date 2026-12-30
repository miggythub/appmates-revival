/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIGestureRecognizer` and friends, plus a few inert UIKit classes.

use crate::frameworks::core_graphics::{CGFloat, CGPoint};
use crate::frameworks::foundation::{NSInteger, NSUInteger};
use crate::objc::{
    id, msg, msg_class, msg_send, msg_super, nil, objc_classes, release, retain, ClassExports, HostObject, NSZonePtr, SEL,
};
use crate::Environment;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Default)]
pub struct State {
    /// view -> recognizers
    pub by_view: HashMap<id, Vec<id>>,
}

struct Recognizer {
    targets: Vec<(id, SEL)>,
    view: id,
    delegate: id,
    state: NSInteger,
    enabled: bool,
    cancels: bool,
    touches: id,
    start: CGPoint,
    start_time: Option<Instant>,
    min_duration: f64,
    max_move: CGFloat,
    moved: bool,
    fired: bool,
}
impl HostObject for Recognizer {}

fn new_obj() -> Box<Recognizer> {
    Box::new(Recognizer {
        targets: Vec::new(),
        view: nil,
        delegate: nil,
        state: 0,
        enabled: true,
        cancels: true,
        touches: nil,
        start: CGPoint { x: 0.0, y: 0.0 },
        start_time: None,
        min_duration: 0.5,
        max_move: 20.0,
        moved: false,
        fired: false,
    })
}

fn centroid(env: &mut Environment, touches: id, view: id) -> CGPoint {
    let arr: id = msg![env; touches allObjects];
    let n: NSUInteger = msg![env; arr count];
    let mut p = CGPoint { x: 0.0, y: 0.0 };
    for i in 0..n {
        let t: id = msg![env; arr objectAtIndex:i];
        let q: CGPoint = msg![env; t locationInView:view];
        p.x += q.x / n as f32;
        p.y += q.y / n as f32;
    }
    p
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIGestureRecognizer: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    env.objc.alloc_object(this, new_obj(), &mut env.mem)
}
- (id)init { this }
- (id)initWithTarget:(id)target action:(SEL)action {
    if target != nil {
        env.objc.borrow_mut::<Recognizer>(this).targets.push((target, action));
    }
    this
}
- (())addTarget:(id)target action:(SEL)action {
    env.objc.borrow_mut::<Recognizer>(this).targets.push((target, action));
}
- (())removeTarget:(id)target action:(SEL)action {
    env.objc.borrow_mut::<Recognizer>(this).targets.retain(|t| *t != (target, action));
}
- (NSInteger)state { env.objc.borrow::<Recognizer>(this).state }
- (())setState:(NSInteger)state {
    let r = env.objc.borrow_mut::<Recognizer>(this);
    r.state = state;
    if (1..=4).contains(&state) {
        r.fired = true;
    }
}
- (bool)isEnabled { env.objc.borrow::<Recognizer>(this).enabled }
- (())setEnabled:(bool)v { env.objc.borrow_mut::<Recognizer>(this).enabled = v; }
- (id)view { env.objc.borrow::<Recognizer>(this).view }
- (id)delegate { env.objc.borrow::<Recognizer>(this).delegate }
- (())setDelegate:(id)d { env.objc.borrow_mut::<Recognizer>(this).delegate = d; }
- (bool)cancelsTouchesInView { env.objc.borrow::<Recognizer>(this).cancels }
- (())setCancelsTouchesInView:(bool)v { env.objc.borrow_mut::<Recognizer>(this).cancels = v; }
- (())setDelaysTouchesBegan:(bool)_v {}
- (())setDelaysTouchesEnded:(bool)_v {}
- (())requireGestureRecognizerToFail:(id)_o {}
- (())setNumberOfTouchesRequired:(NSUInteger)_v {}
- (())setNumberOfTapsRequired:(NSUInteger)_v {}
- (NSUInteger)numberOfTouches {
    let t = env.objc.borrow::<Recognizer>(this).touches;
    msg![env; t count]
}
- (CGPoint)locationInView:(id)view {
    let t = env.objc.borrow::<Recognizer>(this).touches;
    if t == nil { return CGPoint { x: 0.0, y: 0.0 }; }
    centroid(env, t, view)
}
- (CGPoint)locationOfTouch:(NSUInteger)i inView:(id)view {
    let t = env.objc.borrow::<Recognizer>(this).touches;
    let arr: id = msg![env; t allObjects];
    let t: id = msg![env; arr objectAtIndex:i];
    msg![env; t locationInView:view]
}
- (())reset {}
- (())ignoreTouch:(id)_t forEvent:(id)_e {}
- (())touchesBegan:(id)_touches withEvent:(id)_event {}
- (())touchesMoved:(id)_touches withEvent:(id)_event {}
- (())touchesEnded:(id)_touches withEvent:(id)_event {}
- (())touchesCancelled:(id)_touches withEvent:(id)_event {}
- (())dealloc {
    let t = env.objc.borrow::<Recognizer>(this).touches;
    release(env, t);
    env.objc.dealloc_object(this, &mut env.mem)
}
@end

@implementation UITapGestureRecognizer: UIGestureRecognizer
- (())touchesBegan:(id)touches withEvent:(id)_event {
    let p = centroid(env, touches, nil);
    let r = env.objc.borrow_mut::<Recognizer>(this);
    r.start = p;
    r.moved = false;
}
- (())touchesEnded:(id)touches withEvent:(id)_event {
    let p = centroid(env, touches, nil);
    let r = env.objc.borrow::<Recognizer>(this);
    let (dx, dy) = (p.x - r.start.x, p.y - r.start.y);
    if dx * dx + dy * dy < 45.0 * 45.0 {
        () = msg![env; this setState:3i32];
    }
}
@end

@implementation UILongPressGestureRecognizer: UIGestureRecognizer
- (())setMinimumPressDuration:(f64)v { env.objc.borrow_mut::<Recognizer>(this).min_duration = v; }
- (())setAllowableMovement:(CGFloat)v { env.objc.borrow_mut::<Recognizer>(this).max_move = v; }
- (())touchesBegan:(id)touches withEvent:(id)_event {
    let p = centroid(env, touches, nil);
    let r = env.objc.borrow_mut::<Recognizer>(this);
    if r.state == 1 || r.state == 2 { return; }
    r.start = p;
    r.moved = false;
    r.start_time = Some(Instant::now());
    let wait = r.min_duration;
    if wait <= 0.05 {
        () = msg![env; this setState:1i32];
    } else {
        let sel = env.objc.register_host_selector("_touchHLE_heldLongEnough".to_string(), &mut env.mem);
        () = msg![env; this performSelector:sel withObject:nil afterDelay:wait];
    }
}
- (())_touchHLE_heldLongEnough {
    let r = env.objc.borrow::<Recognizer>(this);
    let held = r.start_time.is_some_and(|t| t.elapsed().as_secs_f64() >= r.min_duration - 0.03);
    if held && !r.moved && r.state == 0 && r.enabled && r.view != nil {
        () = msg![env; this setState:1i32];
        fire(env, this);
    }
}
- (())touchesMoved:(id)touches withEvent:(id)_event {
    let p = centroid(env, touches, nil);
    let r = env.objc.borrow_mut::<Recognizer>(this);
    if r.state == 1 || r.state == 2 {
        () = msg![env; this setState:2i32];
    } else {
        let (dx, dy) = (p.x - r.start.x, p.y - r.start.y);
        let m = r.max_move.max(10.0);
        if dx * dx + dy * dy > m * m {
            r.moved = true;
        }
    }
}
- (())touchesEnded:(id)_touches withEvent:(id)_event {
    let r = env.objc.borrow_mut::<Recognizer>(this);
    r.start_time = None;
    if r.state == 1 || r.state == 2 {
        () = msg![env; this setState:3i32];
    }
}
@end

@implementation UIPinchGestureRecognizer: UIGestureRecognizer
- (CGFloat)scale { 1.0 }
@end
@implementation UIPanGestureRecognizer: UIGestureRecognizer
@end
@implementation UISwipeGestureRecognizer: UIGestureRecognizer
- (())setDirection:(NSUInteger)_v {}
@end

@implementation UINavigationBar: UIView
- (())setItems:(id)_v {}
- (())setDelegate:(id)_v {}
@end
@implementation UIToolbar: UIView
- (())setItems:(id)_v {}
- (())setBarStyle:(NSInteger)_v {}
@end
@implementation UINavigationItem: NSObject
- (id)initWithCoder:(id)_c { this }
- (())setTitle:(id)_v {}
@end
@implementation UIBarButtonItem: NSObject
- (id)initWithBarButtonSystemItem:(NSInteger)_i target:(id)_t action:(SEL)_a { this }
- (id)initWithCustomView:(id)_v { this }
@end

};

/// Tell the targets about the recognizer's new state.
fn fire(env: &mut Environment, r: id) {
    let h = env.objc.borrow_mut::<Recognizer>(r);
    h.fired = false;
    for (target, action) in h.targets.clone() {
        if action.as_str(&env.mem).ends_with(':') {
            () = msg_send(env, (target, action, r));
        } else {
            () = msg_send(env, (target, action));
        }
    }
}

pub fn add(env: &mut Environment, view: id, r: id) {
    retain(env, r);
    env.objc.borrow_mut::<Recognizer>(r).view = view;
    let list = env.framework_state.uikit.ui_gesture.by_view.entry(view).or_default();
    if !list.contains(&r) {
        list.push(r);
    }
}
pub fn remove(env: &mut Environment, view: id, r: id) {
    let Some(list) = env.framework_state.uikit.ui_gesture.by_view.get_mut(&view) else {
        return;
    };
    let n = list.len();
    list.retain(|x| *x != r);
    if list.len() != n {
        env.objc.borrow_mut::<Recognizer>(r).view = nil;
        release(env, r);
    }
}
pub fn view_gone(env: &mut Environment, view: id) {
    if let Some(list) = env.framework_state.uikit.ui_gesture.by_view.remove(&view) {
        for r in list {
            env.objc.borrow_mut::<Recognizer>(r).view = nil;
            release(env, r);
        }
    }
}

/// Offer touches to the recognizers of `view` and all its superviews.
/// `phase`: 0 began, 1 moved, 2 ended.
pub fn deliver(env: &mut Environment, groups: &[(id, id)], event: id, phase: u32) {
    if env.framework_state.uikit.ui_gesture.by_view.is_empty() {
        return;
    }
    // Each recognizer must see an event exactly once, with every touch that
    // concerns it, however many views those touches landed in.
    let mut list: Vec<(id, id)> = Vec::new();
    for &(view, touches) in groups {
        let mut v = view;
        while v != nil {
            let here = env.framework_state.uikit.ui_gesture.by_view.get(&v).cloned();
            for r in here.unwrap_or_default() {
                let set = match list.iter().find(|&&(x, _)| x == r) {
                    Some(&(_, set)) => set,
                    None => {
                        let set: id = msg_class![env; NSMutableSet new];
                        crate::objc::autorelease(env, set);
                        list.push((r, set));
                        set
                    }
                };
                let arr: id = msg![env; touches allObjects];
                let n: NSUInteger = msg![env; arr count];
                for i in 0..n {
                    let t: id = msg![env; arr objectAtIndex:i];
                    () = msg![env; set addObject:t];
                }
            }
            v = msg![env; v superview];
        }
    }
    for (r, touches) in list {
        if !env.objc.borrow::<Recognizer>(r).enabled {
            continue;
        }
        retain(env, r);
        retain(env, touches);
        let old = std::mem::replace(&mut env.objc.borrow_mut::<Recognizer>(r).touches, touches);
        release(env, old);
        env.objc.borrow_mut::<Recognizer>(r).fired = false;
        match phase {
            0 => () = msg![env; r touchesBegan:touches withEvent:event],
            1 => () = msg![env; r touchesMoved:touches withEvent:event],
            _ => () = msg![env; r touchesEnded:touches withEvent:event],
        }
        let h = env.objc.borrow_mut::<Recognizer>(r);
        if h.fired {
            fire(env, r);
        }
        let st = env.objc.borrow::<Recognizer>(r).state;
        let none_left = env.framework_state.uikit.ui_touch.current_touches.is_empty();
        if phase == 2 && (st >= 3 || none_left) {
            () = msg![env; r reset];
            env.objc.borrow_mut::<Recognizer>(r).state = 0;
        }
        release(env, r);
    }
}
