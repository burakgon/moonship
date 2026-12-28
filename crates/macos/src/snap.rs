//! A picture of the window its person has in front, whichever app it is of,
//! with what that app tells a screen reader of its words, and keys that work
//! in every app. From the SDK's headers: ScreenCaptureKit
//! (`SCShareableContent.h`, `SCStream.h`, `SCScreenshotManager.h`,
//! `SCError.h`), CoreGraphics (`CGWindow.h`), HIServices (`AXUIElement.h`,
//! `AXValue.h`, `AXAttributeConstants.h`), HIToolbox (`CarbonEvents.h`,
//! `CarbonEventsCore.h`, `TextInputSources.h`, `Events.h`) and CarbonCore
//! (`UnicodeUtilities.h`).
//!
//! Nothing here has macOS ask its person for anything: what it does not let
//! this app do is said to be so before it is tried, as the first try would
//! ask. Keys of every app's need no permission.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::path::Path;
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use crate::appkit;
use crate::block::{BlockPtr, HeapBlock};
use crate::cf::{self, Cf, alloc, init};
use crate::dl::framework;
use crate::frameworks::{CF_NUMBER_FLOAT64, CFRange, CFTypeID, CFTypeRef, CGPoint, CGRect, CGSize, loaded, os};
use crate::objc::{self, Id, Retained, methods};

#[path = "../../desktop/snap.rs"]
mod shared;
pub use shared::*;

methods! {
    fn workspace() -> Id = Class c"NSWorkspace" c"sharedWorkspace";
    fn frontmost() -> Id = Instance c"NSWorkspace" c"frontmostApplication";
    fn process() -> i32 = Instance c"NSRunningApplication" c"processIdentifier";
    fn app_name() -> Id = Instance c"NSRunningApplication" c"localizedName";
    fn array_of(objects: *mut Id, count: usize) -> Id = Class c"NSArray" c"arrayWithObjects:count:";
    fn error_code() -> isize = Instance c"NSError" c"code";
    fn content_of_screens(without_desktop: bool, on_screen_only: bool, done: BlockPtr) = Class c"SCShareableContent" c"getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:";
    fn shared_windows() -> Id = Instance c"SCShareableContent" c"windows";
    fn window_number() -> u32 = Instance c"SCWindow" c"windowID";
    fn init_with_window(window: Id) -> Id = Instance c"SCContentFilter" c"initWithDesktopIndependentWindow:";
    fn content_rect() -> CGRect = Instance c"SCContentFilter" c"contentRect";
    fn pixels_a_point() -> f32 = Instance c"SCContentFilter" c"pointPixelScale";
    fn set_width(pixels: usize) = Instance c"SCStreamConfiguration" c"setWidth:";
    fn set_height(pixels: usize) = Instance c"SCStreamConfiguration" c"setHeight:";
    fn set_shows_cursor(shows: bool) = Instance c"SCStreamConfiguration" c"setShowsCursor:";
    fn set_without_shadow(without: bool) = Instance c"SCStreamConfiguration" c"setIgnoreShadowsSingleWindow:";
    fn set_whole(whole: bool) = Instance c"SCStreamConfiguration" c"setIgnoreGlobalClipSingleWindow:";
    fn set_resolution(kind: isize) = Instance c"SCStreamConfiguration" c"setCaptureResolution:";
    fn capture(filter: Id, configuration: Id, done: BlockPtr) = Class c"SCScreenshotManager" c"captureImageWithFilter:configuration:completionHandler:";
}

framework! {
    pub struct Windows = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
    fn {
        fn CGWindowListCopyWindowInfo(option: u32, relative: u32) -> CFTypeRef;
        fn CGRectMakeWithDictionaryRepresentation(dictionary: CFTypeRef, rect: *mut CGRect) -> bool;
        fn CGPreflightScreenCaptureAccess() -> bool;
    }
    const {
        kCGWindowNumber: CFTypeRef;
        kCGWindowLayer: CFTypeRef;
        kCGWindowBounds: CFTypeRef;
        kCGWindowSharingState: CFTypeRef;
        kCGWindowAlpha: CFTypeRef;
        kCGWindowOwnerPID: CFTypeRef;
        kCGWindowOwnerName: CFTypeRef;
        kCGWindowName: CFTypeRef;
    }
}

