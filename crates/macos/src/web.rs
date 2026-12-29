//! A page drawn in a place of a window's view by the system's own web view.
//! WebKit is opened with the first of them.
//!
//! Nobody vouches for what is in such a page. It stands in a frame of a small
//! document of the program's own ([`Made::html`]). It has no file and no store
//! that lasts, and it goes nowhere: what it was opened with is all that is
//! ever loaded in it. Whatever it asks the web for goes out by one port of
//! this computer, where somebody else decides ([`Made::door`]). It tells the
//! program nothing itself: a script of the program's own does, beside it in
//! a world of its own, which nothing of the page reaches.
//!
//! The view is there all the time a page is open, and seen only where it is
//! told to stand over the picture the window has of it ([`Page::stand`]).
//! What the pointer does there is its own, but for a press of the left
//! button: the window hears that first, as a press anywhere puts away what is
//! open in it, and hands it on ([`Page::takes_press`]).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::appkit::{Event, MouseKind, View, Web, WebPicture, deliver, modifiers};
use crate::block::{BlockPtr, HeapBlock};
use crate::cf::{self, Cf};
use crate::dl::framework;
use crate::frameworks::{ALPHA_PREMULTIPLIED_LAST, CGPoint, CGRect, CGSize, os};
use crate::objc::{self, ClassDecl, Id, Owner, Retained, Sel, Signature, methods};

framework! {
    /// How a view is told by which way it reaches the web.
    pub struct Network = c"/System/Library/Frameworks/Network.framework/Network";
    fn {
        fn nw_endpoint_create_host(host: *const c_char, port: *const c_char) -> Id;
        fn nw_proxy_config_create_socksv5(at: Id) -> Id;
        fn nw_proxy_config_set_failover_allowed(way: Id, allowed: bool);
    }
    const {}
}

const WEBKIT: &CStr = c"/System/Library/Frameworks/WebKit.framework/WebKit";

/// WebKit, opened once: for a page, or before the first of them.
pub(crate) fn opened() -> Result<&'static Network, String> {
    static NETWORK: OnceLock<Result<Network, String>> = OnceLock::new();
    let opened = NETWORK.get_or_init(|| {
        os()?;
        crate::dl::open(WEBKIT)?;
        Network::load()
    });
    opened.as_ref().map_err(Clone::clone)
}

/// Whether a page can be drawn in a window here.
pub fn ready() -> bool {
    true
}

/// Opens WebKit on a thread of its own: some fifty milliseconds that the
/// first page would take of the window.
pub fn prepare() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new().name("webkit".into()).spawn(|| drop(opened()));
    });
}

