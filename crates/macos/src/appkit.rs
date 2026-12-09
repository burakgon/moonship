//! AppKit and Core Animation: the application, its window, and the view
//! Moonship draws into with Metal. The view is a class defined here at run
//! time: it turns what AppKit tells it into [`Event`]s, and gives them to
//! a Rust [`Handler`] one at a time, on the main thread.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crate::cf::{self, Cf};
use crate::frameworks::{CGPoint, CGRect, CGSize, loaded, os};
use crate::metal::{Buffer, Device, Frame};
use crate::objc::{self, ClassDecl, Encode, Id, Owner, Retained, Sel, Signature, methods};

/// A range of UTF-16 code units, as Cocoa's text system counts them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NSRange {
    pub location: usize,
    pub length: usize,
}

// SAFETY: `@encode(NSRange)` and `@encode(NSRange *)`.
unsafe impl Encode for NSRange {
    const ENCODING: &'static str = "{_NSRange=QQ}";
}
// SAFETY: as above.
unsafe impl Encode for *mut NSRange {
    const ENCODING: &'static str = "^{_NSRange=QQ}";
}

/// `NSNotFound`: no position.
const NOT_FOUND: usize = isize::MAX as usize;

/// `NSEventModifierFlags`: which modifiers are down. The low bits tell the
/// left key from the right one.
pub mod modifiers {
    pub const CAPS_LOCK: usize = 1 << 16;
    pub const SHIFT: usize = 1 << 17;
    pub const CONTROL: usize = 1 << 18;
    pub const OPTION: usize = 1 << 19;
    pub const COMMAND: usize = 1 << 20;
    pub const NUMERIC_PAD: usize = 1 << 21;
    pub const FUNCTION: usize = 1 << 23;
    pub const LEFT_CONTROL: usize = 0x1;
    pub const LEFT_SHIFT: usize = 0x2;
    pub const RIGHT_SHIFT: usize = 0x4;
    pub const LEFT_COMMAND: usize = 0x8;
    pub const RIGHT_COMMAND: usize = 0x10;
    pub const LEFT_OPTION: usize = 0x20;
    pub const RIGHT_OPTION: usize = 0x40;
    pub const RIGHT_CONTROL: usize = 0x2000;
}

const KEY_DOWN: usize = 10;

/// How the application shows itself (`NSApplicationActivationPolicy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// In the Dock and the menu bar, as an ordinary app.
    Regular = 0,
    /// Never: no Dock icon, no menu bar, and it can never become active,
    /// so it never takes focus. For tests.
    Prohibited = 2,
}

/// What happened to a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Down,
    Up,
    /// A modifier key went down or up: `modifiers` says which are down now.
    Modifiers,
}

/// A key pressed or released.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Key {
    pub kind: Option<KeyKind>,
    /// The key's virtual key code (`kVK_…`): where it is on the keyboard.
    pub code: u16,
    /// [`modifiers`] down with it.
    pub modifiers: usize,
    /// What the key types with its modifiers, in the keyboard's layout.
    pub characters: String,
    /// What it types with no modifiers at all.
    pub base: String,
    /// What it types with Shift alone.
    pub shifted: String,
    /// Held down long enough to repeat.
    pub repeat: bool,
    /// The text input methods made of the key press: empty if they made
    /// none, as for keys that type nothing.
    pub text: String,
    /// The key went to text being composed by an input method, such as a
    /// dead key or a Japanese input method's: then `text` is all it sends.
    pub composing: bool,
}

/// What the view tells its handler.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Key(Key),
    /// Text an input method commits outside a key press, as when a
    /// candidate is clicked, or the emoji picker's.
    Text(String),
    /// Text an input method is composing, shown where the text cursor is
    /// until it is committed or cancelled; empty when there is none.
    /// `selected` is where the input method's own cursor is in it, in chars.
    Marked { text: String, selected: usize },
    /// The display is ready for the frame [`View::request_frame`] asked for.
    Frame,
    /// The view's size changed: in pixels, and pixels to a point.
    Resized { width: usize, height: usize, scale: f64 },
    /// A [`Waker`] woke the main thread.
    Wake,
    /// The window is closing.
    Close,
}

/// Where the view's events go, one at a time.
pub trait Handler {
    fn event(&mut self, view: View, event: Event);
}

