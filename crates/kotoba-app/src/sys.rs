//! What Kotoba asks of the operating system: the menu bar item, the keys
//! pressed in other apps and the paste into them, the microphone's and
//! Accessibility's permissions, the chimes, and the pill's window. A
//! Mac's alone for now, as dictation is; elsewhere each has a stated
//! fallback so the window still builds.

use std::path::Path;

static UNOPENED: std::sync::OnceLock<Box<dyn Fn(String) + Send + Sync>> = std::sync::OnceLock::new();

/// Hears of what no app opened: a link as it is, a file or a folder by its
/// name.
pub fn on_unopened(tell: impl Fn(String) + Send + Sync + 'static) {
    let _ = UNOPENED.set(Box::new(tell));
}

/// Open a link with the app the system gives it to, and nothing by a copy a
/// script drives.
pub fn open(url: &str) {
    if apart() {
        eprintln!("kotoba: opens {url}");
        return;
    }
    try_open(url.to_string(), url.to_string());
}

/// Open `path` with the application the system associates with it.
pub fn open_path(path: &Path) {
    if apart() {
        eprintln!("kotoba: opens {}", path.display());
        return;
    }
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    try_open(path.to_path_buf().into_os_string(), name);
}

/// On a thread of its own: the system's `open` is waited for, which says
/// whether an app took it, and the tap is on the main thread.
pub fn try_open(target: impl Into<std::ffi::OsString>, what: String) {
    let target = target.into();
    std::thread::spawn(move || {
        if opener::open(target).is_err() {
            if let Some(tell) = UNOPENED.get() {
                tell(what);
            }
        }
    });
}

/// Whether a script's copy stays out of the person's way (`KOTOBA_BEHIND`,
/// with `KOTOBA_GO`): its windows past the screen's edge, no icon in the Dock
/// or the menu bar, and the keyboard left where it is. It is `apart` whatever
/// else it is told, and carries out no step control works out.
pub fn behind() -> bool {
    std::env::var_os("KOTOBA_BEHIND").is_some() && std::env::var_os("KOTOBA_GO").is_some()
}

/// Said once at launch, before any window: what a copy out of the person's
/// way never does, whoever asks it to (`behind`). The system lets it come to
/// the front in no way, and gpui's windows are not put on the screen, into
/// the Dock or over the whole screen by gpui: one shows only once it is
/// placed past the edge (`out_of_sight`).
pub fn stay_behind() {
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::sel;
    if !behind() {
        return;
    }
    extern "C-unwind" fn nothing(_: &AnyObject, _: Sel, _: *mut AnyObject) {}
    for class in [c"GPUIWindow", c"GPUIPanel"].into_iter().filter_map(AnyClass::get) {
        for asked in [sel!(orderFront:), sel!(makeKeyAndOrderFront:), sel!(miniaturize:), sel!(zoom:), sel!(toggleFullScreen:)] {
            // SAFETY: each takes the sender alone and answers nothing, as its
            // type says ("v@:@"), and no window of the class is made yet.
            unsafe { objc2::ffi::class_addMethod(std::ptr::from_ref(class).cast_mut(), asked, std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject), Imp>(nothing), c"v@:@".as_ptr()) };
        }
    }
}

/// A window of a copy out of the person's way on the screen, all of it but a
/// strip a point wide past the edge of the screen farthest right: the system
/// draws no window that is wholly out of sight.
pub fn out_of_sight(native: &objc2_app_kit::NSWindow) {
    native.setIgnoresMouseEvents(true);
    let Some(corner) = far_corner() else { return };
    // Put on the screen, a window past its edge is brought back whole into
    // it by the system: it is clear until it is put past the edge again, and
    // never shows if it did not go.
    native.setAlphaValue(0.);
    native.setFrameTopLeftPoint(corner);
    native.orderFrontRegardless();
    native.setFrameTopLeftPoint(corner);
    if native.frame().origin.x < corner.x {
        eprintln!("kotoba: a window would not go out of sight, and is not shown");
        return native.orderOut(None);
    }
    native.setAlphaValue(1.);
}

/// Where such a window has its top left: the foot of the farthest screen's
/// right edge, a point in from both.
pub fn far_corner() -> Option<objc2_foundation::NSPoint> {
    let screens = objc2_app_kit::NSScreen::screens(objc2::MainThreadMarker::new()?);
    let far = screens.iter().map(|s| s.frame()).max_by(|a, b| (a.origin.x + a.size.width).total_cmp(&(b.origin.x + b.size.width)))?;
    Some(objc2_foundation::NSPoint::new(far.origin.x + far.size.width - 1., far.origin.y + 1.))
}

/// Whether this is a copy a script drives, with a home of its own. It is
/// another program's child, and has that one's permissions in the system's
/// eyes: with Accessibility among them it would watch the person's keys and
/// paste into whatever they are working in. It does neither, unless
/// `KOTOBA_OUTSIDE` says that control is what is looked at.
pub fn apart() -> bool {
    behind() || std::env::var_os("KOTOBA_HOME").is_some() && std::env::var_os("KOTOBA_OUTSIDE").is_none()
}

/// A file shown in Finder, and nothing said by one a script drives.
pub fn reveal(path: &Path) {
    if apart() {
        eprintln!("kotoba: shows {}", path.display());
        return;
    }
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(path).status();
    });
}

/// A file or a folder put in the trash.
pub fn trash(path: &Path) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None).map_err(|e| e.localizedDescription().to_string())
}

/// The window hears of the pointer only where the window is what the
/// pointer is over. AppKit sends every move to the active window, wherever
/// the pointer is, and what opens from another app's menu bar icon (a
/// calendar, a list) does not take that from it: with the pointer on such
/// a panel, what lay under it in the window lit up and showed its label.
/// The window server is asked which window is in front at that point, of
/// any app. When it is not this one the window is told once that the
/// pointer is far outside it, and nothing more until it is back. A move
/// with a button down is another event, and a drag goes on.
pub fn hover_only_in_sight() {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSWindow};
    use objc2_foundation::NSPoint;
    use std::ptr::NonNull;
    thread_local! {
        /// The window last told so, by its number.
        static TOLD: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    }
    let seen = block2::RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        let as_it_is = event.as_ptr();
        let Some(mtm) = objc2::MainThreadMarker::new() else { return as_it_is };
        let event = unsafe { event.as_ref() };
        let Some(window) = event.window(mtm) else { return as_it_is };
        let (ours, at) = (window.windowNumber(), window.convertPointToScreen(event.locationInWindow()));
        if NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm) == ours {
            TOLD.set(0);
            return as_it_is;
        }
        if TOLD.replace(ours) == ours {
            return std::ptr::null_mut();
        }
        let out = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            NSEventType::MouseMoved,
            NSPoint::new(-10000., -10000.),
            event.modifierFlags(),
            event.timestamp(),
            ours,
            None,
            0,
            0,
            0.,
        );
        out.map_or(as_it_is, Retained::autorelease_return)
    });
    // Kept for as long as the app runs.
    std::mem::forget(unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::MouseMoved, &seen) });
}