methods! {
    fn new_object() -> Id = Class c"NSObject" c"new";
    fn non_persistent_store() -> Id = Class c"WKWebsiteDataStore" c"nonPersistentDataStore";
    fn set_ways_out(ways: Id) = Instance c"WKWebsiteDataStore" c"setProxyConfigurations:";
    fn array_with_object(object: Id) -> Id = Class c"NSArray" c"arrayWithObject:";
    fn array_count() -> usize = Instance c"NSArray" c"count";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";
    fn set_store(store: Id) = Instance c"WKWebViewConfiguration" c"setWebsiteDataStore:";
    fn scripts_of() -> Id = Instance c"WKWebViewConfiguration" c"userContentController";
    fn preferences_of() -> Id = Instance c"WKWebViewConfiguration" c"preferences";
    fn page_preferences_of() -> Id = Instance c"WKWebViewConfiguration" c"defaultWebpagePreferences";
    fn set_sound_needs_a_press(kinds: usize) = Instance c"WKWebViewConfiguration" c"setMediaTypesRequiringUserActionForPlayback:";
    fn set_allows_airplay(allows: bool) = Instance c"WKWebViewConfiguration" c"setAllowsAirPlayForMediaPlayback:";
    fn set_opens_windows(may: bool) = Instance c"WKPreferences" c"setJavaScriptCanOpenWindowsAutomatically:";
    fn set_tab_reaches_links(does: bool) = Instance c"WKPreferences" c"setTabFocusesLinks:";
    fn set_runs_scripts(does: bool) = Instance c"WKWebpagePreferences" c"setAllowsContentJavaScript:";
    fn world_named(name: Id) -> Id = Class c"WKContentWorld" c"worldWithName:";
    fn world_of_the_page() -> Id = Class c"WKContentWorld" c"pageWorld";
    fn init_script(source: Id, when: isize, main_frame_only: bool, world: Id) -> Id = Instance c"WKUserScript" c"initWithSource:injectionTime:forMainFrameOnly:inContentWorld:";
    fn add_script(script: Id) = Instance c"WKUserContentController" c"addUserScript:";
    fn add_ear(ear: Id, world: Id, name: Id) = Instance c"WKUserContentController" c"addScriptMessageHandler:contentWorld:name:";
    fn remove_ears() = Instance c"WKUserContentController" c"removeAllScriptMessageHandlers";
    fn init_web(frame: CGRect, configuration: Id) -> Id = Instance c"WKWebView" c"initWithFrame:configuration:";
    fn set_navigation_delegate(ear: Id) = Instance c"WKWebView" c"setNavigationDelegate:";
    fn set_page_zoom(zoom: f64) = Instance c"WKWebView" c"setPageZoom:";
    fn set_previews_links(does: bool) = Instance c"WKWebView" c"setAllowsLinkPreview:";
    fn load_html(html: Id, base: Id) -> Id = Instance c"WKWebView" c"loadHTMLString:baseURL:";
    fn stop_loading() = Instance c"WKWebView" c"stopLoading";
    fn evaluate(script: Id, frame: Id, world: Id, done: BlockPtr) = Instance c"WKWebView" c"evaluateJavaScript:inFrame:inContentWorld:completionHandler:";
    fn take_snapshot(how: Id, done: BlockPtr) = Instance c"WKWebView" c"takeSnapshotWithConfiguration:completionHandler:";
    fn set_snapshot_width(width: Id) = Instance c"WKSnapshotConfiguration" c"setSnapshotWidth:";
    fn image_for(rect: *const c_void, context: Id, hints: Id) -> *const c_void = Instance c"NSImage" c"CGImageForProposedRect:context:hints:";
    fn target_frame() -> Id = Instance c"WKNavigationAction" c"targetFrame";
    fn request_of() -> Id = Instance c"WKNavigationAction" c"request";
    fn is_main_frame() -> bool = Instance c"WKFrameInfo" c"isMainFrame";
    fn url_of() -> Id = Instance c"NSURLRequest" c"URL";
    fn absolute_string() -> Id = Instance c"NSURL" c"absoluteString";
    fn body_of() -> Id = Instance c"WKScriptMessage" c"body";
    fn frame_of() -> Id = Instance c"WKScriptMessage" c"frameInfo";
    fn is_kind_of_class(class: Id) -> bool = Instance c"NSObject" c"isKindOfClass:";
    fn init_view(frame: CGRect) -> Id = Instance c"NSView" c"initWithFrame:";
    fn view_frame() -> CGRect = Instance c"NSView" c"frame";
    fn set_view_frame(frame: CGRect) = Instance c"NSView" c"setFrame:";
    fn set_alpha(alpha: f64) = Instance c"NSView" c"setAlphaValue:";
    fn alpha_of() -> f64 = Instance c"NSView" c"alphaValue";
    fn set_clips(does: bool) = Instance c"NSView" c"setClipsToBounds:";
    fn add_subview(view: Id) = Instance c"NSView" c"addSubview:";
    fn remove_from_superview() = Instance c"NSView" c"removeFromSuperview";
    fn view_window() -> Id = Instance c"NSView" c"window";
    fn convert_point_from_view(point: CGPoint, view: Id) -> CGPoint = Instance c"NSView" c"convertPoint:fromView:";
    fn first_responder() -> Id = Instance c"NSWindow" c"firstResponder";
    fn make_first_responder(responder: Id) -> bool = Instance c"NSWindow" c"makeFirstResponder:";
    fn location_in_window() -> CGPoint = Instance c"NSEvent" c"locationInWindow";
    fn button_number() -> isize = Instance c"NSEvent" c"buttonNumber";
    fn scrolling_delta_x() -> f64 = Instance c"NSEvent" c"scrollingDeltaX";
    fn scrolling_delta_y() -> f64 = Instance c"NSEvent" c"scrollingDeltaY";
    fn event_timestamp() -> f64 = Instance c"NSEvent" c"timestamp";
    fn event_phase() -> usize = Instance c"NSEvent" c"phase";
    fn momentum_phase() -> usize = Instance c"NSEvent" c"momentumPhase";
    fn key_code() -> u16 = Instance c"NSEvent" c"keyCode";
    fn modifier_flags() -> usize = Instance c"NSEvent" c"modifierFlags";
    fn characters() -> Id = Instance c"NSEvent" c"characters";
    fn shared_application() -> Id = Class c"NSApplication" c"sharedApplication";
    fn current_event() -> Id = Instance c"NSApplication" c"currentEvent";
    fn event_type() -> usize = Instance c"NSEvent" c"type";
    fn window_number() -> isize = Instance c"NSWindow" c"windowNumber";
    fn event_of_the_pointer(kind: usize, at: CGPoint, held: usize, when: f64, window: isize, context: Id, number: isize, clicks: isize, pressure: f32) -> Id = Class c"NSEvent" c"mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:";
    fn mouse_down_message(event: Id) = Instance c"NSResponder" c"mouseDown:";
    fn mouse_up_message(event: Id) = Instance c"NSResponder" c"mouseUp:";
    fn mouse_dragged_message(event: Id) = Instance c"NSResponder" c"mouseDragged:";
    fn scroll_wheel_message(event: Id) = Instance c"NSResponder" c"scrollWheel:";
    fn key_down_message(event: Id) = Instance c"NSResponder" c"keyDown:";
    fn flags_changed_message(event: Id) = Instance c"NSResponder" c"flagsChanged:";
    fn menu_items() -> Id = Instance c"NSMenu" c"itemArray";
    fn remove_item(item: Id) = Instance c"NSMenu" c"removeItem:";
    fn item_identifier() -> Id = Instance c"NSMenuItem" c"identifier";
    fn is_separator_item() -> bool = Instance c"NSMenuItem" c"isSeparatorItem";
}

/// What a page is made of, and with.
#[derive(Clone, Copy, Debug)]
pub struct Made<'a> {
    /// The whole document, with the page in the one frame it has.
    pub html: &'a str,
    /// Whether the page's own scripts run.
    pub runs: bool,
    /// What is said in the document's own window, and in that of every frame
    /// in it, before anything else is there.
    pub first: &'a str,
    /// The program's own script, in a world of its own beside what is there,
    /// in every frame: which of them holds the page it finds out itself. From
    /// that one it speaks by `webkit.messageHandlers.moonship`, which nothing
    /// else has, in strings.
    pub beside: &'a str,
    /// The port of this computer that everything the page asks the web for
    /// goes to, as to a SOCKS 5 proxy. Where nobody answers there, nothing
    /// is asked of anybody.
    pub door: u16,
}

/// A place in the view, in pixels from its top left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Which way what is under the pointer can still be scrolled: bits of what
/// [`Page::scrolls`] is told.
pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
pub const LEFT: u8 = 4;
pub const RIGHT: u8 = 8;

/// A page drawn in a window's view, until this is dropped.
#[derive(Debug)]
pub struct Page {
    id: u32,
}