methods! {
    fn shared_application() -> Id = Class c"NSApplication" c"sharedApplication";
    fn set_activation_policy(policy: isize) -> bool = Instance c"NSApplication" c"setActivationPolicy:";
    fn activation_policy() -> isize = Instance c"NSApplication" c"activationPolicy";
    fn run() = Instance c"NSApplication" c"run";
    fn terminate(sender: Id) = Instance c"NSApplication" c"terminate:";
    fn init_window(rect: CGRect, style: usize, backing: usize, defer: bool) -> Id = Instance c"NSWindow" c"initWithContentRect:styleMask:backing:defer:";
    fn set_released_when_closed(released: bool) = Instance c"NSWindow" c"setReleasedWhenClosed:";
    fn set_title(title: Id) = Instance c"NSWindow" c"setTitle:";
    fn set_content_view(view: Id) = Instance c"NSWindow" c"setContentView:";
    fn set_window_delegate(delegate: Id) = Instance c"NSWindow" c"setDelegate:";
    fn make_first_responder(responder: Id) -> bool = Instance c"NSWindow" c"makeFirstResponder:";
    fn make_key_and_order_front(sender: Id) = Instance c"NSWindow" c"makeKeyAndOrderFront:";
    fn set_content_size(size: CGSize) = Instance c"NSWindow" c"setContentSize:";
    fn backing_scale_factor() -> f64 = Instance c"NSWindow" c"backingScaleFactor";
    fn is_visible() -> bool = Instance c"NSWindow" c"isVisible";
    fn convert_rect_to_screen(rect: CGRect) -> CGRect = Instance c"NSWindow" c"convertRectToScreen:";
    fn init_view(frame: CGRect) -> Id = Instance c"NSView" c"initWithFrame:";
    fn set_wants_layer(wants: bool) = Instance c"NSView" c"setWantsLayer:";
    fn set_layer(layer: Id) = Instance c"NSView" c"setLayer:";
    fn bounds() -> CGRect = Instance c"NSView" c"bounds";
    fn view_window() -> Id = Instance c"NSView" c"window";
    fn convert_rect_to_view(rect: CGRect, view: Id) -> CGRect = Instance c"NSView" c"convertRect:toView:";
    fn display_link(target: Id, selector: Sel) -> Id = Instance c"NSView" c"displayLinkWithTarget:selector:";
    fn interpret_key_events(events: Id) = Instance c"NSResponder" c"interpretKeyEvents:";
    fn metal_layer() -> Id = Class c"CAMetalLayer" c"layer";
    fn set_device(device: Id) = Instance c"CAMetalLayer" c"setDevice:";
    fn set_pixel_format(format: usize) = Instance c"CAMetalLayer" c"setPixelFormat:";
    fn set_framebuffer_only(only: bool) = Instance c"CAMetalLayer" c"setFramebufferOnly:";
    fn set_drawable_size(size: CGSize) = Instance c"CAMetalLayer" c"setDrawableSize:";
    fn set_colorspace(space: *const c_void) = Instance c"CAMetalLayer" c"setColorspace:";
    fn next_drawable() -> Id = Instance c"CAMetalLayer" c"nextDrawable";
    fn set_contents_scale(scale: f64) = Instance c"CALayer" c"setContentsScale:";
    fn set_opaque(opaque: bool) = Instance c"CALayer" c"setOpaque:";
    fn drawable_texture() -> Id = Protocol c"CAMetalDrawable" c"texture";
    fn add_to_run_loop(run_loop: Id, mode: Id) = Instance c"CADisplayLink" c"addToRunLoop:forMode:";
    fn set_paused(paused: bool) = Instance c"CADisplayLink" c"setPaused:";
    fn main_run_loop() -> Id = Class c"NSRunLoop" c"mainRunLoop";
    fn array_with_object(object: Id) -> Id = Class c"NSArray" c"arrayWithObject:";
    fn empty_array() -> Id = Class c"NSArray" c"array";
    fn is_kind_of_class(class: Id) -> bool = Instance c"NSObject" c"isKindOfClass:";
    fn attributed_string_text() -> Id = Instance c"NSAttributedString" c"string";
    fn event_type() -> usize = Instance c"NSEvent" c"type";
    fn key_code() -> u16 = Instance c"NSEvent" c"keyCode";
    fn modifier_flags() -> usize = Instance c"NSEvent" c"modifierFlags";
    fn characters() -> Id = Instance c"NSEvent" c"characters";
    fn characters_by_applying_modifiers(modifiers: usize) -> Id = Instance c"NSEvent" c"charactersByApplyingModifiers:";
    fn is_a_repeat() -> bool = Instance c"NSEvent" c"isARepeat";
    fn key_event(kind: usize, location: CGPoint, modifiers: usize, timestamp: f64, window: isize, context: Id, characters: Id, unmodified: Id, repeat: bool, code: u16) -> Id = Class c"NSEvent" c"keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:";
    fn key_down_message(event: Id) = Instance c"NSResponder" c"keyDown:";
    fn set_marked_text_message(string: Id, selected: NSRange, replacement: NSRange) = Protocol c"NSTextInputClient" c"setMarkedText:selectedRange:replacementRange:";
    fn insert_text_message(string: Id, replacement: NSRange) = Protocol c"NSTextInputClient" c"insertText:replacementRange:";
}