/// The menu of that name is the one the system lists the open windows in.
/// gpui names it by the English word alone.
pub fn name_window_menu(name: &str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let menu = app.mainMenu().and_then(|m| m.itemWithTitle(&objc2_foundation::NSString::from_str(name))).and_then(|i| i.submenu());
    if let Some(menu) = menu {
        app.setWindowsMenu(Some(&menu));
    }
}

/// The menu of that name is the system's Help menu, which has a search of every
/// menu at its head.
pub fn name_help_menu(name: &str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let menu = app.mainMenu().and_then(|m| m.itemWithTitle(&objc2_foundation::NSString::from_str(name))).and_then(|i| i.submenu());
    if let Some(menu) = menu {
        app.setHelpMenu(Some(&menu));
    }
}

/// The menus at the screen's top and what each holds, for a probe.
pub fn menu_names() -> Vec<(String, Vec<String>)> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let Some(main) = MainThreadMarker::new().and_then(|mtm| NSApplication::sharedApplication(mtm).mainMenu()) else { return Vec::new() };
    main.itemArray().iter().map(|m| (m.title().to_string(), m.submenu().map(|s| s.itemArray().iter().map(|i| i.title().to_string()).collect()).unwrap_or_default())).collect()
}

/// A message each time the Mac wakes: what waits on a timer does not count
/// the time it slept, and looks at the clock again.
pub fn wakes() -> futures::channel::mpsc::UnboundedReceiver<()> {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification};
    use objc2_foundation::{NSNotification, NSOperationQueue};
    let (tx, rx) = futures::channel::mpsc::unbounded();
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        let _ = tx.unbounded_send(());
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // Kept for the app's life, as the key monitor is.
    std::mem::forget(unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidWakeNotification), None, Some(&NSOperationQueue::mainQueue()), &block) });
    rx
}

/// The window's own view, which gpui draws in and takes its keys by.
fn ns_view(window: &gpui::Window) -> Option<&objc2_app_kit::NSView> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    unsafe { (handle.ns_view.as_ptr() as *const objc2_app_kit::NSView).as_ref() }
}

/// What the keyboard and the pointer do in this app, for dictation's key
/// when it is modifiers tapped alone (`dictate::TapWatch`): the Mac's
/// modifier flags when the keys held change, with its count of presses
/// (`outside::presses`), `None` for a key pressed or a click. gpui says
/// which modifiers are held but not on which side, so this is AppKit's own
/// monitor, which sees every event the app is sent and lets it through as
/// it was. Only while the app is the active one, as any other key of the
/// window's.
pub fn key_events() -> futures::channel::mpsc::UnboundedReceiver<Option<(u64, u32)>> {
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};
    let (tx, rx) = futures::channel::mpsc::unbounded();
    let mask = NSEventMask::FlagsChanged | NSEventMask::KeyDown | NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let handler = block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        let e = unsafe { event.as_ref() };
        let said = (e.r#type() == NSEventType::FlagsChanged).then(|| (e.modifierFlags().0 as u64, outside::presses()));
        let _ = tx.unbounded_send(said);
        event.as_ptr()
    });
    // Kept for the app's life: AppKit holds the handler until the
    // monitor is removed, and it never is.
    std::mem::forget(unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &handler) });
    rx
}

/// What the Mac does with Fn, the globe key, pressed alone: Keyboard
/// settings, "Press 🌐 key to" (`AppleFnUsageType` in HIToolbox's
/// domain). `None` when it does nothing; otherwise what it does, by a
/// word the window puts in a sentence of its language (`input`, `emoji`,
/// `dictation`), empty when the value is not one known here. A Mac that never had it set has a job for the key, so no
/// value is a job too. Asks `defaults`, so off the main thread.
pub fn fn_key_use() -> Option<&'static str> {
    let probe = FN_USE_PROBE.load(std::sync::atomic::Ordering::Relaxed);
    let value = if probe >= 0 {
        probe.to_string()
    } else {
        let out = std::process::Command::new("defaults").args(["read", "com.apple.HIToolbox", "AppleFnUsageType"]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    match value.as_str() {
        "0" => None,
        "1" => Some("input"),
        "2" => Some("emoji"),
        "3" => Some("dictation"),
        _ => Some(""),
    }
}
/// Elsewhere the key has no such setting.

/// `KOTOBA_GO=fnuse:<n>`: the value `fn_key_use` reads in place of the
/// Mac's, so the guidance can be seen without touching Keyboard settings.
pub static FN_USE_PROBE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// Whether F1 to F12 on an Apple keyboard are standard function keys
/// ("Use F1, F2, etc. keys as standard function keys", in Keyboard
/// Shortcuts, Function Keys). Off, which a Mac that never had it set
/// is, each does what is printed on it, and is an F key only with Fn
/// held. Asks `defaults`, so off the main thread.
pub fn f_keys_standard() -> bool {
    let probe = F_STATE_PROBE.load(std::sync::atomic::Ordering::Relaxed);
    if probe >= 0 {
        return probe == 1;
    }
    std::process::Command::new("defaults").args(["read", "-g", "com.apple.keyboard.fnState"]).output().is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "1")
}
/// Elsewhere F keys are F keys.

/// `KOTOBA_GO=fstate:<0|1>`: the value `f_keys_standard` reads in place
/// of the Mac's.
pub static F_STATE_PROBE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// Every other Kotoba running as an app, the release's or the build's,
/// asked to quit, and made to if it is still there a few seconds on: two
/// would each take dictation's key and write everything twice. The one
/// opened last stays.
pub fn end_other_kotobas() {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;
    let me = std::process::id() as i32;
    let mut others = Vec::new();
    for id in ["com.pingfanhu.kotoba", "com.pingfanhu.kotoba.dev"] {
        for app in NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(id)).iter() {
            let pid = app.processIdentifier();
            if pid != me && pid > 0 {
                // Its quit lets its models go (`on_app_quit`).
                app.terminate();
                others.push(pid);
            }
        }
    }
    if others.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        for pid in others {
            if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
                if !app.isTerminated() {
                    app.forceTerminate();
                }
            }
        }
    });
}

/// Keyboard settings in System Settings, where Fn's use is set.
pub const KEYBOARD_SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.Keyboard-Settings.extension";

/// This thread's work is what the person waits for: one of our own starts at
/// the ordinary priority, behind every build on the Mac.
pub fn waited_for() {
    extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    const USER_INITIATED: u32 = 0x19;
    // SAFETY: it takes two numbers and changes this thread alone.
    unsafe { pthread_set_qos_class_self_np(USER_INITIATED, 0) };
}