/// What is kept of an open page, by its number: the objects of the classes
/// below know theirs by it, and one that is gone by none.
struct One {
    id: u32,
    /// The window's view, which its events go to.
    view: Id,
    /// What cuts the web view to the place it is seen in.
    place: Retained,
    web: Retained,
    scripts: Retained,
    world: Retained,
    _ear: Retained,
    /// It has not begun to load what it is made of, nor its frame the page.
    loads: Cell<bool>,
    frames: Cell<bool>,
    /// The frame the program's script spoke from, and what it is to do there
    /// once it did.
    frame: RefCell<Option<Retained>>,
    waits: RefCell<Vec<String>>,
    /// It stands over its picture: it is seen, and what the pointer does
    /// there is its own.
    seen: Cell<bool>,
    stands: Cell<(Place, Option<Place>)>,
    scrolls: Cell<u8>,
    /// Something in it takes what is typed.
    types: Cell<bool>,
    wheel: Wheel,
    /// The keys it was given last: WebKit has the application send one again
    /// that the page had no use for.
    given: RefCell<VecDeque<Retained>>,
}

/// Who has the scroll that goes on: the page, or the view around it.
#[derive(Default)]
struct Wheel {
    /// None until it moves.
    inside: Cell<Option<bool>>,
    /// How it began, for the page if it is its own.
    began: RefCell<Option<Retained>>,
    /// When a wheel turned last that says nothing of where it begins.
    turned: Cell<f64>,
}

/// How long after another a turn of a wheel goes where that one went.
const TURNS: f64 = 0.25;

thread_local! {
    /// Never dropped, as the windows are not: AppKit may ask while the
    /// process ends.
    static OPEN: RefCell<ManuallyDrop<HashMap<u32, Rc<One>>>> = RefCell::new(ManuallyDrop::new(HashMap::new()));
    /// What the open pages keep, and the port they have in common: it goes
    /// with the last of them, and WebKit's process for the web with it.
    static STORE: RefCell<ManuallyDrop<Option<(u16, Retained)>>> = const { RefCell::new(ManuallyDrop::new(None)) };
    /// The event of the pointer the view is at.
    static HANDLED: Cell<Id> = const { Cell::new(std::ptr::null_mut()) };
    /// The page a press went to that the view had got: what comes of it
    /// until the button is up is the page's too.
    static LED: Cell<u32> = const { Cell::new(0) };
}

impl One {
    /// Has the program's script do `script` in the page's frame, once that
    /// is known.
    fn run(&self, script: &str) {
        let Some(frame) = self.frame.borrow().clone() else { return self.waits.borrow_mut().push(script.to_owned()) };
        let Ok(script) = cf::string(script) else { return };
        // SAFETY: a live web view, which copies the script, and a frame it
        // told of; nobody waits for an answer.
        objc::autoreleasepool(|| unsafe { evaluate(self.web.id(), script.as_id(), frame.id(), self.world.id(), BlockPtr::NULL) });
    }
}

fn one(id: u32) -> Option<Rc<One>> {
    OPEN.with_borrow(|open| open.get(&id).cloned())
}

fn tell(id: u32, tells: Web) {
    if let Some(one) = one(id) {
        deliver(one.view, Event::Web { page: id, tells });
    }
}

/// The store of the open pages, whose every way out is the port `door`.
fn store(network: &Network, door: u16) -> Result<Retained, String> {
    STORE.with_borrow_mut(|kept| {
        if let Some((at, store)) = kept.as_ref()
            && *at == door
        {
            return Ok(store.clone());
        }
        let class = objc::class(c"WKWebsiteDataStore").ok_or("no WKWebsiteDataStore")?;
        let array = objc::class(c"NSArray").ok_or("no NSArray")?;
        let port = CString::new(door.to_string()).map_err(|error| error.to_string())?;
        // SAFETY: strings that end with a zero, read within the call; both
        // objects are given to the caller, who gives them up; the store is
        // retained within the caller's pool and copies the array.
        let store = unsafe {
            let store = Retained::retain(non_persistent_store(class)).ok_or("no store")?;
            let end = Retained::take((network.nw_endpoint_create_host)(c"127.0.0.1".as_ptr(), port.as_ptr())).ok_or("no way out")?;
            let way = Retained::take((network.nw_proxy_config_create_socksv5)(end.id())).ok_or("no way out")?;
            (network.nw_proxy_config_set_failover_allowed)(way.id(), false);
            set_ways_out(store.id(), array_with_object(array, way.id()));
            store
        };
        **kept = Some((door, store.clone()));
        Ok(store)
    })
}

