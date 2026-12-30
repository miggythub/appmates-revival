/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `NSURLConnection`.

use super::{ns_string, NSInteger};
use crate::environment::Environment;
use crate::mem::MutPtr;
use crate::objc::{autorelease, id, msg, msg_class, nil, objc_classes, release, retain, ClassExports, HostObject, NSZonePtr};
use std::borrow::Cow;

const NSURLErrorDomain: &str = "NSURLErrorDomain";

/// Our helper type, Foundation just uses ints.
type NSURLErrorCode = NSInteger;
const NSURLErrorNotConnectedToInternet: NSURLErrorCode = -1009;

struct Conn {
    delegate: id,
    path: id,
    started: bool,
    cancelled: bool,
}
impl HostObject for Conn {}
struct Resp {
    len: u32,
}
impl HostObject for Resp {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSURLConnection: NSObject

+ (id)allocWithZone:(NSZonePtr)_z {
    env.objc.alloc_object(this, Box::new(Conn { delegate: nil, path: nil, started: false, cancelled: false }), &mut env.mem)
}

+ (id)sendSynchronousRequest:(id)request // NSURLRequest *
           returningResponse:(MutPtr<id>)response // NSURLResponse **
                       error:(MutPtr<id>)out_error { // NSError **
    log!(
        "TODO: [NSURLConnection sendSynchronousRequest:{:?} ('{}') response:{:?} error:{:?}] -> nil",
        request,
        url_string_from_request(env, request),
        response,
        out_error,
    );
    if !response.is_null() {
        env.mem.write(response, nil);
    }
    if !out_error.is_null() {
        let domain = ns_string::get_static_str(env, NSURLErrorDomain);
        let error = msg_class![env; NSError alloc];
        // TODO: fill userInfo
        let error = msg![env; error initWithDomain:domain code:NSURLErrorNotConnectedToInternet userInfo:nil];
        autorelease(env, error);
        env.mem.write(out_error, error);
    }
    nil
}

+ (id)connectionWithRequest:(id)request // NSURLRequest *
                   delegate:(id)delegate {
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithRequest:request delegate:delegate];
    autorelease(env, new)
}

- (id)initWithRequest:(id)request // NSURLRequest *
             delegate:(id)delegate {
    msg![env; this initWithRequest:request delegate:delegate startImmediately:true]
}

- (id)initWithRequest:(id)request // NSURLRequest *
             delegate:(id)delegate
     startImmediately:(bool)start_immediately {
    let url: id = if request == nil { nil } else { msg![env; request URL] };
    let is_file: bool = url != nil && msg![env; url isFileURL];
    log!("NSURLConnection {:?} file:{}", url_string_from_request(env, request), is_file);
    let path = if is_file { msg![env; url path] } else { nil };
    retain(env, path);
    retain(env, delegate);
    let h = env.objc.borrow_mut::<Conn>(this);
    h.delegate = delegate;
    h.path = path;
    if start_immediately {
        () = msg![env; this start];
    }
    this
}
- (())start {
    if std::mem::replace(&mut env.objc.borrow_mut::<Conn>(this).started, true) {
        return;
    }
    retain(env, this); // until delivered
    let sel = env.objc.register_host_selector("_touchHLE_deliver".to_string(), &mut env.mem);
    () = msg![env; this performSelector:sel withObject:nil afterDelay:0.0f64];
}
- (())cancel {
    env.objc.borrow_mut::<Conn>(this).cancelled = true;
}
- (())scheduleInRunLoop:(id)_r forMode:(id)_m {}
- (())unscheduleFromRunLoop:(id)_r forMode:(id)_m {}
- (())_touchHLE_deliver {
    let &Conn { delegate, path, cancelled, .. } = env.objc.borrow(this);
    if !cancelled && delegate != nil {
        let data: id = if path != nil { msg_class![env; NSData dataWithContentsOfFile:path] } else { nil };
        if path != nil && data == nil {
            let p = ns_string::to_rust_string(env, path);
            log!("NSURLConnection: no file {:?}", p);
        }
        if data != nil {
            let len: u32 = msg![env; data length];
            let resp: id = msg_class![env; NSURLResponse alloc];
            env.objc.borrow_mut::<Resp>(resp).len = len;
            autorelease(env, resp);
            for step in 0..3 {
                if env.objc.borrow::<Conn>(this).cancelled {
                    break;
                }
                let name = ["connection:didReceiveResponse:", "connection:didReceiveData:", "connectionDidFinishLoading:"][step];
                let sel = env.objc.register_host_selector(name.to_string(), &mut env.mem);
                let ok: bool = msg![env; delegate respondsToSelector:sel];
                if ok {
                    match step {
                        0 => () = msg![env; delegate connection:this didReceiveResponse:resp],
                        1 => () = msg![env; delegate connection:this didReceiveData:data],
                        _ => () = msg![env; delegate connectionDidFinishLoading:this],
                    }
                }
            }
        } else {
            let sel = env.objc.register_host_selector("connection:didFailWithError:".to_string(), &mut env.mem);
            let ok: bool = msg![env; delegate respondsToSelector:sel];
            if ok {
                let domain = ns_string::get_static_str(env, NSURLErrorDomain);
                let error = msg_class![env; NSError alloc];
                let error: id = msg![env; error initWithDomain:domain code:NSURLErrorNotConnectedToInternet userInfo:nil];
                autorelease(env, error);
                () = msg![env; delegate connection:this didFailWithError:error];
            }
        }
    }
    release(env, this);
}
- (())dealloc {
    let &Conn { delegate, path, .. } = env.objc.borrow(this);
    release(env, delegate);
    release(env, path);
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

@implementation NSURLResponse: NSObject
+ (id)allocWithZone:(NSZonePtr)_z { env.objc.alloc_object(this, Box::new(Resp { len: 0 }), &mut env.mem) }
- (i64)expectedContentLength { env.objc.borrow::<Resp>(this).len as i64 }
- (id)MIMEType { nil }
- (id)suggestedFilename { nil }

@end

@implementation NSHTTPURLResponse: NSURLResponse
- (NSInteger)statusCode { 200 }
- (id)allHeaderFields { nil }

@end

};

fn url_string_from_request(env: &mut Environment, request: id) -> Cow<'static, str> {
    if request == nil {
        Cow::from("(null)")
    } else {
        let url = msg![env; request URL];
        let ns_string = msg![env; url absoluteString];
        ns_string::to_rust_string(env, ns_string)
    }
}