framework! {
    pub struct Reading = c"/System/Library/Frameworks/ApplicationServices.framework/Frameworks/HIServices.framework/HIServices";
    fn {
        fn AXIsProcessTrusted() -> u8;
        fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
        fn AXUIElementCreateSystemWide() -> CFTypeRef;
        fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
        fn AXUIElementCopyAttributeValue(element: CFTypeRef, attribute: CFTypeRef, value: *mut CFTypeRef) -> i32;
        fn AXUIElementCopyMultipleAttributeValues(element: CFTypeRef, attributes: CFTypeRef, options: u32, values: *mut CFTypeRef) -> i32;
        fn AXUIElementGetTypeID() -> CFTypeID;
        fn AXValueGetTypeID() -> CFTypeID;
        fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> u8;
    }
    const {}
}

/// What macOS calls a key that works in every app: whose it is, and which of
/// theirs.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KeyId {
    whose: u32,
    number: u32,
}

/// A kind of event a handler is told of.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct EventKind {
    class: u32,
    kind: u32,
}

type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

framework! {
    pub struct Keys = c"/System/Library/Frameworks/Carbon.framework/Frameworks/HIToolbox.framework/HIToolbox";
    fn {
        fn RegisterEventHotKey(code: u32, held: u32, id: KeyId, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
        fn UnregisterEventHotKey(key: *mut c_void) -> i32;
        fn GetEventDispatcherTarget() -> *mut c_void;
        fn InstallEventHandler(target: *mut c_void, handler: Handler, count: usize, kinds: *const EventKind, data: *mut c_void, out: *mut *mut c_void) -> i32;
        fn TISCopyCurrentKeyboardLayoutInputSource() -> CFTypeRef;
        fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> CFTypeRef;
        fn TISGetInputSourceProperty(source: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn LMGetKbdType() -> u8;
    }
    const {
        kTISPropertyUnicodeKeyLayoutData: CFTypeRef;
    }
}

framework! {
    pub struct Layouts = c"/System/Library/Frameworks/CoreServices.framework/Frameworks/CarbonCore.framework/CarbonCore";
    fn {
        fn UCKeyTranslate(layout: *const u8, code: u16, action: u16, held: u32, keyboard: u32, options: u32, dead: *mut u32, most: usize, length: *mut usize, text: *mut u16) -> i32;
    }
    const {}
}

// SAFETY: the tables hold functions and constant objects that never change;
// what may be called from which thread is seen to where it is called.
unsafe impl Send for Windows {}
// SAFETY: as above.
unsafe impl Sync for Windows {}
// SAFETY: as above.
unsafe impl Send for Keys {}
// SAFETY: as above.
unsafe impl Sync for Keys {}

fn window_functions() -> Result<&'static Windows, String> {
    static TABLE: OnceLock<Result<Windows, String>> = OnceLock::new();
    TABLE.get_or_init(Windows::load).as_ref().map_err(Clone::clone)
}

fn reading() -> Result<&'static Reading, String> {
    static TABLE: OnceLock<Result<Reading, String>> = OnceLock::new();
    TABLE.get_or_init(Reading::load).as_ref().map_err(Clone::clone)
}

fn key_functions() -> Result<&'static Keys, String> {
    static TABLE: OnceLock<Result<Keys, String>> = OnceLock::new();
    TABLE.get_or_init(Keys::load).as_ref().map_err(Clone::clone)
}

fn layouts() -> Result<&'static Layouts, String> {
    static TABLE: OnceLock<Result<Layouts, String>> = OnceLock::new();
    TABLE.get_or_init(Layouts::load).as_ref().map_err(Clone::clone)
}