impl Page {
    /// Opens a page numbered `id` in `view`, `size` pixels large and a unit of
    /// its own `zoom` points: nothing of it is seen until it is told where.
    pub fn open(view: View, id: u32, made: &Made, size: (f64, f64), zoom: f64) -> Result<Page, String> {
        let network = opened()?;
        let classes = classes()?;
        let class = |name: &'static CStr| objc::class(name).ok_or_else(|| format!("no {}", name.to_string_lossy()));
        let (html, name) = (cf::string(made.html)?, cf::string("moonship")?);
        let (first, beside) = (cf::string(made.first)?, cf::string(made.beside)?);
        let scale = view.size().2;
        let frame = CGRect { origin: CGPoint::default(), size: CGSize { width: size.0 / scale, height: size.1 / scale } };
        objc::autoreleasepool(|| {
            // SAFETY: alloc and init make objects this side owns; what the
            // others answer is retained within the pool where it is kept. The
            // web view copies what it is configured with; the view it is put
            // into lives as long as the process.
            unsafe {
                let configuration = Retained::take(new_object(class(c"WKWebViewConfiguration")?)).ok_or("no configuration")?;
                set_store(configuration.id(), store(network, made.door)?.id());
                // Nothing makes a sound, opens a window or plays elsewhere by
                // itself: WKAudiovisualMediaTypeAll.
                set_sound_needs_a_press(configuration.id(), usize::MAX);
                set_allows_airplay(configuration.id(), false);
                set_opens_windows(preferences_of(configuration.id()), false);
                set_tab_reaches_links(preferences_of(configuration.id()), true);
                set_runs_scripts(page_preferences_of(configuration.id()), made.runs);
                let scripts = Retained::retain(scripts_of(configuration.id())).ok_or("no scripts")?;
                let world = Retained::retain(world_named(class(c"WKContentWorld")?, name.as_id())).ok_or("no world")?;
                let script = |source: &Cf, world: Id| {
                    // WKUserScriptInjectionTimeAtDocumentStart, in every frame.
                    let script = Retained::take(init_script(cf::alloc(class(c"WKUserScript")?), source.as_id(), 0, false, world)).ok_or("no script")?;
                    add_script(scripts.id(), script.id());
                    Ok::<_, String>(())
                };
                if made.runs {
                    script(&first, world_of_the_page(class(c"WKContentWorld")?))?;
                }
                script(&beside, world.id())?;
                let ear = Retained::take(new_object(classes.ear as Id)).ok_or("no ear")?;
                number(ear.id(), classes.ear as Id, id);
                add_ear(scripts.id(), ear.id(), world.id(), name.as_id());
                let place = Retained::take(init_view(cf::alloc(classes.place as Id), frame)).ok_or("no view")?;
                number(place.id(), classes.place as Id, id);
                set_clips(place.id(), true);
                set_alpha(place.id(), 0.);
                let web = Retained::take(init_web(cf::alloc(classes.web as Id), frame, configuration.id())).ok_or("no web view")?;
                number(web.id(), classes.web as Id, id);
                set_navigation_delegate(web.id(), ear.id());
                set_previews_links(web.id(), false);
                set_page_zoom(web.id(), zoom);
                add_subview(place.id(), web.id());
                add_subview(view.id(), place.id());
                let whole = Place { x: 0., y: 0., width: size.0, height: size.1 };
                let one = One {
                    id,
                    view: view.id(),
                    place,
                    web,
                    scripts,
                    world,
                    _ear: ear,
                    loads: Cell::new(true),
                    frames: Cell::new(true),
                    frame: RefCell::default(),
                    waits: RefCell::default(),
                    seen: Cell::new(false),
                    stands: Cell::new((whole, None)),
                    scrolls: Cell::new(0),
                    types: Cell::new(false),
                    wheel: Wheel::default(),
                    given: RefCell::default(),
                };
                let web = one.web.clone();
                OPEN.with_borrow_mut(|open| open.insert(id, Rc::new(one)));
                let page = Page { id };
                load_html(web.id(), html.as_id(), std::ptr::null_mut());
                Ok(page)
            }
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    /// Has the page as large as `whole` and there; seen where that is in
    /// `sight`, or not at all.
    pub fn stand(&self, whole: Place, sight: Option<Place>) {
        let Some(one) = one(self.id) else { return };
        if one.stands.replace((whole, sight)) == (whole, sight) {
            return;
        }
        let scale = View::of(one.view).size().2;
        let points = |place: Place| CGRect { origin: CGPoint { x: place.x / scale, y: place.y / scale }, size: CGSize { width: place.width / scale, height: place.height / scale } };
        let cut = sight.map_or(whole, |sight| meet(whole, sight));
        let inner = Place { x: whole.x - cut.x, y: whole.y - cut.y, ..whole };
        let seen = sight.is_some() && cut.width > 0. && cut.height > 0.;
        one.seen.set(seen);
        // SAFETY: live views, on the main thread.
        unsafe {
            // It goes before anything moves, and comes once all has.
            if !seen {
                set_alpha(one.place.id(), 0.);
            }
            set_view_frame(one.place.id(), points(cut));
            set_view_frame(one.web.id(), points(inner));
            if seen {
                set_alpha(one.place.id(), 1.);
            }
        }
    }

    /// How many points a unit of the page's own is.
    pub fn zoom(&self, zoom: f64) {
        if let Some(one) = one(self.id) {
            // SAFETY: a live web view.
            unsafe { set_page_zoom(one.web.id(), zoom) }
        }
    }

    /// Has the program's own script beside the page do `script`: at once, or
    /// as soon as it speaks from there.
    pub fn run(&self, script: &str) {
        if let Some(one) = one(self.id) {
            one.run(script);
        }
    }

    /// Asks how the page looks, all of it, of at most `most` pixels: told as
    /// [`Web::Picture`].
    pub fn picture(&self, most: usize) {
        let Some(one) = one(self.id) else { return };
        let id = self.id;
        let asked = objc::autoreleasepool(|| {
            let how = objc::class(c"WKSnapshotConfiguration")?;
            let number = objc::class(c"NSNumber")?;
            let scale = View::of(one.view).size().2;
            // SAFETY: a live web view; a configuration this side owns, which
            // is copied; the block is called once, with an image or none,
            // which it reads while it is called.
            unsafe {
                let CGSize { width, height } = view_frame(one.web.id()).size;
                if width < 1. || height < 1. {
                    return None;
                }
                let less = (most as f64 / (width * height * scale * scale)).sqrt().min(1.);
                let how = Retained::take(new_object(how))?;
                set_snapshot_width(how.id(), cf::number(number, (width * less).max(1.)));
                let done = HeapBlock::once2(move |image: Id, _: Id| tell(id, Web::Picture(pixels_of(image))));
                take_snapshot(one.web.id(), how.id(), done.as_ptr());
            }
            Some(())
        });
        if asked.is_none() {
            tell(id, Web::Picture(None));
        }
    }

    /// Which way what is under the pointer in it can be scrolled further.
    pub fn scrolls(&self, ways: u8) {
        if let Some(one) = one(self.id) {
            one.scrolls.set(ways);
        }
    }

    /// Whether something in it takes what is typed.
    pub fn types(&self, does: bool) {
        if let Some(one) = one(self.id) {
            one.types.set(does);
        }
    }

    /// Hands the page the press of the left button that its view is at, and
    /// what comes of it until the button is up; whether there is one.
    pub fn takes_press(&self) -> bool {
        let (Some(one), event) = (one(self.id), HANDLED.get()) else { return false };
        if event.is_null() || !one.seen.get() {
            return false;
        }
        LED.set(self.id);
        // SAFETY: live views in a live window, and the event AppKit gave the
        // view, which is at it.
        unsafe {
            make_first_responder(view_window(one.view), one.web.id());
            mouse_down_message(one.web.id(), event);
        }
        true
    }

    /// Gives the page a press that was kept, at the place where it was, and
    /// the button that comes up after it.
    pub fn takes_kept(&self, Press(event): &Press) {
        let Some(one) = one(self.id).filter(|one| one.seen.get()) else { return };
        let Some(class) = objc::class(c"NSEvent") else { return };
        // SAFETY: live views in a live window, a live event of the pointer,
        // and events made here that are read while they are given.
        objc::autoreleasepool(|| unsafe {
            let window = view_window(one.view);
            let (at, held, when) = (location_in_window(event.id()), modifier_flags(event.id()), event_timestamp(event.id()));
            make_first_responder(window, one.web.id());
            for (kind, gives) in [(LEFT_BUTTON[0], mouse_down_message as unsafe fn(Id, Id)), (LEFT_BUTTON[1], mouse_up_message)] {
                let event = event_of_the_pointer(class, kind, at, held, when, window_number(window), std::ptr::null_mut(), 0, 1, 1.);
                if !event.is_null() {
                    gives(one.web.id(), event);
                }
            }
        });
    }
}

/// A press of the left button, kept for a page that is not there yet.
#[derive(Debug)]
pub struct Press(Retained);

/// The press a view is at, if it is at one.
pub fn press_kept() -> Option<Press> {
    let event = HANDLED.get();
    // SAFETY: none, or the event AppKit gave the view, which is at it.
    (!event.is_null()).then(|| unsafe { Retained::retain(event) }).flatten().map(Press)
}

impl Drop for Page {
    /// Takes the page off its window. Its keys go back to the view.
    fn drop(&mut self) {
        let Some(one) = OPEN.with_borrow_mut(|open| open.remove(&self.id)) else { return };
        // SAFETY: live views, on the main thread; the function takes back
        // what it is given.
        unsafe {
            let window = view_window(one.view);
            if first_responder(window) == one.web.id() {
                make_first_responder(window, one.view);
            }
            set_navigation_delegate(one.web.id(), std::ptr::null_mut());
            remove_ears(one.scripts.id());
            stop_loading(one.web.id());
            remove_from_superview(one.place.id());
            // WebKit may be at telling of it, or AppKit at giving it an
            // event: its objects go once both are done.
            crate::dispatch::main_async(Rc::into_raw(one).cast_mut().cast(), gone);
        }
        if OPEN.with_borrow(|open| open.is_empty()) {
            STORE.with_borrow_mut(|kept| kept.take());
        }
    }
}

extern "C" fn gone(one: *mut c_void) {
    // SAFETY: what `drop` gave, which comes back once.
    objc::autoreleasepool(|| drop(unsafe { Rc::from_raw(one.cast_const().cast::<One>()) }));
}

/// What two places have in common: nothing of them is an empty one.
fn meet(a: Place, b: Place) -> Place {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Place { x, y, width: ((a.x + a.width).min(b.x + b.width) - x).max(0.), height: ((a.y + a.height).min(b.y + b.height) - y).max(0.) }
}

/// The pixels of an `NSImage`, upright.
///
/// `image` is nil or a live one.
fn pixels_of(image: Id) -> Option<WebPicture> {
    if image.is_null() {
        return None;
    }
    let os = os().ok()?;
    objc::autoreleasepool(|| {
        // SAFETY: a live image, drawn into pixels of this side's that hold
        // it whole, by a context that is gone before they are read.
        unsafe {
            let drawn = image_for(image, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut());
            if drawn.is_null() {
                return None;
            }
            let (width, height) = ((os.cg.CGImageGetWidth)(drawn), (os.cg.CGImageGetHeight)(drawn));
            let length = width.checked_mul(height)?.checked_mul(4).filter(|length| *length > 0)?;
            let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB))?;
            let mut pixels = vec![0u8; length];
            let context = Cf::take((os.cg.CGBitmapContextCreate)(pixels.as_mut_ptr().cast(), width, height, 8, width * 4, space.as_ptr(), ALPHA_PREMULTIPLIED_LAST))?;
            let rect = CGRect { origin: CGPoint::default(), size: CGSize { width: width as f64, height: height as f64 } };
            (os.cg.CGContextDrawImage)(context.as_ptr(), rect, drawn);
            drop(context);
            Some(WebPicture { width, height, pixels })
        }
    })
}

/// The page in `view` that has the keys, and its web view.
fn keyed(view: View) -> Option<(u32, Id)> {
    OPEN.with_borrow(|open| {
        if open.is_empty() {
            return None;
        }
        // SAFETY: a live view in a live window.
        let responder = unsafe { first_responder(view_window(view.id())) };
        open.values().find(|one| one.view == view.id() && one.web.id() == responder).map(|one| (one.id, responder))
    })
}

/// The page in `view` that has the keys.
pub fn with_keys(view: View) -> Option<u32> {
    keyed(view).map(|(page, _)| page)
}

/// The web view AppKit would give a key, in place of `view`: for tests,
/// which hand it to the view.
pub(crate) fn first(view: View) -> Option<Id> {
    keyed(view).map(|(_, web)| web)
}

/// Gives the keys back to `view` where a page in it has them, and says
/// whether one had.
pub fn take_keys_back(view: View) -> bool {
    let had = with_keys(view).is_some();
    if had {
        // SAFETY: a live view in a live window.
        unsafe { make_first_responder(view_window(view.id()), view.id()) };
    }
    had
}

/// Runs what the view does for `event`, one of the pointer: a press may go to
/// a page by [`Page::takes_press`].
pub(crate) fn handling(event: Id, run: impl FnOnce()) {
    let before = HANDLED.replace(event);
    run();
    HANDLED.set(before);
}

/// Whether an event of the pointer that the view got belongs to a press that
/// went to a page: that has it then.
pub(crate) fn led(event: Id, kind: MouseKind) -> bool {
    let Some(one) = one(LED.get()) else { return false };
    // SAFETY: a live event of the pointer, and a live web view.
    unsafe {
        match kind {
            MouseKind::Dragged if button_number(event) == 0 => mouse_dragged_message(one.web.id(), event),
            MouseKind::Up if button_number(event) == 0 => {
                LED.set(0);
                mouse_up_message(one.web.id(), event);
            }
            // The button came up where nobody heard it.
            MouseKind::Down | MouseKind::Moved => {
                LED.set(0);
                return false;
            }
            _ => return false,
        }
    }
    true
}

/// The view of a page that AppKit would give an event of the pointer, in place
/// of `view`: for tests, which hand it to the view.
pub(crate) fn under(view: Id, event: Id) -> Option<Id> {
    // SAFETY: a live event of the pointer and a live view.
    let (CGPoint { x, y }, left) = unsafe { (convert_point_from_view(view, location_in_window(event), std::ptr::null_mut()), LEFT_BUTTON.contains(&event_type(event))) };
    let on = |one: &&Rc<One>| {
        // SAFETY: a live view.
        let CGRect { origin, size } = unsafe { view_frame(one.place.id()) };
        one.view == view && one.seen.get() && (origin.x..origin.x + size.width).contains(&x) && (origin.y..origin.y + size.height).contains(&y)
    };
    OPEN.with_borrow(|open| open.values().find(on).map(|one| if left { one.place.id() } else { one.web.id() }))
}

/// NSEventTypeLeftMouseDown, LeftMouseUp and LeftMouseDragged.
const LEFT_BUTTON: [usize; 3] = [1, 2, 6];

/// The classes defined here: of the web view, of what cuts it to its place,
/// and of who hears of it.
struct Classes {
    web: usize,
    place: usize,
    ear: usize,
}

/// The methods of one of these classes, and what the tests check them by.
macro_rules! answers {
    ($list:ident, $add:ident: $(
        fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? = $kind:ident $owner:literal $selector:literal;
    )*) => {
        const $list: &[Signature] = &[$(
            Signature { owner: Owner::$kind($owner), selector: $selector, declared: || <extern "C" fn(Id, Sel $(, $ty)*) $(-> $ret)? as objc::Imp>::encoding() },
        )*];

        fn $add(decl: &mut ClassDecl) -> bool {
            decl.pointer(NUMBER) $(&& decl.method($selector, $name as extern "C" fn(Id, Sel $(, $ty)*) $(-> $ret)?))*
        }
    };
}

answers! { WEB, add_web:
    fn wheel(event: Id) = Instance c"NSResponder" c"scrollWheel:";
    fn key_down(event: Id) = Instance c"NSResponder" c"keyDown:";
    fn flags_changed(event: Id) = Instance c"NSResponder" c"flagsChanged:";
    fn gets_keys() -> bool = Instance c"NSResponder" c"becomeFirstResponder";
    fn gives_keys() -> bool = Instance c"NSResponder" c"resignFirstResponder";
    fn takes_drops(types: Id) = Instance c"NSView" c"registerForDraggedTypes:";
    fn opens_menu(menu: Id, event: Id) = Instance c"NSView" c"willOpenMenu:withEvent:";
}

answers! { PLACE, add_place:
    fn is_flipped() -> bool = Instance c"NSView" c"isFlipped";
    fn hit(point: CGPoint) -> Id = Instance c"NSView" c"hitTest:";
    fn no_key(event: Id) = Instance c"NSResponder" c"keyDown:";
    fn pressed(event: Id) = Instance c"NSResponder" c"mouseDown:";
    fn dragged(event: Id) = Instance c"NSResponder" c"mouseDragged:";
    fn released(event: Id) = Instance c"NSResponder" c"mouseUp:";
}

answers! { EAR, add_ear_to:
    fn may_go(web: Id, action: Id, answer: BlockPtr) = Heard c"WKNavigationDelegate" c"webView:decidePolicyForNavigationAction:decisionHandler:";
    fn finished(web: Id, navigation: Id) = Heard c"WKNavigationDelegate" c"webView:didFinishNavigation:";
    fn ended(web: Id) = Heard c"WKNavigationDelegate" c"webViewWebContentProcessDidTerminate:";
    fn said(scripts: Id, message: Id) = Heard c"WKScriptMessageHandler" c"userContentController:didReceiveScriptMessage:";
}

/// The methods the classes here implement, for the tests to check.
pub const CALLBACKS: [&[Signature]; 3] = [WEB, PLACE, EAR];

/// The variable in which an object keeps the number of its page.
const NUMBER: &CStr = c"page";

fn classes() -> Result<&'static Classes, String> {
    static CLASSES: OnceLock<Result<Classes, String>> = OnceLock::new();
    let made = CLASSES.get_or_init(|| {
        opened()?;
        let mut web = ClassDecl::new(c"MoonshipWebView", c"WKWebView").ok_or("cannot define MoonshipWebView")?;
        let mut place = ClassDecl::new(c"MoonshipPagePlace", c"NSView").ok_or("cannot define MoonshipPagePlace")?;
        let mut ear = ClassDecl::new(c"MoonshipPageEar", c"NSObject").ok_or("cannot define MoonshipPageEar")?;
        // WebKit asks what its ear answers, not what that is called: a name
        // for it is known only where something that is open has another.
        for name in [c"WKNavigationDelegate", c"WKScriptMessageHandler"] {
            ear.protocol(name);
        }
        if !(add_web(&mut web) && add_place(&mut place) && add_ear_to(&mut ear)) {
            return Err("cannot define the methods of a page's view".into());
        }
        Ok(Classes { web: web.register() as usize, place: place.register() as usize, ear: ear.register() as usize })
    });
    made.as_ref().map_err(Clone::clone)
}

