//! Photos opened from Finder: double-click, "Open with" and dropping onto the Dock icon.
//!
//! macOS doesn't put these on the command line. It sends the running app (or one it has just
//! started) an "open these files" message, which AppKit passes to the application delegate as
//! `application:openURLs:`. The delegate belongs to winit, so the method is added to it just
//! before the app finishes launching, early enough for the file that started the app.

use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

use block2::RcBlock;
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{declare_class, msg_send_id, mutability, sel, ClassType, DeclaredClass};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSColorSpace};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSArray, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSURL,
};

static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static WAKE: OnceLock<egui::Context> = OnceLock::new();

/// Call before the event loop starts.
pub fn install() {
    let added = RcBlock::new(|_: NonNull<NSNotification>| add_open_method());
    // SAFETY: the observer is never removed, so its token is deliberately kept for good.
    unsafe {
        let token = NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(ns_string!("NSApplicationWillFinishLaunchingNotification")),
            None,
            None,
            &added,
        );
        std::mem::forget(token);
    }
}

/// Lets a file opened later wake the window.
pub fn wake_with(ctx: egui::Context) {
    let _ = WAKE.set(ctx);
}

/// Tells macOS that PicCraft draws in sRGB. Without this, a screen that shows a wider range of colors
/// stretches them, and every photo looks too strong. Call when the window has been made.
pub fn draw_in_srgb() {
    let Some(main) = MainThreadMarker::new() else { return };
    for window in NSApplication::sharedApplication(main).windows().iter() {
        // SAFETY: called on the main thread, with a color space that macOS always has.
        unsafe { window.setColorSpace(Some(&NSColorSpace::sRGBColorSpace())) };
    }
}

/// The photos Finder has asked for since the last call.
pub fn take() -> Vec<PathBuf> {
    OPENED.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default()
}

extern "C" fn open_urls(_delegate: &AnyObject, _cmd: Sel, _app: &AnyObject, urls: &NSArray<NSURL>) {
    if let Ok(mut opened) = OPENED.lock() {
        for url in urls {
            // SAFETY: `path` only reads the URL.
            if let Some(path) = unsafe { url.path() } {
                opened.push(PathBuf::from(path.to_string()));
            }
        }
    }
    if let Some(ctx) = WAKE.get() {
        ctx.request_repaint();
    }
}

/// What to do with the files once macOS has listed them.
type Then = Box<dyn FnOnce(Vec<PathBuf>) + Send>;
static THEN: Mutex<Option<Then>> = Mutex::new(None);

declare_class!(
    /// The delegate of a launch that only passes its files to the copy already running.
    struct PassOn;

    unsafe impl ClassType for PassOn {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "PicCraftPassOn";
    }

    impl DeclaredClass for PassOn {}

    unsafe impl NSObjectProtocol for PassOn {}

    unsafe impl NSApplicationDelegate for PassOn {
        #[method(application:openURLs:)]
        fn open(&self, app: &NSApplication, urls: &NSArray<NSURL>) {
            open_urls(self, sel!(application:openURLs:), app, urls);
        }

        // Comes after `application:openURLs:`, so every file has arrived.
        #[method(applicationDidFinishLaunching:)]
        fn finished(&self, _notification: &NSNotification) {
            let then = THEN.lock().ok().and_then(|mut t| t.take());
            if let Some(then) = then {
                then(take());
            }
        }
    }
);

/// For a launch that won't open a window: waits for the files Finder started it with, then calls
/// `then`, which must end the process. Without this they would be lost.
pub fn with_launch_files(then: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if let Ok(mut slot) = THEN.lock() {
        *slot = Some(Box::new(then));
    }
    // SAFETY: a plain `init` of a class with no instance variables.
    let delegate: Retained<PassOn> = unsafe { msg_send_id![mtm.alloc::<PassOn>(), init] };
    let app = NSApplication::sharedApplication(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // SAFETY: called once, on the main thread.
    unsafe { app.run() };
}

fn add_open_method() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: reading the delegate on the main thread.
    let Some(delegate) = (unsafe { app.delegate() }) else {
        return;
    };
    let object: *const AnyObject = std::ptr::from_ref(&*delegate).cast();
    // SAFETY: a protocol object is the Objective-C object itself, and it is alive.
    let class: *const AnyClass = unsafe { &*object }.class();
    // SAFETY: the signature of `open_urls` matches the type string: no result, then self, the
    // selector and two objects. `class_addMethod` leaves an existing method alone.
    unsafe {
        let method: extern "C" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>) = open_urls;
        objc2::ffi::class_addMethod(
            class.cast_mut().cast(),
            sel!(application:openURLs:).as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(method as *const ())),
            c"v@:@@".as_ptr(),
        );
    }
    // AppKit notes what a delegate can do when it is set, so set it again.
    app.setDelegate(None);
    app.setDelegate(Some(&delegate));
}