/// The application: one per process.
#[derive(Debug, Clone, Copy)]
pub struct App(Id);

impl App {
    pub fn new(policy: Policy) -> Result<App, String> {
        os()?;
        let class = objc::class(c"NSApplication").ok_or("no NSApplication")?;
        // SAFETY: the shared application lives for the whole process.
        let app = unsafe { shared_application(class) };
        if app.is_null() {
            return Err("no application".into());
        }
        // SAFETY: the shared application, and a policy it knows. Asking for
        // the policy it has already (a command line's is Prohibited) fails,
        // so what counts is the policy it ends up with.
        if unsafe { !set_activation_policy(app, policy as isize) && activation_policy(app) != policy as isize } {
            return Err("cannot set the application's activation policy".into());
        }
        Ok(App(app))
    }

    /// Runs the application's event loop: it returns only by ending the
    /// process.
    pub fn run(&self) {
        // SAFETY: the shared application, on the main thread.
        unsafe { run(self.0) }
    }

    pub fn terminate(&self) {
        // SAFETY: as above.
        unsafe { terminate(self.0, std::ptr::null_mut()) }
    }
}

/// The window, holding the one view Moonship draws into.
#[derive(Debug)]
pub struct Window {
    window: Retained,
    view: View,
}

impl Window {
    /// A window of `size` points that gives the view's events to
    /// `handler`. Its frames can be copied out if `readable` (for tests).
    pub fn new(title: &str, size: (f64, f64), device: &Device, readable: bool, handler: Box<dyn Handler>) -> Result<Window, String> {
        let class = view_class()?;
        let title = cf::string(title)?;
        let space = Space::srgb()?;
        let window_class = objc::class(c"NSWindow").ok_or("no NSWindow")?;
        let rect = CGRect { origin: CGPoint::default(), size: CGSize { width: size.0, height: size.1 } };
        objc::autoreleasepool(|| {
            // SAFETY: alloc and init make objects this side owns; the
            // window keeps its view, which keeps its state and layer, for
            // the life of the process; the display link and layer are
            // retained from autoreleased objects within the pool.
            unsafe {
                // Titled, closable, miniaturizable and resizable; buffered.
                let window = Retained::take(init_window(cf::alloc(window_class), rect, 15, 2, false)).ok_or("no window")?;
                set_released_when_closed(window.id(), false);
                set_title(window.id(), title.as_id());
                let view = Retained::take(init_view(cf::alloc(class), rect)).ok_or("no view")?;
                let layer = Retained::retain(metal_layer(objc::class(c"CAMetalLayer").ok_or("no CAMetalLayer")?)).ok_or("no layer")?;
                set_device(layer.id(), device.id());
                set_pixel_format(layer.id(), crate::metal::PixelFormat::Bgra8 as usize);
                set_framebuffer_only(layer.id(), !readable);
                set_opaque(layer.id(), true);
                set_colorspace(layer.id(), space.0.as_ptr());
                let state = Box::new(State {
                    handler: RefCell::new(handler),
                    queue: RefCell::new(VecDeque::new()),
                    layer,
                    link: RefCell::new(None),
                    wanted: Cell::new(false),
                    dispatched: Cell::new(false),
                    typed: RefCell::new(None),
                    marked: RefCell::new(String::new()),
                    composed: Cell::new(false),
                    cursor: Cell::new(CGRect::default()),
                    size: Cell::new((0, 0, 1.0)),
                    wake: Arc::new(Wake { view: view.id() as usize, pending: AtomicBool::new(false) }),
                });
                *objc::pointer_of(view.id(), class, c"state") = Box::into_raw(state).cast();
                set_layer(view.id(), state_of(view.id()).layer.id());
                set_wants_layer(view.id(), true);
                set_content_view(window.id(), view.id());
                set_window_delegate(window.id(), view.id());
                make_first_responder(window.id(), view.id());
                let link = Retained::retain(display_link(view.id(), view.id(), objc::sel(c"step:"))).ok_or("no display link")?;
                let run_loop = main_run_loop(objc::class(c"NSRunLoop").ok_or("no NSRunLoop")?);
                add_to_run_loop(link.id(), run_loop, loaded().cf.kCFRunLoopCommonModes.cast_mut().cast());
                set_paused(link.id(), true);
                *state_of(view.id()).link.borrow_mut() = Some(link);
                fit(view.id());
                // The window holds the view now.
                let view = View(view.id());
                Ok(Window { window, view })
            }
        })
    }