/// Tells an object of `class`, one of those above, the number of its page.
///
/// # Safety
/// `object` is a live one of that class.
unsafe fn number(object: Id, class: Id, id: u32) {
    // SAFETY: the class has the variable, which holds a number and is never
    // followed.
    unsafe { *objc::pointer_of(object, class, NUMBER) = id as usize as *mut c_void };
}

/// The page an object of one of the classes belongs to, while it is open.
fn page_of(object: Id, class: impl Fn(&Classes) -> usize) -> Option<Rc<One>> {
    let class = class(classes().ok()?) as Id;
    // SAFETY: an object of that class, whose number is none as it is made.
    one(unsafe { *objc::pointer_of(object, class, NUMBER) } as usize as u32)
}

/// Has WebKit's own view answer a message its class here answers too.
///
/// # Safety
/// As [`objc::send_above`], `this` being a web view of the class here.
unsafe fn as_webkit<A: objc::Args, R: objc::Encode>(this: Id, sel: Sel, args: A) -> R {
    let class = objc::class(c"WKWebView").expect("WebKit is open");
    // SAFETY: the caller promises it.
    unsafe { objc::send_above(this, class, sel, args) }
}

/// A scroll over the page is its own where what is under the pointer can be
/// scrolled that way, and the window's else. So it stays until it ends, also
/// where the page's part came to its end on the way.
extern "C" fn wheel(this: Id, sel: Sel, event: Id) {
    let Some(one) = page_of(this, |of| of.web) else { return };
    // NSEventPhaseBegan and NSEventPhaseMayBegin.
    const BEGINS: usize = 1 | 1 << 5;
    // SAFETY: a live event of the wheel, given to the live view it came to
    // or to the one that is around it.
    unsafe {
        let (dx, dy) = (scrolling_delta_x(event), scrolling_delta_y(event));
        let (phase, after) = (event_phase(event), momentum_phase(event));
        let begins = if phase == 0 && after == 0 {
            let now = event_timestamp(event);
            now - one.wheel.turned.replace(now) > TURNS
        } else {
            phase & BEGINS != 0
        };
        if begins {
            one.wheel.inside.set(None);
            one.wheel.began.take();
        }
        let inside = match one.wheel.inside.get() {
            Some(inside) => inside,
            None if dx == 0. && dy == 0. => {
                one.wheel.began.replace(Retained::retain(event));
                return;
            }
            None => {
                let way = if dx.abs() > dy.abs() { if dx > 0. { LEFT } else { RIGHT } } else if dy > 0. { UP } else { DOWN };
                let inside = one.scrolls.get() & way != 0;
                one.wheel.inside.set(Some(inside));
                if let Some(began) = one.wheel.began.take()
                    && inside
                {
                    as_webkit::<_, ()>(this, sel, (began.id(),));
                }
                inside
            }
        };
        if inside { as_webkit(this, sel, (event,)) } else { scroll_wheel_message(one.view, event) }
    }
}