/// A sound of the app's own (a WAV file's bytes) played once, quietly:
/// dictation's start and stop. On a thread of its own: `play` waits for
/// the Mac's sound output to wake, near half a second once it has been
/// quiet for a few seconds, and on the main thread that held the pill's
/// first moments, which were over by its next frame. What comes back
/// says when the sound has begun.
pub fn play_sound(wav: &'static [u8]) -> futures::channel::oneshot::Receiver<()> {
    use std::sync::{mpsc, OnceLock};
    type Asked = (&'static [u8], futures::channel::oneshot::Sender<()>);
    static CHIMES: OnceLock<mpsc::Sender<Asked>> = OnceLock::new();
    let chimes = CHIMES.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Asked>();
        let _ = std::thread::Builder::new().name("kotoba-chimes".into()).spawn(move || {
            use objc2::AllocAnyThread as _;
            use objc2_app_kit::NSSound;
            use objc2_foundation::NSData;
            // Held until the next, or it stops as it starts.
            let mut playing = None;
            while let Ok((wav, began)) = rx.recv() {
                objc2::rc::autoreleasepool(|_| {
                    let data = NSData::with_bytes(wav);
                    if let Some(sound) = NSSound::initWithData(NSSound::alloc(), &data) {
                        // At 0.5 the chimes stood out over what else was
                        // playing; 0.35 and 0.28 were still more than wanted.
                        // A run a script drives is heard by nobody.
                        let silent = ["KOTOBA_GO", "KOTOBA_SHOT"].iter().any(|v| std::env::var_os(v).is_some());
                        sound.setVolume(if silent { 0. } else { 0.2 });
                        sound.play();
                        playing = Some(sound);
                    }
                });
                let _ = began.send(());
            }
        });
        tx
    });
    let (began, begun) = futures::channel::oneshot::channel();
    // One a script drives makes no sound beside the person's work.
    if apart() {
        let _ = began.send(());
        return begun;
    }
    let _ = chimes.send((wav, began));
    begun
}

/// A picture of the app's own window, written to `path` as a PNG, for
/// looking at a state from a script (`KOTOBA_SHOT`). A process may capture
/// its own windows without Screen Recording access, which the terminal
/// that runs a probe usually lacks. `CGWindowListCreateImage` is looked
/// up by name: newer SDKs mark it unavailable in favor of
/// ScreenCaptureKit, which wants that access, while the function itself
/// is still there and still captures a window of the caller's own.
pub fn shoot_window(window: &gpui::Window, path: &std::path::Path) -> Result<(), String> {
    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return Err("not an AppKit window".into()) };
    let view = unsafe { (handle.ns_view.as_ptr() as *const NSView).as_ref() }.ok_or("no view")?;
    let number = view.window().ok_or("the view has no window")?.windowNumber();
    shoot_number(number, path)
}

/// A picture of one of the app's own windows by its number (`shoot_window`).
pub fn shoot_number(number: isize, path: &std::path::Path) -> Result<(), String> {
    use std::ffi::{c_char, c_void, CString};
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }
    type Capture = unsafe extern "C" fn(Rect, u32, u32, u32) -> *mut c_void;
    #[link(name = "ImageIO", kind = "framework")]
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn CFURLCreateFromFileSystemRepresentation(alloc: *const c_void, path: *const u8, len: isize, is_dir: u8) -> *mut c_void;
        fn CFStringCreateWithCString(alloc: *const c_void, text: *const c_char, encoding: u32) -> *mut c_void;
        fn CGImageDestinationCreateWithURL(url: *mut c_void, kind: *mut c_void, count: usize, options: *const c_void) -> *mut c_void;
        fn CGImageDestinationAddImage(dest: *mut c_void, image: *mut c_void, properties: *const c_void);
        fn CGImageDestinationFinalize(dest: *mut c_void) -> u8;
        fn CFRelease(obj: *mut c_void);
    }

    let bytes = path.as_os_str().as_bytes();
    unsafe {
        // RTLD_DEFAULT, then: no rectangle (the window's own bounds),
        // only this window, without its shadow.
        let capture = dlsym(-2isize as *mut c_void, c"CGWindowListCreateImage".as_ptr());
        if capture.is_null() {
            return Err("this system has no CGWindowListCreateImage".into());
        }
        let capture: Capture = std::mem::transmute(capture);
        let null = Rect { x: f64::INFINITY, y: f64::INFINITY, w: 0.0, h: 0.0 };
        // `KOTOBA_SHOT_FRAME=1` keeps what the system draws around the
        // window, its shadow and its rim.
        let framing = if std::env::var_os("KOTOBA_SHOT_FRAME").is_some() { 0 } else { 1 };
        let image = capture(null, 1 << 3, number as u32, framing);
        if image.is_null() {
            return Err("the window could not be captured".into());
        }
        let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 0);
        let png = CString::new("public.png").unwrap();
        let kind = CFStringCreateWithCString(std::ptr::null(), png.as_ptr(), 0x0800_0100);
        let dest = CGImageDestinationCreateWithURL(url, kind, 1, std::ptr::null());
        let written = if dest.is_null() {
            false
        } else {
            CGImageDestinationAddImage(dest, image, std::ptr::null());
            let ok = CGImageDestinationFinalize(dest) != 0;
            CFRelease(dest);
            ok
        };
        CFRelease(kind);
        CFRelease(url);
        CFRelease(image);
        if written { Ok(()) } else { Err(format!("could not write {}", path.display())) }
    }
}

// Dictation in other apps. What is pressed while another app is in front
// is seen through an event tap, and the words go into that app by a paste:
// both need Accessibility, which the person grants in System Settings.


/// What was pressed while another app was in front (`outside_keys`).
#[derive(Debug, Clone, Copy)]
pub enum Outside {
    /// The modifiers held changed: the Mac's flags, and its count of
    /// presses as they did (`outside::presses`).
    Flags(u64, u32),
    /// Any other key, or a click.
    Other,
    /// Dictation's key, when it is a key and not a tap. Kept from the app.
    Key,
    /// Control's key, as dictation's. Kept from the app.
    ControlKey,
    /// Escape while dictation listens or writes. Kept from the app.
    Escape,
}