    /// Shows the window in front, and makes it the key window.
    pub fn show(&self) {
        // SAFETY: a live window.
        unsafe { make_key_and_order_front(self.window.id(), std::ptr::null_mut()) }
    }

    pub fn view(&self) -> View {
        self.view
    }
}

/// A color space this side owns.
struct Space(Cf);

impl Space {
    fn srgb() -> Result<Space, String> {
        let os = os()?;
        // SAFETY: a color space's name; a Create function's result is owned.
        unsafe { Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)) }.map(Space).ok_or_else(|| "no sRGB".into())
    }
}

/// The view, which lives as long as the process: only ever used on the
/// main thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View(Id);

impl View {
    /// Asks for an [`Event::Frame`] when the display next refreshes; at
    /// once if the window is not on the screen, where no display paces it.
    pub fn request_frame(self) {
        let state = state_of(self.0);
        state.wanted.set(true);
        // SAFETY: a live view in a live window.
        if unsafe { !is_visible(view_window(self.0)) } {
            if !state.dispatched.replace(true) {
                // SAFETY: the view lives as long as the process.
                unsafe { crate::dispatch::main_async(self.0.cast(), frame_now) }
            }
            return;
        }
        if let Some(link) = state.link.borrow().as_ref() {
            // SAFETY: a live display link.
            unsafe { set_paused(link.id(), false) }
        }
    }

    /// The next drawable to draw a frame into; None if the display has none
    /// free.
    pub fn next_drawable(self) -> Option<Drawable> {
        // SAFETY: a live layer; an autoreleased drawable, retained.
        unsafe { Retained::retain(next_drawable(state_of(self.0).layer.id())) }.map(Drawable)
    }

    /// The view's size in pixels, and pixels to a point.
    pub fn size(self) -> (usize, usize, f64) {
        state_of(self.0).size.get()
    }

    /// Where the text cursor is, in pixels from the view's top left: input
    /// methods put their candidates by it.
    pub fn set_text_cursor(self, x: usize, y: usize, width: usize, height: usize) {
        let scale = self.size().2;
        let rect = CGRect { origin: CGPoint { x: x as f64 / scale, y: y as f64 / scale }, size: CGSize { width: width as f64 / scale, height: height as f64 / scale } };
        state_of(self.0).cursor.set(rect);
    }

    /// Resizes the window to make the view `width` by `height` points.
    pub fn set_size(self, width: f64, height: f64) {
        // SAFETY: a live view in a live window.
        unsafe { set_content_size(view_window(self.0), CGSize { width, height }) }
    }

    /// Something any thread can wake the main thread with.
    pub fn waker(self) -> Waker {
        Waker(state_of(self.0).wake.clone())
    }