/// What takes the pictures, opened the first time: never by a Moonship that
/// takes none.
pub fn frameworks() -> Result<(), String> {
    static OPENED: OnceLock<Result<(), String>> = OnceLock::new();
    OPENED
        .get_or_init(|| {
            os()?;
            crate::dl::open(c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit").map(drop)
        })
        .clone()
}

/// Whether macOS lets this app have pictures of others' windows, without
/// asking its person.
pub fn pictures_allowed() -> bool {
    // SAFETY: it takes nothing and asks nothing.
    window_functions().is_ok_and(|table| unsafe { (table.CGPreflightScreenCaptureAccess)() })
}

/// Whether it lets this app read what others tell a screen reader.
pub fn words_allowed() -> bool {
    // SAFETY: as above.
    reading().is_ok_and(|table| unsafe { (table.AXIsProcessTrusted)() } != 0)
}

/// The app that has the keys: its process and what it is called. On the main
/// thread.
pub fn front() -> Option<(i32, String)> {
    os().ok()?;
    let class = objc::class(c"NSWorkspace")?;
    objc::autoreleasepool(|| {
        // SAFETY: the shared workspace, and a live app or nil, in this pool.
        unsafe {
            let app = frontmost(workspace(class));
            (!app.is_null()).then(|| (process(app), cf::text(app_name(app))))
        }
    })
}

const ON_SCREEN_ONLY: u32 = 1 << 0;
const WITHOUT_DESKTOP: u32 = 1 << 4;
/// Its app lets nobody read it.
const SHARED_WITH_NONE: f64 = 0.;

/// The windows on the screen, those in front first.
pub fn windows() -> Vec<Shown> {
    let (Ok(_), Ok(table)) = (os(), window_functions()) else { return Vec::new() };
    // SAFETY: an owned list of dictionaries, each read while it lives, by keys
    // that are constants; what they hold is asked its kind first.
    unsafe {
        let Some(all) = Cf::take((table.CGWindowListCopyWindowInfo)(ON_SCREEN_ONLY | WITHOUT_DESKTOP, 0)) else { return Vec::new() };
        list(all.as_ptr())
            .into_iter()
            .map(|one| {
                let held = |key: CFTypeRef| (loaded().cf.CFDictionaryGetValue)(one.as_ptr(), key);
                let count = |key: CFTypeRef| number(held(key));
                let mut frame = CGRect::default();
                let bounds = held(table.kCGWindowBounds);
                if !bounds.is_null() {
                    (table.CGRectMakeWithDictionaryRepresentation)(bounds, &mut frame);
                }
                Shown {
                    number: count(table.kCGWindowNumber).unwrap_or_default() as u32,
                    pid: count(table.kCGWindowOwnerPID).unwrap_or_default() as i32,
                    app: words_of(held(table.kCGWindowOwnerName)).unwrap_or_default(),
                    title: words_of(held(table.kCGWindowName)).unwrap_or_default(),
                    layer: count(table.kCGWindowLayer).unwrap_or_default() as i64,
                    alpha: count(table.kCGWindowAlpha).unwrap_or(1.),
                    frame: [frame.origin.x, frame.origin.y, frame.size.width, frame.size.height],
                    kept: count(table.kCGWindowSharingState) == Some(SHARED_WITH_NONE),
                }
            })
            .collect()
    }
}

/// The things in a list, each retained; none of what is no list.
///
/// # Safety
/// `array` must be null or a live Core Foundation object.
unsafe fn list(array: CFTypeRef) -> Vec<Cf> {
    let cf = &loaded().cf;
    // SAFETY: a live object, asked its kind before it is read as a list.
    unsafe {
        if array.is_null() || (cf.CFGetTypeID)(array) != (cf.CFArrayGetTypeID)() {
            return Vec::new();
        }
        (0..(cf.CFArrayGetCount)(array)).filter_map(|at| Cf::retain((cf.CFArrayGetValueAtIndex)(array, at))).collect()
    }
}

/// A number; none of anything else.
///
/// # Safety
/// `value` must be null or a live Core Foundation object.
unsafe fn number(value: CFTypeRef) -> Option<f64> {
    let cf = &loaded().cf;
    let mut out = 0f64;
    // SAFETY: a live object, asked its kind before it is read as a number.
    unsafe { (!value.is_null() && (cf.CFGetTypeID)(value) == (cf.CFNumberGetTypeID)() && (cf.CFNumberGetValue)(value, CF_NUMBER_FLOAT64, (&raw mut out).cast()) != 0).then_some(out) }
}

/// A text; none of anything else.
///
/// # Safety
/// `value` must be null or a live Core Foundation object.
unsafe fn words_of(value: CFTypeRef) -> Option<String> {
    let cf = &loaded().cf;
    // SAFETY: a live object, asked its kind before it is read as a text.
    unsafe { (!value.is_null() && (cf.CFGetTypeID)(value) == (cf.CFStringGetTypeID)()).then(|| cf::text(value.cast_mut().cast())) }
}

/// macOS answers within a moment; what it does not answer in this long, it
/// does not answer.
const ANSWER: Duration = Duration::from_secs(10);
/// What it says where its person, or a rule of the Mac's, forbids it
/// (`SCStreamErrorUserDeclined`).
const DECLINED: isize = -3801;
/// As many pixels as the window has (`SCCaptureResolutionBest`).
const BEST: isize = 1;

/// What a completion block was given, on its way to the thread that waits.
struct Given(Retained);

// SAFETY: both objects sent this way, a content and an image, never change
// and are read by one thread at a time.
unsafe impl Send for Given {}

/// What `ask` is answered through the block it is given: an object, or why
/// there is none.
fn answered(ask: impl FnOnce(BlockPtr)) -> Result<Retained, Refused> {
    let (tell, told) = mpsc::channel();
    let done = HeapBlock::once2(move |object: *const c_void, error: Id| {
        // SAFETY: a live object and a live error, or null of either; those a
        // block is given live until it returns.
        let answer = unsafe {
            match Retained::retain(object.cast_mut().cast()) {
                Some(object) => Ok(Given(object)),
                None if !error.is_null() && error_code(error) == DECLINED => Err(Refused::NotAllowed),
                None => Err(Refused::Failed(cf::error_text(error))),
            }
        };
        let _ = tell.send(answer);
    });
    ask(done.as_ptr());
    told.recv_timeout(ANSWER).unwrap_or_else(|_| Err(Refused::Failed("macOS did not answer".into()))).map(|given| given.0)
}

/// Writes a picture of the window with this number, as a PNG at `to`: as it
/// would look with nothing over it, without its shadow and the pointer, and
/// no edge of it longer than `longest` pixels. It waits for macOS.
pub fn picture(number: u32, to: &Path, longest: usize) -> Result<(), Refused> {
    frameworks().map_err(Refused::Failed)?;
    if !pictures_allowed() {
        return Err(Refused::NotAllowed);
    }
    let class = |name| objc::class(name).ok_or_else(|| Refused::Failed(format!("macOS has no {}", name.to_string_lossy())));
    let (content, manager) = (class(c"SCShareableContent")?, class(c"SCScreenshotManager")?);
    let (filter, configuration) = (class(c"SCContentFilter")?, class(c"SCStreamConfiguration")?);
    objc::autoreleasepool(|| {
        // SAFETY: a class with this method, and a block of its kind.
        let content = answered(|done| unsafe { content_of_screens(content, true, true, done) })?;
        // SAFETY: live objects, each made or retained here; the windows are
        // read while the content they are of lives.
        let image = unsafe {
            let shared = list(shared_windows(content.id()).cast_const().cast());
            let window = shared.iter().find(|one| window_number(one.as_id()) == number).ok_or(Refused::NoWindow(None))?;
            let filter = Retained::take(init_with_window(alloc(filter), window.as_id())).ok_or_else(|| Refused::Failed("macOS made no picture".into()))?;
            let configuration = Retained::take(init(alloc(configuration))).ok_or_else(|| Refused::Failed("macOS made no picture".into()))?;
            let (points, scale) = (content_rect(filter.id()).size, f64::from(pixels_a_point(filter.id())).max(1.));
            let (width, height) = fitting(points.width * scale, points.height * scale, longest);
            set_width(configuration.id(), width);
            set_height(configuration.id(), height);
            set_shows_cursor(configuration.id(), false);
            set_without_shadow(configuration.id(), true);
            set_whole(configuration.id(), true);
            set_resolution(configuration.id(), BEST);
            answered(|done| capture(manager, filter.id(), configuration.id(), done))?
        };
        save(image.id().cast_const().cast(), to).map_err(Refused::Failed)
    })
}

/// Writes an image as a PNG.
fn save(image: CFTypeRef, to: &Path) -> Result<(), String> {
    let os = os()?;
    let (url, kind) = (cf::url(to)?, cf::string("public.png")?);
    let failed = || format!("cannot write {}", to.display());
    // SAFETY: a live image, and an owned destination.
    unsafe {
        let destination = Cf::take((os.io.CGImageDestinationCreateWithURL)(url.as_ptr(), kind.as_ptr(), 1, std::ptr::null())).ok_or_else(failed)?;
        (os.io.CGImageDestinationAddImage)(destination.as_ptr(), image, std::ptr::null());
        if (os.io.CGImageDestinationFinalize)(destination.as_ptr()) { Ok(()) } else { Err(failed()) }
    }
}

/// A picture of the window its person has in front, `front` being the app
/// that has the keys: into the file `to`, no edge of it longer than
/// `longest` pixels, and with its words where they are wanted and its app may
/// be read. It waits for macOS and for that app: on a thread of its own.
pub fn take(front: Option<(i32, String)>, to: &Path, longest: usize, words: bool) -> Result<Taken, Refused> {
    if !pictures_allowed() {
        return Err(Refused::NotAllowed);
    }
    let front = front.as_ref().map(|(pid, name)| (*pid, name.as_str()));
    let own = std::process::id().cast_signed();
    let window = in_front(&windows(), front, own)?;
    let app = match front {
        // As macOS writes it in the menu bar, and not as its process is called.
        Some((pid, name)) if pid == window.pid && !name.is_empty() => name.to_owned(),
        _ => window.app.clone(),
    };
    picture(window.number, to, longest).map_err(|refused| match refused {
        Refused::NoWindow(_) => Refused::NoWindow(Some(app.clone())),
        other => other,
    })?;
    let words = if words { told(&window) } else { None };
    Ok(Taken { app, title: window.title, words })
}

/// What an element is asked at once: what kind it is and whether it holds a
/// secret, what it is called, what stands in it, and what is in it.
const ASKED: [&str; 8] = ["AXRole", "AXSubrole", "AXContainsProtectedContent", "AXTitle", "AXDescription", "AXValue", "AXVisibleCharacterRange", "AXChildren"];
const SECRET: &str = "AXSecureTextField";
const RANGE: u32 = 4;
const POINT: u32 = 1;
const SIZE: u32 = 2;

/// A part of another app's window, as it tells it to a screen reader. It is
/// read once, when it is asked anything.
struct Element {
    element: Cf,
    read: OnceCell<Vec<Option<Cf>>>,
}

impl Element {
    fn new(element: Cf) -> Element {
        Element { element, read: OnceCell::new() }
    }

    fn at(&self, asked: usize) -> CFTypeRef {
        self.read.get_or_init(|| self.ask().unwrap_or_default()).get(asked).and_then(Option::as_ref).map_or(std::ptr::null(), Cf::as_ptr)
    }

    fn ask(&self) -> Option<Vec<Option<Cf>>> {
        let table = reading().ok()?;
        let class = objc::class(c"NSArray")?;
        let names: Vec<Cf> = ASKED.iter().filter_map(|name| cf::string(name).ok()).collect();
        let mut ids: Vec<Id> = names.iter().map(Cf::as_id).collect();
        objc::autoreleasepool(|| {
            let mut out = std::ptr::null();
            // SAFETY: a live element and a list of texts of this pool; the list
            // it answers is owned. One it has not is an error in its place,
            // which is none of the kinds read here.
            unsafe {
                let asked = array_of(class, ids.as_mut_ptr(), ids.len());
                let refused = (table.AXUIElementCopyMultipleAttributeValues)(self.element.as_ptr(), asked.cast_const().cast(), 0, &mut out);
                let out = Cf::take(out)?;
                (refused == 0).then(|| list(out.as_ptr()).into_iter().map(Some).collect())
            }
        })
    }

    fn text(&self, asked: usize) -> Option<String> {
        // SAFETY: null, or an object this holds.
        unsafe { words_of(self.at(asked)) }
    }
}

impl Part for Element {
    fn secret(&self) -> bool {
        let protected = self.at(2);
        let cf = &loaded().cf;
        // SAFETY: null, or an object this holds, asked its kind first.
        let protected = unsafe { !protected.is_null() && (cf.CFGetTypeID)(protected) == (cf.CFBooleanGetTypeID)() && (cf.CFBooleanGetValue)(protected) != 0 };
        protected || [0, 1].into_iter().any(|asked| self.text(asked).as_deref() == Some(SECRET))
    }

    fn says(&self) -> Vec<String> {
        let mut value = self.text(5);
        let mut range = CFRange { location: 0, length: 0 };
        // SAFETY: an object this holds, asked its kind before it is read into
        // a range.
        if let Some(value) = value.as_mut()
            && unsafe { value_of(self.at(6), RANGE, (&raw mut range).cast()) }
        {
            *value = in_sight(value, range.location, range.length);
        }
        [self.text(3), self.text(4), value].into_iter().flatten().collect()
    }

    fn parts(&self) -> Vec<Element> {
        let Ok(table) = reading() else { return Vec::new() };
        // SAFETY: null, or an object this holds; of what is in it, only what
        // is an element is one.
        unsafe { list(self.at(7)).into_iter().filter(|one| (loaded().cf.CFGetTypeID)(one.as_ptr()) == (table.AXUIElementGetTypeID)()).map(Element::new).collect() }
    }
}

/// Reads a value of this kind into `out`: whether it is one.
///
/// # Safety
/// `value` must be null or a live Core Foundation object, and `out` have room
/// for a value of that kind.
unsafe fn value_of(value: CFTypeRef, kind: u32, out: *mut c_void) -> bool {
    let Ok(table) = reading() else { return false };
    // SAFETY: a live object, asked its kind first.
    unsafe { !value.is_null() && (loaded().cf.CFGetTypeID)(value) == (table.AXValueGetTypeID)() && (table.AXValueGetValue)(value, kind, out) != 0 }
}

/// One thing an element tells of itself.
fn attribute(element: &Cf, name: &str) -> Option<Cf> {
    let (table, name) = (reading().ok()?, cf::string(name).ok()?);
    let mut out = std::ptr::null();
    // SAFETY: a live element and a text; the answer is owned.
    unsafe {
        let refused = (table.AXUIElementCopyAttributeValue)(element.as_ptr(), name.as_ptr(), &mut out);
        Cf::take(out).filter(|_| refused == 0)
    }
}

/// How long an app is waited for each time it is asked.
const SAYS_NOTHING: f32 = 1.;

/// The words of this window, as its app tells them. None where it may not be
/// read, or tells of no window that lies where this one does: what another
/// window of it says is not what the picture shows.
fn told(window: &Shown) -> Option<String> {
    let table = reading().ok()?;
    if !words_allowed() {
        return None;
    }
    let until = Instant::now() + PATIENCE;
    // SAFETY: owned elements; the answers are read while they live.
    let app = unsafe {
        let everything = Cf::take((table.AXUIElementCreateSystemWide)())?;
        (table.AXUIElementSetMessagingTimeout)(everything.as_ptr(), SAYS_NOTHING);
        Cf::take((table.AXUIElementCreateApplication)(window.pid))?
    };
    let all = attribute(&app, "AXWindows")?;
    // SAFETY: a live object, or null.
    let here: Vec<Cf> = unsafe { list(all.as_ptr()) }.into_iter().filter(|one| lies(one).is_some_and(|frame| frame.iter().zip(window.frame).all(|(a, b)| (a - b).abs() <= 2.))).collect();
    let titled = here.iter().find(|one| {
        // SAFETY: a live object, or none.
        attribute(one, "AXTitle").and_then(|title| unsafe { words_of(title.as_ptr()) }).is_some_and(|title| title == window.title)
    });
    words(Element::new(titled.or(here.first())?.clone()), until)
}

/// Where a window lies, as its app tells it.
fn lies(window: &Cf) -> Option<[f64; 4]> {
    let (mut at, mut size) = (CGPoint::default(), CGSize::default());
    let (place, extent) = (attribute(window, "AXPosition")?, attribute(window, "AXSize")?);
    // SAFETY: live objects, asked their kind before they are read into room of
    // that kind.
    let read = unsafe { value_of(place.as_ptr(), POINT, (&raw mut at).cast()) && value_of(extent.as_ptr(), SIZE, (&raw mut size).cast()) };
    read.then_some([at.x, at.y, size.width, size.height])
}

/// `keyb`, the kind of event of a keyboard, and that a key of every app's was
/// pressed.
const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const PRESSED: u32 = 5;
const OURS: KeyId = KeyId { whose: u32::from_be_bytes(*b"Moon"), number: 1 };
const LAYOUTS_DEAD_KEYS_ALONE: u32 = 1;
const AS_SHOWN: u16 = 3;
/// The Command key as a layout counts what is held, whose characters some
/// layouts change: Command+Q lies where it is written then.
const COMMAND_HELD: u32 = 1;

/// The keys of every app's that are held for this one, and what they do.
struct Held {
    keys: (u32, u32),
    key: *mut c_void,
}

thread_local! {
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    static TOLD: Cell<Option<isize>> = const { Cell::new(None) };
}

/// Has these keys do `command` in the window of this app in front, whichever
/// app has the keys: the character as a menu names it, with the code of a key
/// that types none, and what is held with it. None lets go of those before.
/// On the main thread. They are looked up in the layout of the keyboard as it
/// is now: whoever changes it calls this again, which costs nothing where
/// nothing changed.
pub fn everywhere(keys: Option<(&str, Option<u16>, usize)>, command: isize) -> Result<(), String> {
    let wanted = keys.map(|(key, code, held)| Ok::<_, String>((code.map(u32::from).or_else(|| code_of(key, held & appkit::modifiers::COMMAND != 0)).ok_or("the keyboard has no such key")?, carbon(held)))).transpose();
    let before = HELD.with_borrow(|held| held.as_ref().map(|held| held.keys));
    if wanted.as_ref().is_ok_and(|wanted| *wanted == before) {
        TOLD.set(before.map(|_| command));
        return Ok(());
    }
    let table = key_functions()?;
    if let Some(held) = HELD.take() {
        // SAFETY: a key registered here and let go of once.
        unsafe { (table.UnregisterEventHotKey)(held.key) };
    }
    TOLD.set(None);
    let Some((code, held)) = wanted? else { return Ok(()) };
    listen(table)?;
    let mut key = std::ptr::null_mut();
    // SAFETY: the target of this app's events, which lives as long as it.
    let refused = unsafe { (table.RegisterEventHotKey)(code, held, OURS, (table.GetEventDispatcherTarget)(), 0, &mut key) };
    if refused != 0 || key.is_null() {
        return Err(format!("macOS did not take the keys ({refused})"));
    }
    HELD.set(Some(Held { keys: (code, held), key }));
    TOLD.set(Some(command));
    Ok(())
}

/// Has this app told of its keys, once.
fn listen(table: &Keys) -> Result<(), String> {
    thread_local!(static LISTENS: Cell<bool> = const { Cell::new(false) });
    if LISTENS.get() {
        return Ok(());
    }
    let kinds = [EventKind { class: KEYBOARD, kind: PRESSED }];
    // SAFETY: a function that lives as long as the process, and a kind that is
    // copied.
    let refused = unsafe { (table.InstallEventHandler)((table.GetEventDispatcherTarget)(), pressed, kinds.len(), kinds.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut()) };
    LISTENS.set(refused == 0);
    if refused == 0 { Ok(()) } else { Err(format!("macOS tells of no keys ({refused})")) }
}

extern "C" fn pressed(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
    if let Some(command) = TOLD.get() {
        appkit::command_in_front(command);
    }
    0
}

/// What is held, as Carbon counts it.
fn carbon(held: usize) -> u32 {
    use appkit::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
    [(COMMAND, 1 << 8), (SHIFT, 1 << 9), (OPTION, 1 << 11), (CONTROL, 1 << 12)].into_iter().filter(|(flag, _)| held & flag != 0).fold(0, |all, (_, bit)| all | bit)
}

/// Where the key that types this character lies on the keyboard as it is laid
/// out now, else on the one Latin letters are typed with.
fn code_of(key: &str, command: bool) -> Option<u32> {
    let (table, translate) = (key_functions().ok()?, layouts().ok()?);
    os().ok()?;
    let wanted: Vec<u16> = key.encode_utf16().collect();
    // SAFETY: owned sources or null; the layout is data of the source's, read
    // while that lives, and what it types is written within the room given.
    unsafe {
        let keyboard = u32::from((table.LMGetKbdType)());
        [(table.TISCopyCurrentKeyboardLayoutInputSource)(), (table.TISCopyCurrentASCIICapableKeyboardLayoutInputSource)()].map(|source| Cf::take(source)).into_iter().flatten().find_map(|source| {
            let layout = (table.TISGetInputSourceProperty)(source.as_ptr(), table.kTISPropertyUnicodeKeyLayoutData);
            if layout.is_null() {
                return None;
            }
            let layout = (loaded().cf.CFDataGetBytePtr)(layout);
            let types = |code: u16, held: u32| {
                let (mut dead, mut length, mut text) = (0, 0, [0u16; 8]);
                let failed = (translate.UCKeyTranslate)(layout, code, AS_SHOWN, held, keyboard, LAYOUTS_DEAD_KEYS_ALONE, &mut dead, text.len(), &mut length, text.as_mut_ptr());
                failed == 0 && text.get(..length).is_some_and(|text| text == wanted.as_slice())
            };
            let held = if command { COMMAND_HELD } else { 0 };
            (0..128u16).find(|code| types(*code, held)).map(u32::from)
        })
    }
}