mod outside {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};

    type Ref = *mut c_void;
    type TapCallback = extern "C" fn(proxy: Ref, kind: u32, event: Ref, info: Ref) -> Ref;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: Ref) -> bool;
        static kAXTrustedCheckOptionPrompt: Ref;
        fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, callback: TapCallback, info: Ref) -> Ref;
        fn CGEventTapEnable(tap: Ref, enable: bool);
        fn CGEventTapIsEnabled(tap: Ref) -> bool;
        fn CGEventGetFlags(event: Ref) -> u64;
        fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
        fn CGEventGetIntegerValueField(event: Ref, field: u32) -> i64;
        fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
        fn CGEventSetFlags(event: Ref, flags: u64);
        fn CGEventPost(tap: u32, event: Ref);
        fn CGEventSourceCounterForEventType(state: i32, kind: u32) -> u32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFMachPortCreateRunLoopSource(alloc: Ref, port: Ref, order: isize) -> Ref;
        fn CFRunLoopGetMain() -> Ref;
        fn CFRunLoopAddSource(rl: Ref, source: Ref, mode: Ref);
        fn CFDictionaryCreate(alloc: Ref, keys: *const Ref, values: *const Ref, n: isize, key_cb: Ref, value_cb: Ref) -> Ref;
        fn CFRelease(r: Ref);
        fn CFMachPortIsValid(port: Ref) -> bool;
        static kCFRunLoopCommonModes: Ref;
        static kCFBooleanTrue: Ref;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
    }

    const SESSION_TAP: u32 = 1;
    const HID_TAP: u32 = 0;
    const KEY_DOWN: u32 = 10;
    const FLAGS_CHANGED: u32 = 12;
    const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const DISABLED_BY_USER: u32 = 0xFFFF_FFFF;
    const KEYCODE_FIELD: u32 = 9;
    const AUTOREPEAT_FIELD: u32 = 8;
    const USER_DATA_FIELD: u32 = 42;
    const ESCAPE: i64 = 53;
    /// ⌘, ⇧, ⌃ and ⌥, of the Mac's flags.
    pub const MODS: u64 = 0x10_0000 | 0x2_0000 | 0x4_0000 | 0x8_0000;

    static PORT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    /// Dictation's key as the key's code and the modifiers with it; 0 for
    /// none (a tap, or nothing bound). The code is in the low 16 bits.
    pub static KEY: AtomicU64 = AtomicU64::new(0);
    pub static CONTROL_KEY: AtomicU64 = AtomicU64::new(0);
    pub static ESCAPE_TAKEN: AtomicBool = AtomicBool::new(false);

    pub fn trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    /// How many keys and clicks the Mac has had from the hands on it, whoever
    /// they went to: a number alone. What a tap of modifiers is told from a
    /// shortcut by where another app kept the shortcut's key
    /// (`dictate::TapWatch::counted`). Scrolls are left out: a page goes on
    /// by itself after a flick, and a tap made meanwhile is still one.
    pub fn presses() -> u32 {
        const FROM_THE_HARDWARE: i32 = 1;
        [KEY_DOWN, 1, 3, 25].iter().fold(0, |n, kind| n.wrapping_add(unsafe { CGEventSourceCounterForEventType(FROM_THE_HARDWARE, *kind) }))
    }

    /// Asks the system to list the app in Accessibility, with its own
    /// prompt the first time.
    pub fn ask_trust() -> bool {
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt];
            let values = [kCFBooleanTrue];
            let options = CFDictionaryCreate(std::ptr::null_mut(), keys.as_ptr(), values.as_ptr(), 1, &kCFTypeDictionaryKeyCallBacks as *const c_void as Ref, &kCFTypeDictionaryValueCallBacks as *const c_void as Ref);
            let ok = AXIsProcessTrustedWithOptions(options);
            CFRelease(options);
            ok
        }
    }

    extern "C" fn seen(_proxy: Ref, kind: u32, event: Ref, info: Ref) -> Ref {
        if kind == DISABLED_BY_TIMEOUT || kind == DISABLED_BY_USER {
            let port = PORT.load(Ordering::Relaxed);
            if !port.is_null() {
                unsafe { CGEventTapEnable(port, true) };
            }
            return event;
        }
        // Control's own keys and clicks: an Escape it presses stops nothing.
        if unsafe { CGEventGetIntegerValueField(event, USER_DATA_FIELD) } == super::POSTED {
            return event;
        }
        // The app's own keys are its local monitor's (`key_events`).
        if super::app_is_active() {
            return event;
        }
        let tx = unsafe { &*(info as *const futures::channel::mpsc::UnboundedSender<super::Outside>) };
        let said = match kind {
            FLAGS_CHANGED => super::Outside::Flags(unsafe { CGEventGetFlags(event) }, presses()),
            KEY_DOWN => {
                let code = unsafe { CGEventGetIntegerValueField(event, KEYCODE_FIELD) };
                let mods = unsafe { CGEventGetFlags(event) } & MODS;
                let key = KEY.load(Ordering::Relaxed);
                if code == ESCAPE && mods == 0 && ESCAPE_TAKEN.load(Ordering::Relaxed) {
                    let _ = tx.unbounded_send(super::Outside::Escape);
                    return std::ptr::null_mut();
                }
                for (key, said) in [(key, super::Outside::Key), (CONTROL_KEY.load(Ordering::Relaxed), super::Outside::ControlKey)] {
                    if key != 0 && code as u64 == key & 0xFFFF && mods == key & MODS {
                        if unsafe { CGEventGetIntegerValueField(event, AUTOREPEAT_FIELD) } == 0 {
                            let _ = tx.unbounded_send(said);
                        }
                        return std::ptr::null_mut();
                    }
                }
                super::Outside::Other
            }
            _ => super::Outside::Other,
        };
        let _ = tx.unbounded_send(said);
        event
    }

    /// The tap, on the main run loop, for the app's life. False when the
    /// system refuses it: Accessibility is not granted.
    pub fn start(tx: futures::channel::mpsc::UnboundedSender<super::Outside>) -> bool {
        let mask = [KEY_DOWN, FLAGS_CHANGED, 1, 3, 25].iter().fold(0u64, |m, t| m | 1 << t);
        let info = Box::into_raw(Box::new(tx)) as Ref;
        let port = unsafe { CGEventTapCreate(SESSION_TAP, 0, 0, mask, seen, info) };
        if port.is_null() {
            drop(unsafe { Box::from_raw(info as *mut futures::channel::mpsc::UnboundedSender<super::Outside>) });
            return false;
        }
        PORT.store(port, Ordering::Relaxed);
        unsafe {
            let source = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), port, 0);
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            CFRelease(source);
            CGEventTapEnable(port, true);
        }
        true
    }

    /// The tap made earlier, switched on again when the system switched it
    /// off (Accessibility taken away and given back). False when there is
    /// none, or it will not come back on, and a new one is wanted.
    pub fn revive() -> bool {
        let port = PORT.load(Ordering::Relaxed);
        if port.is_null() || !unsafe { CFMachPortIsValid(port) } {
            return false;
        }
        unsafe {
            CGEventTapEnable(port, true);
            CGEventTapIsEnabled(port)
        }
    }

    /// ⌘V, as if pressed.
    pub fn press_paste() {
        const V: u16 = 9;
        const CMD: u64 = 0x10_0000;
        unsafe {
            for down in [true, false] {
                let e = CGEventCreateKeyboardEvent(std::ptr::null_mut(), V, down);
                if e.is_null() {
                    return;
                }
                CGEventSetFlags(e, CMD);
                // Not a key of the person's, for the tap (`seen`).
                CGEventSetIntegerValueField(e, USER_DATA_FIELD, super::POSTED);
                CGEventPost(HID_TAP, e);
                CFRelease(e);
            }
        }
    }
}

/// What marks an event as Kotoba's own (`act::post`).
pub const POSTED: i64 = 0x6B6F_746F;

/// Whether this app is the one in front.
fn app_is_active() -> bool {
    use objc2_app_kit::NSRunningApplication;
    NSRunningApplication::currentApplication().isActive()
}

/// Whether the app may watch keys pressed in other apps and press keys in
/// them: Accessibility, in System Settings.
pub fn trusted() -> bool {
    !apart() && outside::trusted()
}

/// A message each time Accessibility's list changes, for any app: the
/// system's own notice, so nothing asks over and over.
pub fn trust_changes() -> futures::channel::mpsc::UnboundedReceiver<()> {
    use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSOperationQueue, NSString};
    let (tx, rx) = futures::channel::mpsc::unbounded();
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        let _ = tx.unbounded_send(());
    });
    let center = NSDistributedNotificationCenter::defaultCenter();
    let observer = unsafe { center.addObserverForName_object_queue_usingBlock(Some(&NSString::from_str("com.apple.accessibility.api")), None, Some(&NSOperationQueue::mainQueue()), &block) };
    // Kept for the app's life, as the key monitor is.
    std::mem::forget(observer);
    rx
}