const ESCAPE: u16 = 0x35;
/// Home, Page Up, End and Page Down.
const MOVES: [u16; 4] = [0x73, 0x74, 0x77, 0x79];

/// Whether a key types something: the space bar works a page, too, and
/// begins no word.
///
/// # Safety
/// `event` is a live event of a key.
unsafe fn types(event: Id) -> bool {
    // SAFETY: the caller promises it.
    let (held, typed) = unsafe { (modifier_flags(event), cf::text(characters(event))) };
    // One that types nothing by itself waits for the next, as an accent.
    held & (modifiers::COMMAND | modifiers::CONTROL) == 0 && typed.chars().all(|c| !c.is_control() && c != ' ' && !('\u{f700}'..='\u{f8ff}').contains(&c))
}

/// A page has the keys once it was pressed. It never keeps Escape, which
/// gives them back, nor what is typed where nothing in it takes that: one who
/// pressed a bar of a chart writes on in the window. What it had no use for
/// comes once more: then the keys that move through the conversation do.
extern "C" fn key_down(this: Id, sel: Sel, event: Id) {
    let Some(one) = page_of(this, |of| of.web) else { return };
    // SAFETY: a live event of a key, for a live view in its window.
    unsafe {
        let code = key_code(event);
        if one.given.borrow().iter().any(|given| given.id() == event) {
            if MOVES.contains(&code) {
                key_down_message(one.view, event);
            }
            return;
        }
        let typed = !one.types.get() && types(event);
        if code == ESCAPE || typed {
            make_first_responder(view_window(one.view), one.view);
            if typed {
                key_down_message(one.view, event);
            }
            return;
        }
        if let Some(event) = Retained::retain(event) {
            let mut given = one.given.borrow_mut();
            given.push_front(event);
            given.truncate(8);
        }
        as_webkit(this, sel, (event,))
    }
}