    /// Hands the view a key as AppKit would: for tests, which have no
    /// keyboard. `characters` is what the key types with `modifiers`, and
    /// `unmodified` what it types with none but Shift.
    pub fn press(self, code: u16, modifiers: usize, characters: &str, unmodified: &str) -> Result<(), String> {
        let (characters, unmodified) = (cf::string(characters)?, cf::string(unmodified)?);
        let class = objc::class(c"NSEvent").ok_or("no NSEvent")?;
        objc::autoreleasepool(|| {
            // SAFETY: an autoreleased event used within the pool, sent to a
            // live view.
            unsafe {
                let event = key_event(class, KEY_DOWN, CGPoint::default(), modifiers, 0.0, 0, std::ptr::null_mut(), characters.as_id(), unmodified.as_id(), false, code);
                if event.is_null() {
                    return Err("no event".to_string());
                }
                key_down_message(self.0, event);
                Ok(())
            }
        })
    }
}

impl View {
    /// Hands the view text an input method is composing, its cursor after
    /// `selected` chars, as AppKit would: for tests.
    pub fn compose(self, text: &str, selected: usize) -> Result<(), String> {
        let string = cf::string(text)?;
        let location = text.chars().take(selected).map(char::len_utf16).sum();
        // SAFETY: a live view, which implements the method, and a live
        // string.
        unsafe { set_marked_text_message(self.0, string.as_id(), NSRange { location, length: 0 }, NSRange { location: NOT_FOUND, length: 0 }) };
        Ok(())
    }

    /// Hands the view text an input method commits, as AppKit would: for
    /// tests.
    pub fn commit(self, text: &str) -> Result<(), String> {
        let string = cf::string(text)?;
        // SAFETY: as above.
        unsafe { insert_text_message(self.0, string.as_id(), NSRange { location: NOT_FOUND, length: 0 }) };
        Ok(())
    }
}

/// A drawable of the window's layer: a texture to draw a frame into, then
/// to present.
#[derive(Debug)]
pub struct Drawable(Retained);

impl Drawable {
    pub fn id(&self) -> Id {
        self.0.id()
    }

    /// Its texture, as long as the drawable lives.
    pub fn texture(&self) -> Id {
        // SAFETY: a live drawable.
        unsafe { drawable_texture(self.0.id()) }
    }

    /// Copies the pixels `frame` draws into this drawable, to be read once
    /// the frame is done: with the drawable's width and height. The window
    /// must have been made `readable`, and the frame not yet committed.
    pub fn copy(&self, frame: &Frame) -> Result<(Buffer, usize, usize), String> {
        let texture = self.texture();
        // SAFETY: the live drawable's texture, which a readable window's
        // layer lets the GPU read, copied whole.
        unsafe {
            let (width, height) = crate::metal::texture_size(texture);
            frame.copy(texture, width, height).map(|buffer| (buffer, width, height))
        }
    }

    /// Shows the drawable once `frame` is drawn into it.
    pub fn present(&self, frame: &Frame) {
        // SAFETY: a live drawable.
        unsafe { frame.present(self.0.id()) }
    }
}

/// Wakes the main thread from any thread: the view gets an [`Event::Wake`].
/// Wakes not yet delivered are one.
#[derive(Debug, Clone)]
pub struct Waker(Arc<Wake>);

#[derive(Debug)]
struct Wake {
    /// The view, which only the main thread touches.
    view: usize,
    pending: AtomicBool,
}

impl Waker {
    pub fn wake(&self) {
        if !self.0.pending.swap(true, Ordering::AcqRel) {
            let context = Arc::into_raw(self.0.clone()).cast_mut().cast();
            // SAFETY: the main queue lives forever; the context is a
            // reference the function takes back.
            unsafe { crate::dispatch::main_async(context, woken) }
        }
    }
}

extern "C" fn woken(context: *mut c_void) {
    // SAFETY: the reference `wake` gave.
    let wake = unsafe { Arc::from_raw(context.cast_const().cast::<Wake>()) };
    wake.pending.store(false, Ordering::Release);
    deliver(wake.view as Id, Event::Wake);
}

/// The view's state, owned by the view.
struct State {
    handler: RefCell<Box<dyn Handler>>,
    /// Events not yet handled: one comes while another is being handled
    /// when the handler makes AppKit call the view again.
    queue: RefCell<VecDeque<Event>>,
    layer: Retained,
    link: RefCell<Option<Retained>>,
    /// A frame was asked for since the last.
    wanted: Cell<bool>,
    /// A frame is on its way through the main queue, for a window not on
    /// the screen.
    dispatched: Cell<bool>,
    /// Text input methods made of the key press being handled, if one is.
    typed: RefCell<Option<String>>,
    /// The text being composed.
    marked: RefCell<String>,
    /// Composition began, changed or ended during the key press.
    composed: Cell<bool>,
    /// The text cursor, in points from the view's top left.
    cursor: Cell<CGRect>,
    size: Cell<(usize, usize, f64)>,
    wake: Arc<Wake>,
}