/// The system's own question, which puts the app in Accessibility's
/// list and offers to open it there.
pub fn ask_trust() -> bool {
    !apart() && outside::ask_trust()
}

/// The tap over other apps switched back on, when there is one: true
/// when it is on.
pub fn revive_outside_keys() -> bool {
    outside::revive()
}

/// What is pressed while another app is in front, for dictation started
/// and stopped there. None until Accessibility is granted; asked again
/// once it is.
pub fn outside_keys() -> Option<futures::channel::mpsc::UnboundedReceiver<Outside>> {
    if apart() {
        return None;
    }
    let (tx, rx) = futures::channel::mpsc::unbounded();
    outside::start(tx).then_some(rx)
}

/// Dictation's key as the tap matches it in other apps: a gpui binding
/// ("cmd-shift-d"), or None for a tap of modifiers or a key that has no
/// code here.
pub fn set_outside_key(binding: Option<&gpui::Keystroke>, control: bool) {
    let code = binding.and_then(|k| key_code(&k.key).map(|c| (c, k)));
    let packed = code.map_or(0, |(c, k)| {
        let m = &k.modifiers;
        let mut mods = 0u64;
        if m.platform {
            mods |= 0x10_0000;
        }
        if m.shift {
            mods |= 0x2_0000;
        }
        if m.control {
            mods |= 0x4_0000;
        }
        if m.alt {
            mods |= 0x8_0000;
        }
        mods | c as u64
    });
    if control {
        outside::CONTROL_KEY.store(packed, std::sync::atomic::Ordering::Relaxed);
    } else {
        outside::KEY.store(packed, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Escape in another app cancels dictation, and is kept from that app,
/// while this is on.
pub fn take_escape(on: bool) {
    outside::ESCAPE_TAKEN.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The Mac's code for a key as gpui names it, on the US layout, as the
/// system's own shortcuts are.
pub fn key_code(key: &str) -> Option<u16> {
    const LETTERS: [u16; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
    const DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    const F: [u16; 20] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_lowercase() {
            return Some(LETTERS[(c as u8 - b'a') as usize]);
        }
        if c.is_ascii_digit() {
            return Some(DIGITS[(c as u8 - b'0') as usize]);
        }
    }
    if let Some(n) = kotoba_core::dictate::f_key(key) {
        return Some(F[n as usize - 1]);
    }
    Some(match key {
        "space" => 49,
        "enter" => 36,
        "tab" => 48,
        "esc" => 53,
        "delete" => 51,
        "forwarddelete" => 117,
        "up" => 126,
        "down" => 125,
        "left" => 123,
        "right" => 124,
        "home" => 115,
        "end" => 119,
        "pageup" => 116,
        "pagedown" => 121,
        "-" => 27,
        "=" => 24,
        "[" => 33,
        "]" => 30,
        "\\" => 42,
        ";" => 41,
        "'" => 39,
        "," => 43,
        "." => 47,
        "/" => 44,
        "`" => 50,
        _ => return None,
    })
}

/// What the general pasteboard holds, every item in every type, to put
/// back after a paste of our own.
pub struct Clipboard {
    items: Vec<Vec<(String, Vec<u8>)>>,
    count: isize,
}

/// The words pasted into the app in front, by the pasteboard and ⌘V. The
/// pasteboard is marked as passing through, which clipboard managers skip;
/// what it held is returned, to be put back once the app has read it.
pub fn paste_words(words: &str) -> Clipboard {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::{NSData, NSString};
    let board = NSPasteboard::generalPasteboard();
    let mut items = Vec::new();
    if let Some(held) = board.pasteboardItems() {
        for item in held.iter() {
            let mut kept = Vec::new();
            for kind in item.types().iter() {
                if let Some(data) = item.dataForType(&kind) {
                    kept.push((kind.to_string(), data.to_vec()));
                }
            }
            items.push(kept);
        }
    }
    board.clearContents();
    unsafe {
        board.setString_forType(&NSString::from_str(words), NSPasteboardTypeString);
        board.setData_forType(Some(&NSData::new()), &NSString::from_str("org.nspasteboard.TransientType"));
    }
    let count = board.changeCount();
    outside::press_paste();
    Clipboard { items, count }
}

/// The pasteboard as it was before `paste_words`, unless something else
/// has been copied since.
pub fn restore_clipboard(was: Clipboard) {
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
    use objc2_foundation::{NSArray, NSData, NSString};
    let board = NSPasteboard::generalPasteboard();
    if board.changeCount() != was.count {
        return;
    }
    board.clearContents();
    if was.items.is_empty() {
        return;
    }
    let objects: Vec<objc2::rc::Retained<ProtocolObject<dyn NSPasteboardWriting>>> = was
        .items
        .iter()
        .map(|kinds| {
            let item = NSPasteboardItem::new();
            for (kind, data) in kinds {
                item.setData_forType(&NSData::with_bytes(data), &NSString::from_str(kind));
            }
            ProtocolObject::from_retained(item)
        })
        .collect();
    board.writeObjects(&NSArray::from_retained_slice(&objects));
}

/// Where the pill that shows dictation in other apps goes: the screen
/// under the pointer, by its display's id and width, and its notch when
/// it has one, as the width of the menu bar on either side of it and the
/// notch's height.
pub struct PillPlace {
    pub display: u32,
    pub width: f32,
    pub notch: Option<(f32, f32, f32)>,
    /// How tall the menu bar stands on this screen; 0 while it is hidden.
    pub bar: f32,
}

pub fn pill_place() -> Option<PillPlace> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSEvent, NSScreen};
    use objc2_foundation::{NSNumber, NSString};
    let mtm = MainThreadMarker::new()?;
    let at = NSEvent::mouseLocation();
    let screens = NSScreen::screens(mtm);
    let screen = screens
        .iter()
        .find(|s| {
            let f = s.frame();
            at.x >= f.origin.x && at.x < f.origin.x + f.size.width && at.y >= f.origin.y && at.y < f.origin.y + f.size.height
        })
        .or_else(|| screens.firstObject())?;
    let id = screen.deviceDescription().objectForKey(&NSString::from_str("NSScreenNumber"))?;
    let id = id.downcast_ref::<NSNumber>()?.unsignedIntValue();
    let width = screen.frame().size.width as f32;
    let top = screen.safeAreaInsets().top as f32;
    let notch = (top > 0.).then(|| (screen.auxiliaryTopLeftArea().size.width as f32, screen.auxiliaryTopRightArea().size.width as f32, top));
    // What the menu bar leaves of the screen, not `NSStatusBar`'s
    // thickness, which said 22 over a bar 30 tall.
    let (frame, visible) = (screen.frame(), screen.visibleFrame());
    let bar = ((frame.origin.y + frame.size.height) - (visible.origin.y + visible.size.height)) as f32;
    Some(PillPlace { display: id, width, notch, bar })
}

/// The pill's window made to stay over every app and every space, never
/// in the way of the pointer, and drawn with no shadow of the system's.
/// It has no title bar, so the system lets it stand over the menu bar,
/// against the screen's top edge.
pub fn float_pill(window: &gpui::Window) {
    use objc2_app_kit::NSWindowStyleMask;
    let Some(view) = ns_view(window) else { return };
    let Some(native) = view.window() else { return };
    native.setIgnoresMouseEvents(true);
    native.setHidesOnDeactivate(false);
    native.setHasShadow(false);
    native.setStyleMask(NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel);
    if behind() {
        return out_of_sight(&native);
    }
    if let Some(screen) = native.screen() {
        let mut frame = native.frame();
        let top = screen.frame();
        frame.origin.y = top.origin.y + top.size.height - frame.size.height;
        native.setFrame_display(frame, true);
    }
}

/// The window kept over every other app's, for a probe, or out of the
/// person's sight (`behind`).
pub fn keep_on_top(window: &gpui::Window) {
    if let Some(native) = ns_view(window).and_then(|v| v.window()) {
        native.setLevel(objc2_app_kit::NSFloatingWindowLevel);
        if behind() {
            out_of_sight(&native);
        }
    }
}


// Kotoba is a menu bar app: no Dock icon, one item at the menu bar's
// right, and the settings window opened from it. One click on the item
// opens the settings, the other shows its menu.

/// One choice in the menu bar item's menu: what it is called back by,
/// its name, its icon (an SVG drawn as the window draws it), the key
/// shown beside it, whether a line comes before it, and whether there is
/// something for it to do.
pub struct MenuLine {
    pub key: &'static str,
    pub title: String,
    pub icon: std::borrow::Cow<'static, [u8]>,
    pub keys: &'static str,
    pub gap: bool,
    pub live: bool,
}

/// What the menu bar item was asked for: the settings, by the click that
/// opens them, or a choice from its menu, by its key.
#[derive(Clone, Copy, Debug)]
pub enum MenuPick {
    Settings,
    Line(&'static str),
}

mod menu_bar {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    use futures::channel::mpsc::UnboundedSender;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
    use objc2::{define_class, msg_send, sel, AllocAnyThread as _, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSApplication, NSBitmapImageRep, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
    use objc2_foundation::{NSData, NSSize, NSString};

    use super::{MenuLine, MenuPick};

    static PICKS: OnceLock<UnboundedSender<MenuPick>> = OnceLock::new();
    /// The menu's choices by their tags.
    static KEYS: OnceLock<Vec<&'static str>> = OnceLock::new();
    /// A left click shows the menu, and a right click opens the settings.
    static MENU_ON_LEFT: AtomicBool = AtomicBool::new(false);

    thread_local! {
        /// The item and its menu, for the app's life: the item goes from
        /// the bar when it is let go.
        static ITEM: RefCell<Option<(Retained<NSStatusItem>, Retained<NSMenu>)>> = const { RefCell::new(None) };
        /// Where the menu's picture goes, for a probe (`shoot_menu`).
        static SHOT: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
        /// What the item and the menu call, which they hold weakly.
        static TARGET: RefCell<Option<Retained<Target>>> = const { RefCell::new(None) };
    }

    fn send(pick: MenuPick) {
        if let Some(tx) = PICKS.get() {
            let _ = tx.unbounded_send(pick);
        }
    }

    define_class!(
        // The item and the menu's choices call here, on the main thread,
        // and what was asked goes on to the app as a message.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "KotobaMenuTarget"]
        struct Target;

        unsafe impl NSObjectProtocol for Target {}

        impl Target {
            /// A click on the item, either button. A left click with
            /// Control held is a right one, as everywhere on a Mac.
            #[unsafe(method(clicked:))]
            fn clicked(&self, _sender: Option<&AnyObject>) {
                let mtm = self.mtm();
                let right = NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|e| e.r#type() == NSEventType::RightMouseUp || e.modifierFlags().contains(NSEventModifierFlags::Control));
                if right == MENU_ON_LEFT.load(Ordering::Relaxed) {
                    send(MenuPick::Settings);
                    return;
                }
                show_menu(mtm);
            }

            /// For a probe: a picture of each window the menu put up,
            /// taken while it is shown, and the menu closed.
            #[unsafe(method(shoot:))]
            fn shoot(&self, _sender: Option<&AnyObject>) {
                let mtm = self.mtm();
                if let Some(path) = SHOT.with(|s| s.borrow_mut().take()) {
                    for (i, w) in NSApplication::sharedApplication(mtm).windows().iter().filter(|w| w.isVisible()).enumerate() {
                        let class = w.class().name().to_string_lossy().into_owned();
                        let named = path.with_file_name(format!("{}-{i}.png", path.file_stem().unwrap_or_default().to_string_lossy()));
                        eprintln!("kotoba: window {i} {class} {:?} {:?}", w.frame(), super::shoot_number(w.windowNumber(), &named));
                    }
                }
                if let Some((_, menu)) = ITEM.with(|i| i.borrow().clone()) {
                    menu.cancelTracking();
                }
            }

            #[unsafe(method(pick:))]
            fn pick(&self, sender: Option<&NSMenuItem>) {
                let key = sender.and_then(|s| KEYS.get()?.get(usize::try_from(s.tag()).ok()?).copied());
                if let Some(key) = key {
                    send(MenuPick::Line(key));
                }
            }
        }
    );

    impl Target {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    /// The menu, under the item. It is the item's only while it is shown,
    /// so the click that opens the settings reaches the target; the click
    /// below returns once the menu has closed.
    fn show_menu(mtm: MainThreadMarker) {
        let Some((status, menu)) = ITEM.with(|i| i.borrow().clone()) else { return };
        status.setMenu(Some(&menu));
        if let Some(button) = status.button(mtm) {
            unsafe { button.performClick(None) };
        }
        status.setMenu(None);
    }

    /// An icon for a menu's line from its SVG, at the menu's 16 points,
    /// drawn for one and two pixels a point, as a template the system
    /// tints for the light, the dark and the highlighted line.
    fn line_image(svg: &[u8]) -> Option<Retained<NSImage>> {
        let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
        let image = NSImage::initWithSize(NSImage::alloc(), NSSize::new(16., 16.));
        for scale in [1u32, 2] {
            let side = 16 * scale;
            let mut pixmap = resvg::tiny_skia::Pixmap::new(side, side)?;
            let k = side as f32 / tree.size().width();
            resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut pixmap.as_mut());
            let png = pixmap.encode_png().ok()?;
            let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&png))?;
            rep.setSize(NSSize::new(16., 16.));
            image.addRepresentation(&rep);
        }
        image.setTemplate(true);
        Some(image)
    }

    pub fn install(tx: UnboundedSender<MenuPick>, lines: &[MenuLine], menu_on_left: bool, shown: bool) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let _ = PICKS.set(tx);
        let _ = KEYS.set(lines.iter().map(|l| l.key).collect());
        MENU_ON_LEFT.store(menu_on_left, Ordering::Relaxed);
        let target = Target::new(mtm);
        let menu = NSMenu::new(mtm);
        // Which of its choices can be pressed is said here (`set_lines`).
        menu.setAutoenablesItems(false);
        for (i, line) in lines.iter().enumerate() {
            if line.gap {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(&line.title), Some(sel!(pick:)), &NSString::from_str(line.keys)) };
            unsafe { it.setTarget(Some(&target)) };
            it.setTag(i as isize);
            it.setEnabled(line.live);
            it.setImage(line_image(&line.icon).as_deref());
            // An app built on the macOS 27 SDK has its menus' images
            // hidden unless each item asks for its own
            // (`preferredImageVisibility`, `.visible` = 1); before 27
            // there is no such choice and they are always drawn.
            if it.respondsToSelector(sel!(setPreferredImageVisibility:)) {
                let _: () = unsafe { msg_send![&*it, setPreferredImageVisibility: 1isize] };
            }
            menu.addItem(&it);
        }
        let bar = NSStatusBar::systemStatusBar();
        let status = bar.statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = status.button(mtm) {
            let data = NSData::with_bytes(include_bytes!("../assets/icons/menubar.png"));
            if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
                image.setSize(NSSize::new(18., 18.));
                image.setTemplate(true);
                button.setImage(Some(&image));
            }
            button.setToolTip(Some(&NSString::from_str("Kotoba")));
            unsafe {
                button.setTarget(Some(&target));
                button.setAction(Some(sel!(clicked:)));
            }
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        }
        status.setVisible(shown);
        ITEM.with(|i| *i.borrow_mut() = Some((status, menu)));
        TARGET.with(|t| *t.borrow_mut() = Some(target));
    }

    /// The item's frame on the screen, from the top left of the main
    /// screen as a click is posted, and whether it is in the bar.
    pub fn frame() -> Option<(f64, f64, f64, f64, bool)> {
        let mtm = MainThreadMarker::new()?;
        let (status, _) = ITEM.with(|i| i.borrow().clone())?;
        let window = status.button(mtm)?.window()?;
        let f = window.frame();
        let top = objc2_app_kit::NSScreen::screens(mtm).firstObject()?.frame().size.height;
        Some((f.origin.x, top - f.origin.y - f.size.height, f.size.width, f.size.height, status.isVisible()))
    }

    /// For a probe: the menu shown, and a moment later, from inside its
    /// tracking, its picture written beside `path` and the menu closed.
    pub fn shoot(path: std::path::PathBuf) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let Some(target) = TARGET.with(|t| t.borrow().clone()) else { return };
        SHOT.with(|s| *s.borrow_mut() = Some(path));
        let modes = objc2_foundation::NSArray::from_slice(&[unsafe { objc2_foundation::NSRunLoopCommonModes }]);
        let _: () = unsafe { msg_send![&*target, performSelector: sel!(shoot:), withObject: None::<&AnyObject>, afterDelay: 0.8f64, inModes: &*modes] };
        show_menu(mtm);
    }

    /// Each choice of the menu as it is now, by its tag: the language
    /// changed, a version waits, there is a dictation to copy.
    pub fn set_lines(lines: &[MenuLine]) {
        ITEM.with(|i| {
            if let Some((_, menu)) = i.borrow().as_ref() {
                for (tag, line) in lines.iter().enumerate() {
                    if let Some(item) = menu.itemWithTag(tag as isize) {
                        item.setTitle(&NSString::from_str(&line.title));
                        item.setEnabled(line.live);
                        item.setImage(line_image(&line.icon).as_deref());
                    }
                }
            }
        });
    }

    pub fn set(menu_on_left: bool, shown: bool) {
        MENU_ON_LEFT.store(menu_on_left, Ordering::Relaxed);
        ITEM.with(|i| {
            if let Some((status, _)) = i.borrow().as_ref() {
                status.setVisible(shown);
            }
        });
    }
}