/// Which modifiers are held is the window's to know as well.
extern "C" fn flags_changed(this: Id, sel: Sel, event: Id) {
    // SAFETY: a live event of a key, for live views.
    unsafe {
        as_webkit::<_, ()>(this, sel, (event,));
        if let Some(one) = page_of(this, |of| of.web) {
            flags_changed_message(one.view, event);
        }
    }
}

extern "C" fn gets_keys(this: Id, sel: Sel) -> bool {
    keys(this, sel, true)
}

extern "C" fn gives_keys(this: Id, sel: Sel) -> bool {
    keys(this, sel, false)
}

fn keys(this: Id, sel: Sel, gets: bool) -> bool {
    // SAFETY: a live web view.
    let done = unsafe { as_webkit(this, sel, ()) };
    if done && let Some(one) = page_of(this, |of| of.web) {
        tell(one.id, Web::Keys(gets));
    }
    done
}

/// What is dropped on a page is dropped on the window.
extern "C" fn takes_drops(_: Id, _: Sel, _: Id) {}

/// What a menu of a page may offer: nothing that leads out of it, loads it
/// again or saves something of it.
const OFFERS: [&str; 8] = ["Copy", "CopyImage", "CopyLink", "CopySubject", "LookUp", "Paste", "SpeechMenu", "Translate"];