fn state_of<'a>(view: Id) -> &'a State {
    // SAFETY: every view of the class has its state set when it is made,
    // and keeps it for the life of the process.
    unsafe { &*(*objc::pointer_of(view, view_class().expect("the class exists"), c"state")).cast::<State>() }
}

/// Queues an event, and hands the handler every queued event unless it is
/// handling one already: then it gets this one when it is done.
fn deliver(view: Id, event: Event) {
    let state = state_of(view);
    state.queue.borrow_mut().push_back(event);
    let Ok(mut handler) = state.handler.try_borrow_mut() else { return };
    loop {
        let Some(event) = state.queue.borrow_mut().pop_front() else { break };
        handler.event(View(view), event);
    }
}

/// Gives the layer the view's size, and the handler too if it changed.
fn fit(view: Id) {
    let state = state_of(view);
    // SAFETY: a live view in a live window, and its live layer.
    let (bounds, scale) = unsafe { (bounds(view), backing_scale_factor(view_window(view))) };
    let size = ((bounds.size.width * scale).round() as usize, (bounds.size.height * scale).round() as usize, scale);
    if size == state.size.get() {
        return;
    }
    state.size.set(size);
    // SAFETY: as above.
    unsafe {
        set_contents_scale(state.layer.id(), scale);
        set_drawable_size(state.layer.id(), CGSize { width: size.0.max(1) as f64, height: size.1.max(1) as f64 });
    }
    deliver(view, Event::Resized { width: size.0, height: size.1, scale });
}

/// The text of an `NSString` or an `NSAttributedString`.
///
/// # Safety
/// `string` must be nil or a live object of one of those classes.
unsafe fn string_of(string: Id) -> String {
    let attributed = objc::class(c"NSAttributedString");
    // SAFETY: the caller promises a live string, or nil.
    unsafe {
        match attributed {
            Some(class) if !string.is_null() && is_kind_of_class(string, class) => cf::text(attributed_string_text(string)),
            _ => cf::text(string),
        }
    }
}

/// A key event's fields.
///
/// # Safety
/// `event` must be a live key or flags-changed event.
unsafe fn key_of(event: Id, kind: KeyKind) -> Key {
    // SAFETY: the caller promises a live event; only key events answer the
    // character methods, so a modifier key's event is not asked them.
    unsafe {
        let (code, modifiers) = (key_code(event), modifier_flags(event));
        let mut key = Key { kind: Some(kind), code, modifiers, ..Key::default() };
        if kind != KeyKind::Modifiers {
            key.characters = cf::text(characters(event));
            key.base = cf::text(characters_by_applying_modifiers(event, 0));
            key.shifted = cf::text(characters_by_applying_modifiers(event, modifiers::SHIFT));
            key.repeat = event_type(event) == KEY_DOWN && is_a_repeat(event);
        }
        key
    }
}

/// Counts UTF-16 code units, as Cocoa does.
fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The char at which `units` UTF-16 code units of `text` end.
fn chars_in(text: &str, units: usize) -> usize {
    let mut seen = 0;
    text.chars().take_while(|c| {
        seen += c.len_utf16();
        seen <= units
    }).count()
}

macro_rules! callbacks {
    ($(
        fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? = $kind:ident $owner:literal $selector:literal;
    )*) => {
        /// The methods the view implements, for the tests to check against
        /// the declarations of the methods they implement.
        pub const CALLBACKS: &[Signature] = &[$(
            Signature {
                owner: Owner::$kind($owner),
                selector: $selector,
                declared: || <extern "C" fn(Id, Sel $(, $ty)*) $(-> $ret)? as objc::Imp>::encoding(),
            },
        )*];

        fn add_callbacks(decl: &mut ClassDecl) -> bool {
            true $(&& decl.method($selector, $name as extern "C" fn(Id, Sel $(, $ty)*) $(-> $ret)?))*
        }
    };
}