/// The menu bar item and its menu of `lines`, whose choices come down
/// the channel; `menu_on_left` swaps the clicks, and `shown` is whether
/// the item is in the bar at all. A copy out of the person's way has none.
pub fn menu_bar(lines: &[MenuLine], menu_on_left: bool, shown: bool) -> futures::channel::mpsc::UnboundedReceiver<MenuPick> {
    let (tx, rx) = futures::channel::mpsc::unbounded();
    if !behind() {
        menu_bar::install(tx, lines, menu_on_left, shown);
    }
    rx
}

/// The settings changed which click shows the menu, or whether the item
/// is in the bar: it changes at once.
pub fn set_menu_bar(menu_on_left: bool, shown: bool) {
    menu_bar::set(menu_on_left, shown);
}

/// The menu's choices as they are now (`menu_bar::set_lines`).
pub fn set_menu_lines(lines: &[MenuLine]) {
    menu_bar::set_lines(lines);
}

/// For a probe: the item's frame (`menu_bar::frame`), and a picture of
/// its menu (`menu_bar::shoot`).
pub fn menu_bar_frame() -> Option<(f64, f64, f64, f64, bool)> {
    menu_bar::frame()
}
pub fn shoot_menu(path: std::path::PathBuf) {
    menu_bar::shoot(path);
}