extern "C" fn opens_menu(this: Id, sel: Sel, menu: Id, event: Id) {
    let offered = |item: Id| {
        // SAFETY: a live item of the menu; its name is read at once.
        let name = unsafe { cf::text(item_identifier(item)) };
        name.strip_prefix("WKMenuItemIdentifier").is_some_and(|name| OFFERS.contains(&name))
    };
    // SAFETY: a live menu, whose items are listed before any goes.
    unsafe {
        let items = menu_items(menu);
        let items: Vec<Id> = (0..array_count(items)).map(|at| array_object_at(items, at)).collect();
        // A line stays between two that do.
        let mut line = None;
        let mut any = false;
        for item in items {
            if is_separator_item(item) {
                if let Some(before) = line.replace(item) {
                    remove_item(menu, before);
                }
            } else if offered(item) {
                if let Some(before) = line.take()
                    && !any
                {
                    remove_item(menu, before);
                }
                any = true;
            } else {
                remove_item(menu, item);
            }
        }
        if let Some(last) = line {
            remove_item(menu, last);
        }
        as_webkit(this, sel, (menu, event))
    }
}

/// Its rows count down from the top, as the view's do.
extern "C" fn is_flipped(_: Id, _: Sel) -> bool {
    true
}

/// What the pointer does is the page's only where that is seen. A press of the
/// left button comes to what cuts it to its place, which gives it to the
/// window: not to the window's view itself, which would take the keys from
/// the page by it.
extern "C" fn hit(this: Id, sel: Sel, point: CGPoint) -> Id {
    let seen = page_of(this, |of| of.place).is_some_and(|one| one.seen.get());
    let Some(class) = objc::class(c"NSView").filter(|_| seen) else { return std::ptr::null_mut() };
    // SAFETY: a live view, of NSView, and the event the application is at.
    unsafe {
        let on: Id = objc::send_above(this, class, sel, (point,));
        let event = objc::class(c"NSApplication").map_or(std::ptr::null_mut(), |app| current_event(shared_application(app)));
        // One with Control held is a right click.
        let left = !event.is_null() && event_type(event) == LEFT_BUTTON[0] && modifier_flags(event) & modifiers::CONTROL == 0;
        if left && !on.is_null() { this } else { on }
    }
}

extern "C" fn pressed(this: Id, _: Sel, event: Id) {
    to_window(this, event, mouse_down_message);
}

extern "C" fn dragged(this: Id, _: Sel, event: Id) {
    to_window(this, event, mouse_dragged_message);
}

extern "C" fn released(this: Id, _: Sel, event: Id) {
    to_window(this, event, mouse_up_message);
}

/// Gives the window's view an event of the left button over a page: what comes
/// of a press it handed on goes from there to the page ([`led`]).
fn to_window(this: Id, event: Id, message: unsafe fn(Id, Id)) {
    if let Some(one) = page_of(this, |of| of.place) {
        // SAFETY: a live view, and the event AppKit gave the one in it.
        unsafe { message(one.view, event) }
    }
}

/// A key the page had no use for goes no further by itself.
extern "C" fn no_key(_: Id, _: Sel, _: Id) {}

/// The document is loaded once, and the page once in its frame: that is there
/// before anything of the page's own is. From there it goes nowhere but to
/// another part of itself.
extern "C" fn may_go(this: Id, _: Sel, _: Id, action: Id, answer: BlockPtr) {
    let may = page_of(this, |of| of.ear).is_some_and(|one| {
        // SAFETY: a live action, and what it answers, each read at once.
        let (main, to) = objc::autoreleasepool(|| unsafe {
            let (frame, url) = (target_frame(action), url_of(request_of(action)));
            ((!frame.is_null()).then(|| is_main_frame(frame)), if url.is_null() { String::new() } else { cf::text(absolute_string(url)) })
        });
        match main {
            Some(true) => to == "about:blank" && one.loads.take(),
            Some(false) => to == "about:srcdoc" && one.frames.take() || to.starts_with("about:srcdoc#"),
            // A window of its own.
            None => false,
        }
    });
    // SAFETY: WebKit's block, which takes a WKNavigationActionPolicy and is
    // to be called once: cancel, or allow.
    unsafe { answer.call::<_, ()>((isize::from(may),)) }
}

extern "C" fn finished(this: Id, _: Sel, _: Id, _: Id) {
    if let Some(one) = page_of(this, |of| of.ear) {
        tell(one.id, Web::Loaded);
    }
}

extern "C" fn ended(this: Id, _: Sel, _: Id) {
    if let Some(one) = page_of(this, |of| of.ear) {
        tell(one.id, Web::Ended);
    }
}

extern "C" fn said(this: Id, _: Sel, _: Id, message: Id) {
    let (Some(one), Some(string)) = (page_of(this, |of| of.ear), objc::class(c"NSString")) else { return };
    // SAFETY: a live message, whose body is read at once if it is a string,
    // and whose frame is kept.
    let said = objc::autoreleasepool(|| unsafe {
        let known = one.frame.borrow().is_some();
        if !known
            && let Some(frame) = Retained::retain(frame_of(message))
        {
            one.frame.replace(Some(frame));
            one.waits.take().iter().for_each(|script| one.run(script));
        }
        let body = body_of(message);
        (!body.is_null() && is_kind_of_class(body, string)).then(|| cf::text(body))
    });
    if let Some(said) = said {
        tell(one.id, Web::Said(said));
    }
}