callbacks! {
    fn accepts_first_responder() -> bool = Instance c"NSResponder" c"acceptsFirstResponder";
    fn is_flipped() -> bool = Instance c"NSView" c"isFlipped";
    fn key_down(event: Id) = Instance c"NSResponder" c"keyDown:";
    fn key_up(event: Id) = Instance c"NSResponder" c"keyUp:";
    fn flags_changed(event: Id) = Instance c"NSResponder" c"flagsChanged:";
    fn insert_text(string: Id, replacement: NSRange) = Protocol c"NSTextInputClient" c"insertText:replacementRange:";
    fn do_command(selector: Sel) = Protocol c"NSTextInputClient" c"doCommandBySelector:";
    fn set_marked_text(string: Id, selected: NSRange, replacement: NSRange) = Protocol c"NSTextInputClient" c"setMarkedText:selectedRange:replacementRange:";
    fn unmark_text() = Protocol c"NSTextInputClient" c"unmarkText";
    fn selected_range() -> NSRange = Protocol c"NSTextInputClient" c"selectedRange";
    fn marked_range() -> NSRange = Protocol c"NSTextInputClient" c"markedRange";
    fn has_marked_text() -> bool = Protocol c"NSTextInputClient" c"hasMarkedText";
    fn attributed_substring(range: NSRange, actual: *mut NSRange) -> Id = Protocol c"NSTextInputClient" c"attributedSubstringForProposedRange:actualRange:";
    fn valid_attributes() -> Id = Protocol c"NSTextInputClient" c"validAttributesForMarkedText";
    fn first_rect(range: NSRange, actual: *mut NSRange) -> CGRect = Protocol c"NSTextInputClient" c"firstRectForCharacterRange:actualRange:";
    fn character_index(point: CGPoint) -> usize = Protocol c"NSTextInputClient" c"characterIndexForPoint:";
    fn window_did_resize(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidResize:";
    fn window_did_change_backing(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidChangeBackingProperties:";
    fn window_will_close(notification: Id) = Protocol c"NSWindowDelegate" c"windowWillClose:";
}

/// The view's class, defined the first time it is asked for.
fn view_class() -> Result<Id, String> {
    static CLASS: OnceLock<Result<usize, String>> = OnceLock::new();
    CLASS
        .get_or_init(|| {
            os()?;
            let mut decl = ClassDecl::new(c"MoonshipView", c"NSView").ok_or("cannot define MoonshipView")?;
            // The display link's target method, which no class declares.
            let step: extern "C" fn(Id, Sel, Id) = step;
            if !(decl.pointer(c"state") && decl.protocol(c"NSTextInputClient") && decl.protocol(c"NSWindowDelegate") && add_callbacks(&mut decl) && decl.method(c"step:", step)) {
                return Err("cannot define MoonshipView's methods".into());
            }
            Ok(decl.register() as usize)
        })
        .clone()
        .map(|class| class as Id)
}

extern "C" fn accepts_first_responder(_: Id, _: Sel) -> bool {
    true
}

/// Rows count down from the top, as a terminal's do.
extern "C" fn is_flipped(_: Id, _: Sel) -> bool {
    true
}

extern "C" fn key_down(this: Id, _: Sel, event: Id) {
    let state = state_of(this);
    let was_composing = !state.marked.borrow().is_empty();
    *state.typed.borrow_mut() = Some(String::new());
    state.composed.set(false);
    // SAFETY: a live view; an autoreleased array of the live event. Input
    // methods answer through the text input methods below.
    unsafe {
        if let Some(array) = objc::class(c"NSArray") {
            interpret_key_events(this, array_with_object(array, event));
        }
    }
    let text = state.typed.borrow_mut().take().unwrap_or_default();
    let composing = was_composing || state.composed.get() || !state.marked.borrow().is_empty();
    // SAFETY: a live key event.
    let key = Key { text, composing, ..unsafe { key_of(event, KeyKind::Down) } };
    deliver(this, Event::Key(key));
}

extern "C" fn key_up(this: Id, _: Sel, event: Id) {
    // SAFETY: a live key event.
    deliver(this, Event::Key(unsafe { key_of(event, KeyKind::Up) }));
}

extern "C" fn flags_changed(this: Id, _: Sel, event: Id) {
    // SAFETY: a live flags-changed event.
    deliver(this, Event::Key(unsafe { key_of(event, KeyKind::Modifiers) }));
}

extern "C" fn insert_text(this: Id, _: Sel, string: Id, _: NSRange) {
    let state = state_of(this);
    // SAFETY: input methods insert strings.
    let text = unsafe { string_of(string) };
    if !state.marked.borrow().is_empty() {
        state.marked.borrow_mut().clear();
        state.composed.set(true);
        deliver(this, Event::Marked { text: String::new(), selected: 0 });
    }
    let mut typed = state.typed.borrow_mut();
    match typed.as_mut() {
        Some(typed) => typed.push_str(&text),
        None => {
            drop(typed);
            deliver(this, Event::Text(text));
        }
    }
}

/// Keys are encoded by the handler, which knows what the program asked
/// for; answering here also keeps AppKit from beeping.
extern "C" fn do_command(_: Id, _: Sel, _: Sel) {}

extern "C" fn set_marked_text(this: Id, _: Sel, string: Id, selected: NSRange, _: NSRange) {
    let state = state_of(this);
    // SAFETY: input methods mark strings.
    let text = unsafe { string_of(string) };
    let selected = chars_in(&text, selected.location);
    state.composed.set(true);
    state.marked.borrow_mut().clone_from(&text);
    deliver(this, Event::Marked { text, selected });
}

extern "C" fn unmark_text(this: Id, _: Sel) {
    let state = state_of(this);
    state.marked.borrow_mut().clear();
    state.composed.set(true);
    deliver(this, Event::Marked { text: String::new(), selected: 0 });
}

extern "C" fn selected_range(_: Id, _: Sel) -> NSRange {
    NSRange { location: NOT_FOUND, length: 0 }
}

extern "C" fn marked_range(this: Id, _: Sel) -> NSRange {
    match utf16_len(&state_of(this).marked.borrow()) {
        0 => NSRange { location: NOT_FOUND, length: 0 },
        length => NSRange { location: 0, length },
    }
}

extern "C" fn has_marked_text(this: Id, _: Sel) -> bool {
    !state_of(this).marked.borrow().is_empty()
}

extern "C" fn attributed_substring(_: Id, _: Sel, _: NSRange, _: *mut NSRange) -> Id {
    std::ptr::null_mut()
}

extern "C" fn valid_attributes(_: Id, _: Sel) -> Id {
    // SAFETY: an autoreleased empty array.
    objc::class(c"NSArray").map_or(std::ptr::null_mut(), |class| unsafe { empty_array(class) })
}

/// Where the text cursor is on the screen, for an input method's
/// candidates.
extern "C" fn first_rect(this: Id, _: Sel, _: NSRange, actual: *mut NSRange) -> CGRect {
    if !actual.is_null() {
        // SAFETY: the caller's range, to be told which range the rectangle
        // is for.
        unsafe { *actual = marked_range(this, objc::sel(c"markedRange")) };
    }
    let cursor = state_of(this).cursor.get();
    // SAFETY: a live view in a live window.
    unsafe {
        let window = view_window(this);
        convert_rect_to_screen(window, convert_rect_to_view(this, cursor, std::ptr::null_mut()))
    }
}

extern "C" fn character_index(_: Id, _: Sel, _: CGPoint) -> usize {
    NOT_FOUND
}

extern "C" fn window_did_resize(this: Id, _: Sel, _: Id) {
    fit(this);
}

extern "C" fn window_did_change_backing(this: Id, _: Sel, _: Id) {
    fit(this);
}

extern "C" fn window_will_close(this: Id, _: Sel, _: Id) {
    deliver(this, Event::Close);
}

/// A frame for a window not on the screen.
extern "C" fn frame_now(view: *mut c_void) {
    let (view, state) = (view.cast::<objc::Object>(), state_of(view.cast()));
    state.dispatched.set(false);
    if state.wanted.replace(false) {
        deliver(view, Event::Frame);
    }
}

/// The display refreshed: a frame if one was asked for, then rest until
/// another is.
extern "C" fn step(this: Id, _: Sel, link: Id) {
    let state = state_of(this);
    if state.wanted.replace(false) {
        deliver(this, Event::Frame);
    }
    if !state.wanted.get() {
        // SAFETY: the live display link that called.
        unsafe { set_paused(link, true) }
    }
}