/// Whether Kotoba opens when the person logs in, as the system has it:
/// the person may change it in System Settings, General, Login Items, so
/// it is read from there and never kept in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Login {
    Off,
    On,
    /// Asked for, and waiting on the person in Login Items.
    Waiting,
}

pub fn login() -> Login {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};
    match unsafe { SMAppService::mainAppService().status() } {
        SMAppServiceStatus::Enabled => Login::On,
        SMAppServiceStatus::RequiresApproval => Login::Waiting,
        _ => Login::Off,
    }
}

/// Kotoba made to open at login, or not, as the app it is: the bundle
/// this process runs from. Never by a copy out of the person's way.
pub fn set_login(on: bool) -> Result<(), String> {
    if behind() {
        eprintln!("kotoba: opens at login: {on}");
        return Ok(());
    }
    use objc2_service_management::SMAppService;
    let app = unsafe { SMAppService::mainAppService() };
    let done = if on { unsafe { app.registerAndReturnError() } } else { unsafe { app.unregisterAndReturnError() } };
    done.map_err(|e| e.localizedDescription().to_string())
}

/// System Settings, at Login Items.
pub fn open_login_items() {
    unsafe { objc2_service_management::SMAppService::openSystemSettingsLoginItems() };
}

// The window's language. On a Mac an app's language is its own
// `AppleLanguages` in its defaults, which System Settings, Language &
// Region, Applications writes, and which the system reads for the app's
// own questions (the microphone's). Kotoba's setting is the same one.

mod languages {
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSArray, NSBundle, NSString, NSUserDefaults};

    const KEY: &str = "AppleLanguages";

    /// `AppleLanguages` as one domain of the defaults has it, alone: not
    /// the search list's, which falls back from the app's to the system's.
    fn list(domain: &str) -> Vec<String> {
        let defaults = NSUserDefaults::standardUserDefaults();
        let Some(dict) = defaults.persistentDomainForName(&NSString::from_str(domain)) else { return Vec::new() };
        let Some(value) = dict.objectForKey(&NSString::from_str(KEY)) else { return Vec::new() };
        let Ok(all) = value.downcast::<NSArray>() else { return Vec::new() };
        all.iter().filter_map(|o| o.downcast::<NSString>().ok().map(|s| s.to_string())).collect()
    }

    pub fn system() -> Vec<String> {
        list("NSGlobalDomain")
    }

    pub fn own() -> Option<String> {
        let id = NSBundle::mainBundle().bundleIdentifier()?;
        list(&id.to_string()).into_iter().next()
    }

    pub fn set_own(code: Option<&str>) {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = NSString::from_str(KEY);
        match code {
            Some(code) => {
                let one = NSArray::from_retained_slice(&[NSString::from_str(code)]);
                let one: &AnyObject = &one;
                unsafe { defaults.setObject_forKey(Some(one), &key) };
            }
            None => defaults.removeObjectForKey(&key),
        }
    }
}

/// The system's preferred languages, in its order, apart from any the
/// app was given of its own.
pub fn system_languages() -> Vec<String> {
    let all = languages::system();
    if all.is_empty() { sys_locale::get_locales().collect() } else { all }
}

/// The language the app was given of its own, if any: by Kotoba's
/// setting or by System Settings.
pub fn own_language() -> Option<String> {
    languages::own()
}

/// The app given a language of its own (a bundle's code, `zh-Hans`), or
/// none, to follow the system's. The defaults are the person's, and a copy
/// out of their way leaves them alone.
pub fn set_own_language(code: Option<&str>) {
    if behind() {
        return;
    }
    languages::set_own(code);
}

/// No Dock icon and no menu of its own at the screen's top: an app of
/// the menu bar. gpui makes every app a regular one as it starts, over
/// the bundle's `LSUIElement`, so this is said again after it. One out of the
/// person's way is of a kind the system never brings to the front.
pub fn stay_in_menu_bar() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let kind = if behind() { NSApplicationActivationPolicy::Prohibited } else { NSApplicationActivationPolicy::Accessory };
    NSApplication::sharedApplication(mtm).setActivationPolicy(kind);
}

/// In the Dock and ⌘-Tab while the settings window is open, as any app
/// with a window is, so it is found again once another app covers it;
/// back to the menu bar alone when it closes.
///
/// An app that leaves the Dock while it is the active one makes the whole
/// menu bar jump. So it first hands the front to the app behind, and
/// leaves the Dock once the system says it is no longer the active one
/// (`docs/window.md`).
pub fn in_dock(on: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    LEAVE_DOCK.set(false);
    if on {
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        return;
    }
    if app.isActive() {
        if let Some(behind) = app_behind() {
            watch_resign();
            LEAVE_DOCK.set(true);
            if behind.activateWithOptions(NSApplicationActivationOptions::empty()) {
                return;
            }
            LEAVE_DOCK.set(false);
        }
    }
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
}

thread_local! {
    /// The Dock is to be left once the app is no longer the active one.
    static LEAVE_DOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RESIGN_WATCHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The app whose window is frontmost on the screen, other than this one,
/// as the system would put in front: Finder, the desktop's, when no
/// other app has a window there.
fn app_behind() -> Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>> {
    use objc2::rc::Retained;
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut NSArray<NSDictionary<NSString, objc2::runtime::AnyObject>>;
    }
    let mine = std::process::id() as i32;
    let number = |w: &NSDictionary<NSString, objc2::runtime::AnyObject>, key: &str| w.objectForKey(&NSString::from_str(key)).and_then(|v| v.downcast::<NSNumber>().ok()).map(|n| n.doubleValue());
    // On the screen only, desktop pictures and icons left out; front first.
    let windows = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(1 | 1 << 4, 0)) }?;
    let pid = windows.iter().find_map(|w| {
        let pid = number(&w, "kCGWindowOwnerPID")? as i32;
        (pid != mine && number(&w, "kCGWindowLayer")? == 0. && number(&w, "kCGWindowAlpha").unwrap_or(1.) > 0.).then_some(pid)
    });
    match pid {
        Some(pid) => NSRunningApplication::runningApplicationWithProcessIdentifier(pid),
        None => NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str("com.apple.finder")).firstObject(),
    }
}

/// Each time the app stops being the active one, the Dock left when
/// `in_dock(false)` asked for it. Watched from the first close on.
fn watch_resign() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSApplicationDidResignActiveNotification};
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSOperationQueue};
    if RESIGN_WATCHED.replace(true) {
        return;
    }
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        let Some(mtm) = MainThreadMarker::new() else { return };
        if LEAVE_DOCK.replace(false) {
            NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        }
    });
    let center = NSNotificationCenter::defaultCenter();
    let observer = unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSApplicationDidResignActiveNotification), None, Some(&NSOperationQueue::mainQueue()), &block) };
    // Kept for the app's life, as the key monitor is.
    std::mem::forget(observer);
}

/// Where the app stands with the microphone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mic {
    /// Never asked: the system asks the first time it is opened, or when
    /// `ask_mic` asks.
    Unasked,
    Allowed,
    /// Refused, or not the person's to give: only System Settings changes it.
    Refused,
}

pub fn mic() -> Mic {
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else { return Mic::Unasked };
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) } {
        AVAuthorizationStatus::Authorized => Mic::Allowed,
        AVAuthorizationStatus::NotDetermined => Mic::Unasked,
        _ => Mic::Refused,
    }
}

/// The system's own question for the microphone. What the person
/// answers comes down the channel once, on whatever thread the system
/// answers on. One a script drives asks nothing, and hears no answer.
pub fn ask_mic() -> futures::channel::oneshot::Receiver<bool> {
    use objc2_av_foundation::{AVCaptureDevice, AVMediaTypeAudio};
    let (tx, rx) = futures::channel::oneshot::channel();
    if apart() {
        return rx;
    }
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else { return rx };
    let tx = std::sync::Mutex::new(Some(tx));
    let block = block2::RcBlock::new(move |granted: objc2::runtime::Bool| {
        if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
            let _ = tx.send(granted.as_bool());
        }
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &block) };
    rx
}

/// System Settings, Privacy & Security, at Accessibility and at the
/// microphone: where a refusal is undone.
pub const ACCESSIBILITY_SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// Whether the system's settings call Accessibility's list Device Control
/// and Data Access, as they do from macOS 27, so the row says the name a
/// person will look for there.
pub fn device_control() -> bool {
    objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion().majorVersion >= 27
}
pub const MICROPHONE_SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";

/// Whether the system has a font family of this name, asked of it for that
/// family alone. On the main thread. Elsewhere it is not asked so, and
/// the caller lists the families.
#[cfg(target_os = "macos")]
pub fn has_font_family(name: &str) -> Option<bool> {
    let mtm = objc2::MainThreadMarker::new()?;
    let fonts = objc2_app_kit::NSFontManager::sharedFontManager(mtm);
    Some(fonts.availableMembersOfFontFamily(&objc2_foundation::NSString::from_str(name)).is_some())
}
#[cfg(not(target_os = "macos"))]
pub fn has_font_family(_name: &str) -> Option<bool> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_key_a_step_can_name_has_a_code() {
        for key in kotoba_core::control::KEYS {
            assert!(super::key_code(key).is_some(), "{key}");
        }
    }
}
