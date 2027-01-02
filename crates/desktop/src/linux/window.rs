//! The App's GTK windows. Only the main thread touches their state. What
//! GTK calls back carries the number of the window it was asked for, and
//! one that comes after that window closed does nothing. A worker can queue
//! a wake, also after the window closed, without holding any GTK object or
//! a pointer to the window.
use super::graphics::{Buffer, Device, Frame, PixelFormat, Texture};
use super::tip::Tip;
use super::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[path = "../../due.rs"]
mod due;
#[path = "../../events.rs"]
mod events;
pub use events::*;
mod input;
mod reader;

type Source = extern "C" fn(Ptr) -> i32;
/// GLib's `GValue`: what kind of thing it holds, and that. And its number for
/// text.
type Value = [u64; 3];
const TEXT: usize = 16 << 2;
library!(c"libgtk-4.so.1",
    gtk_get_minor_version() -> u32;
    gtk_init_check() -> i32;
    gtk_window_new() -> Ptr;
    gtk_window_group_new() -> Ptr;
    gtk_window_group_add_window(group: Ptr, window: Ptr);
    gtk_window_destroy(win:Ptr);
    gtk_window_set_title(win:Ptr,title:*const c_char);
    gtk_window_set_default_size(win:Ptr,w:i32,h:i32);
    gtk_window_set_child(win:Ptr,child:Ptr);
    gtk_window_present(win:Ptr);
    gtk_window_is_active(win:Ptr) -> i32;
    gtk_window_is_fullscreen(win:Ptr) -> i32;
    gtk_window_fullscreen(win:Ptr);
    gtk_window_unfullscreen(win:Ptr);
    gtk_window_minimize(win:Ptr);
    gtk_window_maximize(win:Ptr);
    gtk_window_unmaximize(win:Ptr);
    gtk_window_is_maximized(win:Ptr) -> i32;
    gtk_window_set_titlebar(win:Ptr,titlebar:Ptr);
    gtk_window_close(win:Ptr);
    gtk_box_new(orientation:i32,spacing:i32) -> Ptr;
    gtk_widget_set_visible(widget:Ptr,visible:i32);
    gtk_widget_realize(widget:Ptr);
    gtk_widget_get_realized(widget:Ptr) -> i32;
    gtk_widget_set_cursor_from_name(widget:Ptr,name:*const c_char);
    gtk_widget_set_focusable(widget:Ptr,enabled:i32);
    gtk_widget_set_halign(widget:Ptr,align:i32);
    gtk_widget_grab_focus(widget:Ptr) -> i32;
    gtk_widget_get_scale_factor(widget:Ptr) -> i32;
    gtk_widget_get_width(widget:Ptr) -> i32;
    gtk_widget_get_height(widget:Ptr) -> i32;
    gtk_native_get_surface(native:Ptr) -> Ptr;
    gdk_surface_get_scale(surface:Ptr) -> f64;
    gdk_toplevel_get_state(surface:Ptr) -> u32;
    gtk_widget_get_mapped(widget:Ptr) -> i32;
    gtk_widget_get_visible(widget:Ptr) -> i32;
    gtk_widget_get_display(widget:Ptr) -> Ptr;
    gtk_widget_insert_action_group(widget:Ptr,name:*const c_char,group:Ptr);
    gtk_widget_add_tick_callback(widget:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr)->i32,data:Ptr,free:Ptr) -> u32;
    gtk_widget_get_clipboard(widget:Ptr) -> Ptr;
    gdk_clipboard_set_text(clipboard:Ptr,s:*const c_char);
    gdk_clipboard_set_content(clipboard:Ptr,provider:Ptr) -> i32;
    gdk_content_provider_new_for_bytes(mime:*const c_char,bytes:Ptr) -> Ptr;
    gdk_content_provider_new_for_value(value:*const Value) -> Ptr;
    gdk_content_provider_new_union(providers:*mut Ptr,count:usize) -> Ptr;
    g_value_init(value:*mut Value,kind:usize) -> Ptr;
    g_value_set_string(value:*mut Value,s:*const c_char);
    g_value_unset(value:*mut Value);
    g_bytes_new(data:*const u8,size:usize) -> Ptr;
    g_bytes_unref(bytes:Ptr);
    gdk_clipboard_get_formats(clipboard:Ptr) -> Ptr;
    gdk_content_formats_get_mime_types(formats:Ptr,count:*mut usize) -> *const *const c_char;
    gdk_clipboard_read_text_async(clipboard:Ptr,cancel:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr),data:Ptr);
    gdk_clipboard_read_text_finish(clipboard:Ptr,result:Ptr,error:Ptr) -> *mut c_char;
    gdk_clipboard_read_texture_async(clipboard:Ptr,cancel:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr),data:Ptr);
    gdk_clipboard_read_texture_finish(clipboard:Ptr,result:Ptr,error:Ptr) -> Ptr;
    gdk_clipboard_read_async(clipboard:Ptr,kinds:*const *const c_char,priority:i32,cancel:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr),data:Ptr);
    gdk_clipboard_read_finish(clipboard:Ptr,result:Ptr,kind:*mut *const c_char,error:Ptr) -> Ptr;
    g_memory_output_stream_new_resizable() -> Ptr;
    g_memory_output_stream_steal_as_bytes(stream:Ptr) -> Ptr;
    g_output_stream_splice_async(to:Ptr,from:Ptr,flags:u32,priority:i32,cancel:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr),data:Ptr);
    g_output_stream_splice_finish(to:Ptr,result:Ptr,error:Ptr) -> isize;
    g_bytes_get_data(bytes:Ptr,size:*mut usize) -> *const u8;
    gdk_texture_save_to_png(texture:Ptr,filename:*const c_char) -> i32;
    gtk_gl_area_new() -> Ptr;
    gtk_gl_area_set_auto_render(area:Ptr,enabled:i32);
    gtk_gl_area_set_allowed_apis(area:Ptr,apis:u32);
    gtk_gl_area_set_required_version(area:Ptr,major:i32,minor:i32);
    gtk_gl_area_queue_render(area:Ptr);
    gtk_overlay_new() -> Ptr;
    gtk_overlay_set_child(overlay:Ptr,child:Ptr);
    gtk_settings_get_default() -> Ptr;
    gtk_popover_popup(popover:Ptr);
    gtk_popover_popdown(popover:Ptr);
    gtk_popover_set_has_arrow(popover:Ptr,has_arrow:i32);
    gtk_popover_set_pointing_to(popover:Ptr,rect:*const [i32;4]);
    gtk_popover_menu_new_from_model_full(model:Ptr,flags:u32) -> Ptr;
    gtk_popover_menu_set_menu_model(popover:Ptr,model:Ptr);
    gtk_widget_set_parent(widget:Ptr,parent:Ptr);
    gtk_widget_unparent(widget:Ptr);
    g_menu_new() -> Ptr;
    g_menu_append_item(menu:Ptr,item:Ptr);
    g_menu_append_section(menu:Ptr,label:*const c_char,section:Ptr);
    g_menu_append_submenu(menu:Ptr,label:*const c_char,submenu:Ptr);
    g_menu_item_new(label:*const c_char,detailed_action:*const c_char) -> Ptr;
    g_menu_item_set_attribute_value(item:Ptr,attribute:*const c_char,value:Ptr);
    g_simple_action_group_new() -> Ptr;
    g_simple_action_new(name:*const c_char,parameter_type:Ptr) -> Ptr;
    g_simple_action_new_stateful(name:*const c_char,parameter_type:Ptr,state:Ptr) -> Ptr;
    g_action_map_add_action(map:Ptr,action:Ptr);
    g_variant_new_string(s:*const c_char) -> Ptr;
    g_variant_new_boolean(b:i32) -> Ptr;
    g_object_unref(o:Ptr);
    g_signal_connect_data(object:Ptr,signal:*const c_char,fnptr:*const (),data:Ptr,notify:Ptr,flags:u32) -> u64;
    g_main_loop_new(context:Ptr,running:i32) -> Ptr;
    g_main_loop_run(main:Ptr);
    g_main_loop_quit(main:Ptr);
    g_main_loop_unref(main:Ptr);
    g_idle_add_full(priority:i32,callback:Source,data:Ptr,destroy:Ptr) -> u32;
    g_timeout_add(ms:u32,callback:Source,data:Ptr) -> u32;
    g_free(p:Ptr);
    g_set_prgname(name:*const c_char);
    g_set_application_name(name:*const c_char);
);

pub trait Handler {
    fn event(&mut self, view: View, event: Event);
}

#[derive(Debug, Clone, Copy)]
pub struct App(Ptr);
#[derive(Debug)]
pub struct Window(View);
/// A window by its number, which it gets as it opens and none gets again.
/// Once it is closed, what is asked of it does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View(u32, std::marker::PhantomData<Rc<()>>);

/// Wakes the window of the number, whichever thread it is on, and those it
/// handed its wakes to since this was made ([`View::hand_wakes`]).
#[derive(Debug, Clone, Default)]
pub struct Waker {
    window: u32,
    /// To how many the window had handed them by then.
    since: usize,
    asked: Arc<Oldest>,
}

/// Which of a window's wakers asked for the wake on its way: the first made
/// of them, by its `since`. `NOBODY` while none is. And the later ones.
#[derive(Debug)]
struct Oldest(AtomicUsize, due::Later);
const NOBODY: usize = usize::MAX;

impl Default for Oldest {
    fn default() -> Oldest {
        Oldest(AtomicUsize::new(NOBODY), due::Later::default())
    }
}

thread_local! {
    /// The open windows by their numbers, in the order they opened.
    static OPEN: RefCell<Vec<(u32, Rc<State>)>> = const { RefCell::new(Vec::new()) };
    /// The window at hand: the one that hears an event, or was asked for
    /// something. None is 0.
    static HERE: Cell<u32> = const { Cell::new(0) };
    /// The number given last.
    static GIVEN: Cell<u32> = const { Cell::new(0) };
    /// Which window handed its wakes on, and what is woken with it since, in
    /// the order it did.
    static HANDED: RefCell<Vec<(u32, Waker)>> = const { RefCell::new(Vec::new()) };
    /// The main loop has begun.
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    static DARK: Cell<Option<bool>> = const { Cell::new(None) };
    /// The look the window's Theme fixes, over the application's.
    static WINDOW_DARK: Cell<Option<bool>> = const { Cell::new(None) };
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    static VERSION: Cell<&'static str> = const { Cell::new("") };
}

struct State {
    native: Ptr,
    area: Ptr,
    overlay: Ptr,
    /// The primary menu, under the button Moonship draws for it at the
    /// strip's start: where that is, in points of the window.
    main_popover: Cell<Ptr>,
    menu_at: Cell<[i32; 4]>,
    menu_model: Cell<Ptr>,
    action_group: Cell<Ptr>,
    /// What the primary menu says changed since it was made.
    menu_dirty: Cell<bool>,
    browser_commands: Cell<bool>,
    update_command: Cell<bool>,
    im: Cell<Ptr>,
    popover: Cell<Ptr>,
    handler: RefCell<Box<dyn Handler>>,
    /// What the window is still to be told, each with whether it comes of a
    /// key that is held down and repeats.
    queue: RefCell<VecDeque<(Event, bool)>>,
    wake: Waker,
    size: Cell<(usize, usize, f64)>,
    device: Device,
    texture: RefCell<Option<Rc<Texture>>>,
    frame: Cell<bool>,
    title: RefCell<String>,
    badge: RefCell<String>,
    option: Cell<OptionKey>,
    /// Every key is the window's, and none the menus': while a shortcut is
    /// being recorded.
    every_key: Cell<bool>,
    /// The command being told comes of a key that is held down and repeats.
    repeats: Cell<bool>,
    layout: RefCell<Option<String>>,
    cursor: Cell<[usize; 4]>,
    marked: RefCell<String>,
    typed: RefCell<Option<String>>,
    composed: Cell<bool>,
    im_sequence: Cell<bool>,
    sides: Cell<usize>,
    fullscreen: Cell<bool>,
    minimized: Cell<bool>,
    clipboard: RefCell<Option<String>>,
    /// The HTML beside that.
    clipboard_html: RefCell<Option<String>>,
    /// The picture on it in place of words, a PNG.
    clipboard_picture: RefCell<Option<Vec<u8>>>,
    clipboard_waits: Cell<bool>,
    /// The questions the clipboard has not answered yet.
    asked: RefCell<Vec<usize>>,
    /// The words of a paste whose HTML is on its way, by its ticket; and that
    /// HTML while the window is told of the paste.
    waits_for_html: RefCell<Option<(usize, String)>>,
    pasted_html: RefCell<Option<String>>,
    // Zero means idle. A late reply can only finish its own paste.
    pasting: Cell<usize>,
    opening_paste: Cell<bool>,
    after_paste: RefCell<VecDeque<Held>>,
    menus: RefCell<Vec<(&'static str, &'static [MenuItem])>>,
    dock: Cell<&'static [MenuItem]>,
    /// The commands the window says are ticked, and those it calls otherwise
    /// than its menus were made to, whichever menus it has.
    checked: RefCell<HashSet<isize>>,
    hidden: RefCell<HashSet<isize>>,
    titles: RefCell<HashMap<isize, String>>,
    tip: Tip,
    pointer: Cell<(f64, f64)>,
    /// How far apart two fingers were last, to how they began.
    apart: Cell<f64>,
    /// Fingers are on the trackpad and scroll.
    scrolls: Cell<bool>,
    pressed: Cell<input::Buttons>,
    /// The press, or the button let go of, that GTK hands round now is told.
    told: Cell<bool>,
    /// The keys that are down, by the numbers the keyboard has for them.
    down: RefCell<HashSet<u32>>,
    /// What its size is remembered under, if it is.
    saved_frame: RefCell<Option<String>>,
    visible: Cell<bool>,
    dragging: Cell<Ptr>,
    drag_clicks: Cell<usize>,
    /// A press handed to the compositor to move the window.
    moving: Cell<bool>,
    /// The window it was shown behind, and when, where the desktop may have
    /// given it the keys all the same.
    behind: Cell<Option<(View, Instant)>>,
    reader: reader::Reader,
}

/// Has a window at hand for as long as this is held, and after it the one
/// that was before. All that comes from GTK or from the App begins with it:
/// one window can be told something in the middle of another's event.
struct Here(u32);

impl Here {
    fn enter(window: u32) -> Self {
        Self(HERE.replace(window))
    }
    /// The window a signal or a source of GTK's was asked for, unless it is
    /// closed by now.
    fn of(data: Ptr) -> Option<Self> {
        Self::find(|window, _| window as usize == data as usize)
    }
    /// The first window that is meant.
    fn find(meant: impl Fn(u32, &State) -> bool) -> Option<Self> {
        let found = OPEN.with_borrow(|open| open.iter().find(|(window, s)| meant(*window, s)).map(|(window, _)| *window));
        found.map(Self::enter)
    }
    /// The window opened first of those open: it has what the App has once.
    fn first() -> Option<Self> {
        Self::find(|_, _| true)
    }
    /// The window at hand, for GTK to hand back to [`Here::of`].
    fn data() -> Ptr {
        HERE.get() as usize as Ptr
    }
}

impl Drop for Here {
    fn drop(&mut self) {
        HERE.set(self.0);
    }
}

fn here() -> View {
    View(HERE.get(), std::marker::PhantomData)
}
fn current() -> Option<Rc<State>> {
    let here = HERE.get();
    OPEN.with_borrow(|open| open.iter().find(|(window, _)| *window == here).map(|(_, s)| s.clone()))
}
fn state() -> Rc<State> {
    current().expect("Moonship window is open")
}
/// Every window that is open now, in the order they opened.
fn windows() -> Vec<View> {
    OPEN.with_borrow(|open| open.iter().map(|(window, _)| View(*window, std::marker::PhantomData)).collect())
}
/// Tells every window that things look different now.
fn looks_changed() {
    for view in windows() {
        view.at(|_| emit(Event::Appearance));
    }
}

fn emit(event: Event) {
    let Some(s) = current() else { return };
    if s.pasting.get() != 0
        && matches!(
            event,
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Command(_)
        )
    {
        s.after_paste.borrow_mut().push_back(Held::Event(event));
        return;
    }
    s.queue.borrow_mut().push_back((event, s.repeats.get()));
    let Ok(mut handler) = s.handler.try_borrow_mut() else {
        return;
    };
    // Native calls made inside an event can deliver another synchronously.
    loop {
        let Some((event, repeats)) = s.queue.borrow_mut().pop_front() else {
            break;
        };
        s.repeats.set(repeats);
        handler.event(here(), event);
        s.repeats.set(false);
        // The event may have closed the window: what waits is no one's.
        if current().is_none() {
            break;
        }
    }
}

extern "C" fn woken(waker: Ptr) -> i32 {
    // SAFETY: the one `wake` gave, which comes back once.
    let mut waker = unsafe { Box::from_raw(waker.cast::<Waker>()) };
    waker.since = waker.asked.0.swap(NOBODY, Ordering::AcqRel);
    waker.arrive();
    0
}
extern "C" fn woken_later(waker: Ptr) -> i32 {
    // SAFETY: the one `wake_after` gave, which comes back once.
    let (waker, at) = *unsafe { Box::from_raw(waker.cast::<(Waker, Instant)>()) };
    waker.asked.1.came(waker.since, at);
    waker.arrive();
    0
}

impl Waker {
    pub fn wake(&self) {
        if self.asked.0.fetch_min(self.since, Ordering::AcqRel) == NOBODY {
            unsafe {
                g_idle_add_full(0, woken, self.sent(), ptr::null_mut());
            }
        }
    }
    pub fn wake_after(&self, delay: Duration) {
        let Some((delay, at)) = self.asked.1.asks(self.since, delay, Instant::now()) else { return };
        let delay = delay.as_micros().div_ceil(1000).clamp(1, u32::MAX as u128) as u32;
        unsafe {
            g_timeout_add(delay, woken_later, Box::into_raw(Box::new((self.clone(), at))).cast());
        }
    }
    /// For GLib to hand back to `woken`.
    fn sent(&self) -> Ptr {
        Box::into_raw(Box::new(self.clone())).cast()
    }
    /// The window hears it while it is open, and so does each other one it
    /// is for: once, however many windows it went through.
    fn arrive(&self) {
        if let Some(_here) = Here::of(self.window as usize as Ptr) {
            emit(Event::Wake);
        }
        // Should one close before it comes there, it goes on as any other.
        self.goes_on_in().into_iter().for_each(|to| to.waker().wake());
    }
    /// The other open windows it is for: those this one handed its wakes to
    /// since, and those they handed them on to later than they got them. So
    /// one that was handed back goes in no circle.
    fn goes_on_in(&self) -> Vec<View> {
        let mut all = vec![self.clone()];
        HANDED.with_borrow(|handed| {
            let mut at = 0;
            while let Some(Waker { window, since, .. }) = all.get(at).cloned() {
                for (_, to) in handed.iter().filter(|(of, _)| *of == window).skip(since) {
                    if !all.iter().any(|known| known.window == to.window && known.since <= to.since) {
                        all.push(to.clone());
                    }
                }
                at += 1;
            }
        });
        windows().into_iter().filter(|view| view.0 != self.window && all.iter().any(|to| to.window == view.0)).collect()
    }
}

/// Has a signal of the window at hand call back with that window.
unsafe fn connect(object: Ptr, signal: &CStr, callback: *const ()) {
    // SAFETY: each callback below matches its signal's C declaration.
    unsafe {
        g_signal_connect_data(object, signal.as_ptr(), callback, Here::data(), ptr::null_mut(), 0);
    }
}

extern "C" fn close(_: Ptr, window: Ptr) -> i32 {
    let Some(_here) = Here::of(window) else { return 1 };
    emit(Event::Close);
    1
}
extern "C" fn active(win: Ptr, _: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let focused = unsafe { gtk_window_is_active(win) } != 0;
    input::focus(focused);
    emit(Event::Focus(focused));
    // Later than this it was a person who gave them to it.
    if focused
        && let Some((front, shown)) = Here::of(window).and_then(|_here| state().behind.take())
        && shown.elapsed() < Duration::from_secs(1)
    {
        front.bring_forward();
    }
}
extern "C" fn fullscreen(win: Ptr, _: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let full = unsafe { gtk_window_is_fullscreen(win) } != 0;
    state().fullscreen.set(full);
    menus::sync_fullscreen();
    emit(Event::FullScreen(full));
}
/// The strip draws maximize or restore as the window is.
extern "C" fn maximized(_: Ptr, _: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    here().tell_size();
    here().request_frame();
}
extern "C" fn mapped(area: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let s = state();
    let shown = unsafe { gtk_widget_get_mapped(area) } != 0;
    s.visible.set(shown);
    s.frame.set(false);
    emit(Event::Visible(shown));
    if shown {
        here().request_frame();
    }
}
// GtkGLArea can allocate an integer-scaled framebuffer for a fractional
// display. Match the browser, pointer and IME to the actual surface. The
// final blit already spans GTK's entire GL viewport.
fn fit_surface() {
    let Some(s) = current() else { return };
    // SAFETY: the window owns the area and, while realized, its surface.
    unsafe {
        let surface = gtk_native_get_surface(s.native);
        let (w, h) = (gtk_widget_get_width(s.area), gtk_widget_get_height(s.area));
        if !surface.is_null() && w > 0 && h > 0 {
            let scale = gdk_surface_get_scale(surface);
            let pixels = |n: i32| (f64::from(n) * scale).round() as usize;
            here().resize(pixels(w), pixels(h), scale);
        }
    }
}
extern "C" fn resize(_: Ptr, _: i32, _: i32, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    fit_surface();
}
extern "C" fn scale_changed(_: Ptr, _: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    fit_surface();
}
extern "C" fn realized(native: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    // Moving between two fractional scales need not change the GL size.
    // SAFETY: the newly realized GtkWindow owns this GdkSurface.
    unsafe {
        let surface = gtk_native_get_surface(native);
        if !surface.is_null() {
            connect(surface, c"notify::scale", scale_changed as *const ());
            connect(surface, c"notify::state", state_changed as *const ());
        }
    }
}
/// Minimized, or not any more, as X11's window managers say it of a window:
/// Wayland has no word for it.
extern "C" fn state_changed(surface: Ptr, _: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    // GDK_TOPLEVEL_STATE_MINIMIZED.
    let minimized = unsafe { gdk_toplevel_get_state(surface) } & 1 != 0;
    if state().minimized.replace(minimized) != minimized {
        emit(Event::Visible(here().on_screen()));
    }
}
extern "C" fn frame(window: Ptr) -> i32 {
    let Some(_here) = Here::of(window) else { return 0 };
    if state().frame.replace(false) {
        emit(Event::Frame);
    }
    0
}
extern "C" fn tick(_: Ptr, _: Ptr, window: Ptr) -> i32 {
    frame(window)
}
extern "C" fn render(_: Ptr, _: Ptr, window: Ptr) -> i32 {
    let Some(_here) = Here::of(window) else { return 1 };
    if let Some(t) = state().texture.borrow().as_ref() {
        t.present();
    }
    1
}
/// The pages lie over the window whose overlay the host was given. What is
/// told of a key typed in one has the number of that key over its first eight
/// bits (`PageNews` in browser/linux/page.h).
pub(super) extern "C" fn browser_event(overlay: Ptr, id: u32, action: u32) {
    const COMMAND: u32 = 13;
    const RELEASED: u32 = 14;
    let Some(_here) = Here::find(|_, s| s.overlay == overlay) else { return };
    match action & 0xff {
        COMMAND => input::command(id as isize, action >> 8),
        RELEASED => input::released(action >> 8),
        _ => emit(Event::Browser { id, action }),
    }
}

/// The version of this computer's GTK, 4.MINOR, if it has one. Asking begins
/// nothing of it.
pub fn gtk() -> Option<u32> {
    // SAFETY: the GTK 4 version query needs no display or initialized state.
    (handle(c"libgtk-4.so.1") != 0).then(|| unsafe { gtk_get_minor_version() })
}

/// The number that the About window says, told on the main thread. A Mac's is
/// in the bundle.
pub fn set_version(number: &'static str) {
    VERSION.set(number);
}

/// What `App::new` fails with where no screen is reached.
pub const NO_SCREEN: &str = "cannot open Wayland or X11 display";

impl App {
    pub fn new(policy: Policy) -> Result<Self, String> {
        if gtk().is_none_or(|minor| minor < 14) {
            return Err("install GTK 4.14 or later".into());
        }
        // SAFETY: App startup happens once, on the main thread.
        unsafe {
            g_set_prgname(c"moonship".as_ptr());
            g_set_application_name(c"Moonship".as_ptr());
            if gtk_init_check() == 0 {
                return Err(NO_SCREEN.into());
            }
            input::unscale_type();
            HIDDEN.set(policy == Policy::Prohibited);
            Ok(App(g_main_loop_new(ptr::null_mut(), 0)))
        }
    }
    pub fn run(&self) {
        RUNNING.set(true);
        for view in windows() {
            view.tell_size();
        }
        unsafe {
            g_main_loop_run(self.0);
            if let Some(_here) = Here::first() {
                super::browser::quit(state().overlay);
            }
            g_main_loop_unref(self.0);
        }
    }
    pub fn terminate(&self) {
        // The first browser tab can enter Chromium's GLib loop inside
        // ours. Ask it to return before leaving the outer GTK loop.
        if let Some(_here) = Here::first() {
            let _ = super::browser::call(state().overlay, "stop-loop");
        }
        unsafe {
            g_main_loop_quit(self.0);
        }
    }
    pub fn dark(&self) -> Result<bool, String> {
        Ok(DARK.get().unwrap_or_else(|| {
            std::env::var("GTK_THEME").is_ok_and(|s| s.to_lowercase().contains("dark")) || input::dark()
        }))
    }
    pub fn set_appearance(&self, dark: Option<bool>) -> Result<(), String> {
        DARK.set(dark);
        if !windows().is_empty() {
            input::appearance(WINDOW_DARK.get().or(dark));
            looks_changed();
        }
        Ok(())
    }
    /// The badge is told in the title of the first window.
    pub fn set_badge(&self, label: Option<&str>) -> Result<(), String> {
        if let Some(_here) = Here::first() {
            state().badge.replace(label.unwrap_or_default().into());
            update_title();
        }
        Ok(())
    }
}

impl Window {
    pub fn new(
        title: &str,
        size: (f64, f64),
        device: &Device,
        control: bool,
        _: bool,
        handler: Box<dyn Handler>,
    ) -> Result<Self, String> {
        let null = ptr::null_mut();
        GIVEN.set(GIVEN.get() + 1);
        let view = View(GIVEN.get(), std::marker::PhantomData);
        let _here = Here::enter(view.0);
        // SAFETY: GTK owns each child through its parent. Window::drop
        // destroys the parent.
        unsafe {
            let native = gtk_window_new();
            // A dialog over it holds no other window.
            let group = gtk_window_group_new();
            gtk_window_group_add_window(group, native);
            g_object_unref(group);
            // No title bar of GTK's: Moonship's strip is the window's top, as
            // on the Mac, with the primary menu's button and the window's own
            // buttons drawn in it. A title bar that is never shown keeps the
            // decorations the client's: GTK's shadow, round corners and edges
            // that resize, and no second bar from a desktop that draws frames
            // itself (KDE's server decorations), as libadwaita's windows do.
            let titlebar = gtk_box_new(0, 0);
            gtk_widget_set_visible(titlebar, 0);
            gtk_window_set_titlebar(native, titlebar);
            let area = gtk_gl_area_new();
            let overlay = gtk_overlay_new();
            gtk_gl_area_set_allowed_apis(area, 1);
            gtk_gl_area_set_required_version(area, 3, 3);
            gtk_gl_area_set_auto_render(area, 0);
            gtk_widget_set_focusable(area, 1);
            gtk_overlay_set_child(overlay, area);
            gtk_window_set_child(native, overlay);
            gtk_window_set_default_size(native, size.0 as i32, size.1 as i32);
            gtk_window_set_title(native, name(title).as_ptr());
            let scale = if control {
                2.
            } else {
                gtk_widget_get_scale_factor(area).max(1) as f64
            };
            let s = Rc::new(State {
                native,
                area,
                overlay,
                main_popover: Cell::new(null),
                menu_at: Cell::new([8, 8, 28, 26]),
                menu_model: Cell::new(null),
                action_group: Cell::new(null),
                menu_dirty: Cell::new(false),
                browser_commands: Cell::new(browser::available()),
                update_command: Cell::new(true),
                im: Cell::new(null),
                popover: Cell::new(null),
                size: Cell::new(((size.0 * scale) as usize, (size.1 * scale) as usize, scale)),
                handler: RefCell::new(handler),
                device: device.clone(),
                title: RefCell::new(title.into()),
                queue: RefCell::default(),
                wake: Waker { window: view.0, ..Waker::default() },
                texture: RefCell::default(),
                frame: Cell::new(false),
                option: Cell::default(),
                every_key: Cell::new(false),
                repeats: Cell::new(false),
                layout: RefCell::new(None),
                cursor: Cell::default(),
                marked: RefCell::default(),
                typed: RefCell::default(),
                composed: Cell::new(false),
                im_sequence: Cell::new(false),
                sides: Cell::new(0),
                fullscreen: Cell::new(false),
                minimized: Cell::new(false),
                clipboard: RefCell::default(),
                clipboard_html: RefCell::default(),
                clipboard_picture: RefCell::default(),
                clipboard_waits: Cell::default(),
                waits_for_html: RefCell::default(),
                pasted_html: RefCell::default(),
                asked: RefCell::default(),
                pasting: Cell::default(),
                opening_paste: Cell::default(),
                after_paste: RefCell::default(),
                menus: RefCell::default(),
                dock: Cell::new(&[]),
                checked: RefCell::default(),
                hidden: RefCell::default(),
                titles: RefCell::default(),
                tip: Tip::default(),
                pointer: Cell::default(),
                apart: Cell::new(1.),
                scrolls: Cell::new(false),
                pressed: Cell::default(),
                told: Cell::new(false),
                down: RefCell::default(),
                badge: RefCell::default(),
                saved_frame: RefCell::default(),
                visible: Cell::default(),
                dragging: Cell::new(null),
                drag_clicks: Cell::new(0),
                moving: Cell::new(false),
                behind: Cell::default(),
                reader: reader::Reader::default(),
            });
            OPEN.with_borrow_mut(|open| open.push((view.0, s.clone())));
            connect(native, c"close-request", close as *const ());
            connect(native, c"realize", realized as *const ());
            connect(native, c"notify::is-active", active as *const ());
            connect(native, c"notify::fullscreened", fullscreen as *const ());
            connect(native, c"notify::maximized", maximized as *const ());
            connect(area, c"map", mapped as *const ());
            connect(area, c"unmap", mapped as *const ());
            connect(area, c"resize", resize as *const ());
            connect(area, c"render", render as *const ());
            input::install(&s);
        }
        // The one before the main loop is told its size as that begins.
        if RUNNING.get() {
            view.tell_size();
        }
        Ok(Self(view))
    }
    pub fn view(&self) -> View {
        self.0
    }
    pub fn show(&self) {
        self.0.show();
    }
    pub fn set_appearance(&self, dark: Option<bool>) -> Result<(), String> {
        self.0.set_window_appearance(dark)
    }
    /// Opens the window as large as the one of this name was left, and
    /// keeps its size under the name as it closes: whether it was kept. The
    /// App's own window is `Moonship`; any other name is letters and digits.
    pub fn remember_frame(&self, name: &str) -> Result<bool, String> {
        let [width, height] = frame_keys(name);
        let kept = remembered_number(&width).zip(remembered_number(&height));
        if let Some((w, h)) = kept {
            self.0.set_size(w.clamp(320., 16384.), h.clamp(200., 16384.));
        }
        self.0.at(|s| s.saved_frame.replace(Some(name.into())));
        Ok(kept.is_some())
    }
    /// The desktop places its windows itself.
    pub fn stand_beside(&self, _: View) {}
}

/// What the width and the height of the window of a name are kept under:
/// those of the App's own as they were before there could be another.
fn frame_keys(name: &str) -> [String; 2] {
    let name = if name == "Moonship" { "" } else { name };
    ["Width", "Height"].map(|side| format!("{name}{side}"))
}

impl Drop for Window {
    /// Closes the window. Its handler is told of nothing any longer, not of
    /// this either. In the middle of its own event GTK goes on with the
    /// window after that, or its input method does: it goes once they are
    /// through, and at once where nothing of it is at work.
    fn drop(&mut self) {
        let Some((_here, s)) = self.0.enter() else { return };
        // The pages of the browser are the other windows' from now on.
        let _ = super::browser::call(s.overlay, "unbind");
        if let Some(name) = s.saved_frame.borrow().as_deref()
            && unsafe { gtk_window_is_fullscreen(s.native) } == 0
        {
            let (w, h, scale) = s.size.get();
            let [width, height] = frame_keys(name);
            remember_number(&width, Some(w as f64 / scale));
            remember_number(&height, Some(h as f64 / scale));
        }
        OPEN.with_borrow_mut(|open| open.retain(|(window, _)| *window != self.0.0));
        let at_work = s.handler.try_borrow_mut().is_err();
        let s = Rc::into_raw(s).cast_mut().cast();
        if at_work {
            unsafe { g_idle_add_full(-100, destroy, s, ptr::null_mut()) };
        } else {
            destroy(s);
        }
    }
}

/// Takes down what GTK has of a window that closed, and its handler.
extern "C" fn destroy(s: Ptr) -> i32 {
    // SAFETY: the window's state as it was handed over, for this one call.
    unsafe {
        let s = Rc::from_raw(s.cast::<State>());
        input::uninstall(&s);
        menus::uninstall(&s);
        gtk_window_destroy(s.native);
        g_idle_add_full(300, give_back, ptr::null_mut(), ptr::null_mut());
    }
    0
}

/// Gives back to the system what a window that closed had in memory, once
/// there is nothing else to do. The C library keeps what is freed, and where
/// the processor draws for GTK, a window's pictures are in there as well:
/// some fifty megabytes for one of 1000 by 700 points at twice the pixels.
extern "C" fn give_back(_: Ptr) -> i32 {
    // The static program for other computers has no such call, and opens no
    // window.
    #[cfg(target_env = "gnu")]
    // SAFETY: it takes a number, and touches nothing that is in use.
    unsafe {
        super::malloc_trim(0);
    }
    0
}

#[derive(Debug)]
pub struct Drawable(Rc<Texture>, View);
impl Drawable {
    pub fn texture(&self) -> &Texture {
        &self.0
    }
    pub fn copy(&self, _: &Frame) -> Result<(Buffer, usize, usize), String> {
        Ok((self.0.copy(), self.0.width, self.0.height))
    }
    pub fn present(&self, _: &Frame) {
        self.1.at(|s| {
            if s.visible.get() {
                unsafe {
                    gtk_gl_area_queue_render(s.area);
                }
            }
        });
    }
}

fn update_title() {
    let s = state();
    let badge = s.badge.borrow();
    let title = s.title.borrow();
    let shown = if badge.is_empty() {
        title.clone()
    } else {
        format!("({badge}) {title}")
    };
    unsafe {
        gtk_window_set_title(s.native, name(&shown).as_ptr());
    }
}

/// What is answered for a window that is closed by now.
fn closed<T>() -> Result<T, String> {
    Err("the window is closed".into())
}

impl View {
    /// This window at hand, and its state, unless it is closed by now.
    fn enter(self) -> Option<(Here, Rc<State>)> {
        let here = Here::enter(self.0);
        Some((here, current()?))
    }
    /// Does something at this window, unless it is closed by now.
    fn at<T>(self, act: impl FnOnce(&State) -> T) -> Option<T> {
        let (_here, s) = self.enter()?;
        Some(act(&s))
    }
    /// The window itself, for what GTK is asked of it.
    pub(super) fn native(self) -> Option<Ptr> {
        self.at(|s| s.native)
    }
    pub fn browser(self, action: &str) -> Result<String, String> {
        self.at(|s| super::browser::call(s.overlay, action)).unwrap_or_else(closed)
    }
    pub fn request_frame(self) {
        let Some((_here, s)) = self.enter() else { return };
        if s.frame.replace(true) {
            return;
        }
        unsafe {
            if s.visible.get() {
                gtk_widget_add_tick_callback(s.area, tick, Here::data(), ptr::null_mut());
            } else if HIDDEN.get() {
                g_idle_add_full(100, frame, Here::data(), ptr::null_mut());
            } else {
                s.frame.set(false);
            }
        }
    }
    pub fn next_drawable(self) -> Option<Drawable> {
        let (_here, s) = self.enter()?;
        let (w, h, _) = s.size.get();
        let mut texture = s.texture.borrow_mut();
        if texture.as_ref().is_none_or(|t| (t.width, t.height) != (w, h)) {
            *texture = Some(Rc::new(s.device.texture(PixelFormat::Bgra8, w, h, true).ok()?));
        }
        texture.clone().map(|texture| Drawable(texture, self))
    }
    pub fn waker(self) -> Waker {
        let since = HANDED.with_borrow(|handed| handed.iter().filter(|(window, _)| *window == self.0).count());
        self.at(|s| Waker { since, ..s.wake.clone() }).unwrap_or_default()
    }
    /// As [`View::waker`], for what stays with this window whatever goes on
    /// in another.
    pub fn own_waker(self) -> Waker {
        Waker { since: NOBODY - 1, ..self.waker() }
    }
    /// What was begun for this window until now goes on in the other: from
    /// here on it wakes that one too, and that one alone once this closed.
    pub fn hand_wakes(self, to: View) {
        let with = to.waker();
        if self != to {
            self.at(|_| HANDED.with_borrow_mut(|handed| handed.push((self.0, with))));
        }
    }
    pub fn size(self) -> (usize, usize, f64) {
        self.at(|s| s.size.get()).unwrap_or((0, 0, 1.))
    }
    fn tell_size(self) {
        let (width, height, scale) = self.size();
        self.at(|_| emit(Event::Resized { width, height, scale }));
    }
    fn resize(self, width: usize, height: usize, scale: f64) {
        let next = (width, height, scale);
        if self.at(|s| s.size.replace(next)).is_some_and(|size| size != next) {
            self.tell_size();
        }
    }
    pub fn set_size(self, w: f64, h: f64) {
        self.at(|s| unsafe { gtk_window_set_default_size(s.native, w as i32, h as i32) });
        let scale = self.size().2;
        self.resize((w * scale) as usize, (h * scale) as usize, scale);
    }
    pub fn set_text_cursor(self, x: usize, y: usize, w: usize, h: usize) {
        let rect = [x, y, w, h];
        self.at(|s| {
            if s.cursor.replace(rect) != rect {
                input::cursor(rect);
            }
        });
    }
    pub fn text_cursor(self) -> [usize; 4] {
        self.at(|s| s.cursor.get()).unwrap_or_default()
    }
    pub fn set_window_title(self, title: &str) {
        self.at(|s| {
            s.title.replace(title.into());
            update_title();
        });
    }
    pub fn window_title(self) -> String {
        self.at(|s| s.title.borrow().clone()).unwrap_or_default()
    }
    /// The tip of what the pointer is on. Moonship draws its own tips, in
    /// its look: the view keeps the words and wakes the window when they
    /// have been held long enough to be shown.
    pub fn tool_tip(self, tip: Option<&str>) {
        self.at(|s| {
            if let Some(after) = s.tip.hold(tip) {
                self.own_waker().wake_after(after);
            }
        });
    }
    /// Other words for the tip of what the pointer is on still: one that
    /// shows goes on with them.
    pub fn tip_says(self, text: &str) {
        self.at(|s| {
            if s.tip.say(text) {
                self.own_waker().wake();
            }
        });
    }

    /// The tip of what the pointer is on in this window, held long enough to
    /// be shown, unless a press put it away: Moonship draws it.
    pub fn held_tip(&self) -> Option<String> {
        self.at(|s| s.tip.held())?
    }

    /// Puts the tip away until the pointer is on something else, as a
    /// press does: whether one showed.
    pub fn put_tip_away(self) -> bool {
        self.at(|s| s.tip.put_away()).unwrap_or_default()
    }
    pub fn on_screen(self) -> bool {
        self.at(|s| s.visible.get() && !s.minimized.get()).unwrap_or_default()
    }
    /// Whether the window is minimized, as far as the desktop says so.
    pub fn minimized(self) -> bool {
        self.at(|s| s.minimized.get()).unwrap_or_default()
    }
    /// The header bar and the menus take the Theme's side, light or dark, or
    /// the application's when it fixes one, or else the desktop's own. GTK
    /// has one look for all its windows.
    pub fn set_window_appearance(self, dark: Option<bool>) -> Result<(), String> {
        self.at(|_| {
            WINDOW_DARK.set(dark);
            input::appearance(dark.or(DARK.get()));
        });
        Ok(())
    }
    pub fn bring_forward(self) {
        self.at(|s| {
            s.behind.set(None);
            unsafe { gtk_window_present(s.native) }
        });
    }
    /// Shows the window in front, with the keys in what it draws.
    pub fn show(self) {
        self.bring_forward();
        self.at(|s| unsafe { gtk_widget_grab_focus(s.area) });
    }
    /// Shows the window behind that of `front`, which keeps the keys: as one
    /// comes back that nobody asked for just now. An X11 desktop goes by
    /// when a person last did something in it, which is never. Wayland has
    /// no word for that, and its desktops give the keys to what is new: it
    /// gives them back.
    pub fn show_behind(self, front: View) {
        self.at(|s| unsafe {
            gtk_widget_realize(s.native);
            if !input::nobody_asked(gtk_native_get_surface(s.native)) {
                s.behind.set(Some((front, Instant::now())));
            }
            gtk_widget_set_visible(s.native, 1);
        });
        self.at(|s| unsafe { gtk_widget_grab_focus(s.area) });
    }
    /// Takes the window off the screen and closes nothing: it hears that
    /// none of it shows any more, and is there again as it was once it is
    /// brought forward.
    pub fn put_away(self) {
        self.at(|s| unsafe { gtk_widget_set_visible(s.native, 0) });
    }
    /// Has the window hear at once what it is woken for: another one is to
    /// know what it does about that before it goes on. In the middle of an
    /// event of its own it hears it after that.
    pub fn hear(self) {
        self.at(|_| emit(Event::Wake));
    }
    pub fn move_window(self) -> bool {
        self.at(|_| input::begin_move()).unwrap_or_default()
    }
    /// The window's buttons as the desktop asks for them, GTK's
    /// `gtk-decoration-layout`: those before the colon at the window's
    /// left, those after it at its right ("menu:minimize,maximize,close").
    pub fn decoration_layout(self) -> String {
        input::decoration_layout()
    }
    pub fn maximized(self) -> bool {
        self.at(|s| unsafe { gtk_window_is_maximized(s.native) != 0 }).unwrap_or_default()
    }
    pub fn minimize(self) {
        self.at(|s| unsafe { gtk_window_minimize(s.native) });
    }
    pub fn toggle_maximize(self) {
        self.at(|s| unsafe {
            if gtk_window_is_maximized(s.native) != 0 {
                gtk_window_unmaximize(s.native);
            } else {
                gtk_window_maximize(s.native);
            }
        });
    }
    /// Closes the window as its close button does: the App hears Close
    /// and decides. One that was never on the screen, as in a test, GTK
    /// does not ask about.
    pub fn close_window(self) {
        self.at(|s| match unsafe { gtk_widget_get_realized(s.native) } {
            0 => emit(Event::Close),
            _ => unsafe { gtk_window_close(s.native) },
        });
    }
    /// Where the primary menu's button is, in pixels of the window: the
    /// menu opens under it, by a press there and by F10.
    pub fn place_main_menu(self, x: usize, y: usize, width: usize, height: usize) {
        let scale = self.size().2.max(1.);
        let at = [x, y, width, height].map(|n| (n as f64 / scale).round() as i32);
        self.at(|s| s.menu_at.set(at));
    }
    pub fn open_main_menu(self) {
        self.at(|_| menus::open_main_menu());
    }
    /// What a right or middle press on the strip's empty room does, as the
    /// desktop says for a title bar: whether it did something.
    pub fn title_bar_press(self, button: usize) -> bool {
        self.at(|_| input::title_bar_press(button)).unwrap_or_default()
    }
    pub fn set_option(self, o: OptionKey) {
        self.at(|s| s.option.set(o));
    }
    pub fn option(self) -> OptionKey {
        self.at(|s| s.option.get()).unwrap_or_default()
    }
    /// Has the window take every key pressed before the menus do, or no
    /// longer: so that a key a command has can be recorded for another.
    pub fn take_every_key(self, all: bool) {
        self.at(|s| s.every_key.set(all));
    }
    pub fn surfaces(self) -> usize {
        2
    }
    pub fn restorable(self) -> bool {
        false
    }
    pub fn tabbing_mode(self) -> isize {
        2
    }
    pub fn collection_behavior(self) -> usize {
        0
    }
    pub fn press_moves_window(self) -> bool {
        false
    }
    fn full_screen(self, full: bool) {
        self.at(|s| {
            s.fullscreen.set(full);
            menus::sync_fullscreen();
            emit(Event::FullScreen(full));
        });
    }
    pub fn enter_full_screen(self) {
        if HIDDEN.get() {
            self.full_screen(true);
        } else {
            self.at(|s| unsafe { gtk_window_fullscreen(s.native) });
        }
    }
    pub fn exit_full_screen(self) {
        if HIDDEN.get() {
            self.full_screen(false);
        } else {
            self.at(|s| unsafe { gtk_window_unfullscreen(s.native) });
        }
    }
    pub fn fail_full_screen(self) {
        self.full_screen(false);
    }
    pub fn compose(self, text: &str, selected: usize) -> Result<(), String> {
        self.at(|s| {
            s.marked.replace(text.into());
            emit(Event::Marked { text: text.into(), selected });
        })
        .map_or_else(closed, Ok)
    }
    pub fn commit(self, text: &str) -> Result<(), String> {
        self.at(|s| {
            if !s.marked.borrow().is_empty() {
                s.marked.borrow_mut().clear();
                emit(Event::Marked {
                    text: String::new(),
                    selected: 0,
                });
            }
            emit(Event::Text(text.into()));
        })
        .map_or_else(closed, Ok)
    }
    /// Whether the window has a clipboard of its own, as a test's has.
    fn own_clipboard(self) -> Result<(), String> {
        if self.private_pasteboard_text().is_none() {
            return Err("no pasteboard of its own".into());
        }
        Ok(())
    }
    pub fn paste(self, s: &str) -> Result<(), String> {
        self.own_clipboard()?;
        self.set_pasteboard_text(s)?;
        self.at(|_| emit(Event::Paste(s.into())));
        Ok(())
    }
    /// A PNG picture pasted from a pasteboard of its own that holds no
    /// text: for tests.
    /// None apart: files on this clipboard come as text, their paths.
    pub fn pasteboard_files(self) -> Vec<String> {
        Vec::new()
    }
    /// None: the clipboard is asked for its words alone, and what lies
    /// beside them is not told with them.
    pub fn pasteboard_attached(self, _: usize) -> Vec<String> {
        Vec::new()
    }
    pub fn pasteboard_picture(self) -> Option<String> {
        None
    }
    pub fn paste_file(self, _: &str) -> Result<(), String> {
        Err("files come as text here".into())
    }
    pub fn paste_picture(self, png: &[u8]) -> Result<(), String> {
        self.own_clipboard()?;
        let path = picture_path().ok_or("no folder for pictures")?;
        std::fs::write(&path, png).map_err(|e| e.to_string())?;
        self.at(|_| emit(Event::Picture(path.display().to_string())));
        Ok(())
    }
    pub fn copy(self) {
        self.at(|_| emit(Event::Copy));
    }
    pub fn pretend_drop(self, items: Vec<Dropped>, x: f64, y: f64) {
        self.at(|_| emit(Event::Drop { items, x, y }));
    }
    pub fn focus(self, on: bool) {
        self.at(|_| emit(Event::Focus(on)));
    }
    pub fn visible(self, on: bool) {
        self.at(|_| emit(Event::Visible(on)));
    }
    /// Has the window minimized, or back, as far as it is told: for tests.
    pub fn pretend_minimized(self, on: bool) {
        self.at(|s| {
            s.minimized.set(on);
            emit(Event::Visible(!on));
        });
    }
    pub fn leave(self) {
        self.at(|_| emit(Event::Left));
    }
    pub fn pretend_layout(self, layout: &str) {
        self.at(|s| s.layout.replace(Some(layout.into())));
    }
    pub fn key(self, key: &Key) -> Result<(), String> {
        self.at(|_| input::send(key.clone())).map_or_else(closed, Ok)
    }
    pub fn key_equivalent(self, key: &Key) -> Result<bool, String> {
        self.at(|_| input::equivalent(key)).map_or_else(closed, Ok)
    }
    /// Whether the command the window is told now comes of a key that is held
    /// down and repeats.
    pub fn repeats(self) -> bool {
        self.at(|s| s.repeats.get()).unwrap_or(false)
    }
    pub fn mouse(
        self,
        kind: MouseKind,
        button: usize,
        x: f64,
        y: f64,
        modifiers: usize,
        clicks: usize,
    ) -> Result<(), String> {
        self.at(|_| {
            emit(Event::Mouse(Mouse {
                kind,
                button,
                x,
                y,
                modifiers,
                clicks,
            }));
        })
        .map_or_else(closed, Ok)
    }
    pub fn scroll(self, dx: i32, dy: i32, precise: bool, x: f64, y: f64) -> Result<(), String> {
        self.at(|_| {
            emit(Event::Scroll(Scroll {
                dx: dx as f64,
                dy: dy as f64,
                precise,
                glide: Glide::default(),
                x,
                y,
                modifiers: 0,
            }));
        })
        .map_or_else(closed, Ok)
    }
    /// Hands the view two fingers on the trackpad: for tests.
    pub fn pinch(self, by: Option<f64>, x: f64, y: f64) {
        self.at(|_| emit(Event::Pinch(Pinch { by, x, y })));
    }
    pub fn use_private_pasteboard(self, _: &str) -> Result<(), String> {
        self.at(|s| s.clipboard.replace(Some(String::new())));
        Ok(())
    }
    pub fn release_private_pasteboard(self) {
        self.at(|s| s.clipboard.take());
    }
    /// What the window's own pasteboard holds: for tests. The system's tells
    /// nothing at once: `read_paste` and `ask_pasteboard` ask it, and an
    /// event brings what it answers.
    pub fn private_pasteboard_text(self) -> Option<String> {
        self.at(|s| s.clipboard.borrow().clone())?
    }
    /// The HTML beside that: for tests.
    pub fn private_pasteboard_html(self) -> Option<String> {
        self.at(|s| s.clipboard_html.borrow().clone())?
    }
    /// The HTML beside the text that is pasted, for as long as the window is
    /// told of that.
    pub fn pasteboard_html(self) -> Option<String> {
        self.private_pasteboard_html().or_else(|| self.at(|s| s.pasted_html.borrow().clone())?)
    }
    /// Has the window's own pasteboard answer late, as the system's does:
    /// once `private_pasteboard_answers` says so. For tests.
    pub fn private_pasteboard_waits(self) {
        self.at(|s| s.clipboard_waits.set(true));
    }
    pub fn private_pasteboard_answers(self) {
        extern "C" fn answers(window: Ptr) -> i32 {
            let Some(_here) = Here::of(window) else { return 0 };
            let s = state();
            let text = s.clipboard.borrow().clone();
            let asked = s.asked.borrow().clone();
            for one in asked {
                told(one, text.clone());
            }
            if current().is_some() && s.pasting.get() != 0 {
                pasted(text.map(Event::Paste));
            }
            0
        }
        // SAFETY: the main thread's loop, whose turn is no other event's, as
        // it is when the system's answers.
        self.at(|_| unsafe { g_idle_add_full(0, answers, Here::data(), ptr::null_mut()) });
    }
    pub fn set_pasteboard_text(self, s: &str) -> Result<(), String> {
        self.at(|active| {
            if let Some(private) = active.clipboard.borrow_mut().as_mut() {
                *private = s.into();
                active.clipboard_picture.take();
                active.clipboard_html.take();
            } else {
                unsafe {
                    gdk_clipboard_set_text(gtk_widget_get_clipboard(active.area), name(s).as_ptr());
                }
            }
        })
        .map_or_else(closed, Ok)
    }
    /// The same with HTML beside it, for a program that shows how words look:
    /// any other is given the text.
    pub fn set_pasteboard_words(self, s: &str, html: &str) -> Result<(), String> {
        self.at(|active| {
            if let Some(private) = active.clipboard.borrow_mut().as_mut() {
                *private = s.into();
                active.clipboard_picture.take();
                active.clipboard_html.replace(Some(html.into()));
                return Ok(());
            }
            // SAFETY: GLib copies the text and the bytes, and lets the value
            // go again; the union takes both providers over, and the clipboard
            // holds the union after it is let go of here.
            unsafe {
                let bytes = g_bytes_new(html.as_ptr(), html.len());
                let looks = gdk_content_provider_new_for_bytes(c"text/html".as_ptr(), bytes);
                g_bytes_unref(bytes);
                // As `gdk_clipboard_set_text` puts it on.
                let mut value = Value::default();
                g_value_init(&raw mut value, TEXT);
                g_value_set_string(&raw mut value, name(s).as_ptr());
                let text = gdk_content_provider_new_for_value(&raw const value);
                g_value_unset(&raw mut value);
                let both = gdk_content_provider_new_union([looks, text].as_mut_ptr(), 2);
                let took = gdk_clipboard_set_content(gtk_widget_get_clipboard(active.area), both) != 0;
                g_object_unref(both);
                if took { Ok(()) } else { Err("the clipboard refused the words".to_owned()) }
            }
        })
        .unwrap_or_else(closed)
    }
    /// Puts a picture on the clipboard, in the bytes of a PNG: whoever asks
    /// for one is given these.
    pub fn set_pasteboard_picture(self, png: &[u8]) -> Result<(), String> {
        self.at(|active| {
            if let Some(private) = active.clipboard.borrow_mut().as_mut() {
                private.clear();
                active.clipboard_html.take();
                active.clipboard_picture.replace(Some(png.to_vec()));
                return Ok(());
            }
            // SAFETY: GLib copies the bytes; the provider holds them and the
            // clipboard the provider, after both are let go of here.
            unsafe {
                let bytes = g_bytes_new(png.as_ptr(), png.len());
                let provider = gdk_content_provider_new_for_bytes(c"image/png".as_ptr(), bytes);
                g_bytes_unref(bytes);
                let took = gdk_clipboard_set_content(gtk_widget_get_clipboard(active.area), provider) != 0;
                g_object_unref(provider);
                if took { Ok(()) } else { Err("the clipboard refused the picture".to_owned()) }
            }
        })
        .unwrap_or_else(closed)
    }
    /// A delayed clipboard provider must never deliver text, or the
    /// keystrokes behind it, to a different terminal or computer.
    pub fn cancel_paste(self) {
        self.at(|s| {
            let waited = s.pasting.replace(0);
            s.asked.borrow_mut().retain(|one| *one != waited);
            s.after_paste.borrow_mut().clear();
            s.waits_for_html.take();
        });
    }
    pub fn pending_paste(self) -> Option<usize> {
        self.at(|s| s.pasting.get()).filter(|ticket| *ticket != 0)
    }
    /// Only the first claim starts the launch's input deadline.
    pub fn claim_opening_paste(self) -> bool {
        self.at(|s| !s.opening_paste.replace(true)).unwrap_or_default()
    }
    pub fn read_paste(self) {
        let Some((_here, s)) = self.enter() else { return };
        let picture = s.clipboard_picture.borrow().clone();
        if let Some(png) = picture {
            if let Err(reason) = self.paste_picture(&png) {
                eprintln!("moonship: {reason}");
            }
            return;
        }
        let own = s.clipboard.borrow().clone();
        let private = own.is_some();
        if let Some(content) = own.filter(|_| !s.clipboard_waits.get()) {
            emit(Event::Paste(content));
            return;
        }
        if s.pasting.get() != 0 {
            // Its turn comes after what was typed since the one before.
            s.after_paste.borrow_mut().push_back(Held::Paste);
            return;
        }
        let ticket = ticket();
        s.pasting.set(ticket);
        s.opening_paste.set(false);
        // Let a pending launch take ownership before the provider
        // responds, even when the request produces no more GTK input.
        emit(Event::Wake);
        // A test says when its own pasteboard answers.
        if s.pasting.get() != ticket || private {
            return;
        }
        let clipboard = unsafe { gtk_widget_get_clipboard(s.area) };
        if !holds_a_picture_alone(clipboard) {
            unsafe { gdk_clipboard_read_text_async(clipboard, ptr::null_mut(), answered, ticket as Ptr) };
        } else if s.opening_paste.get() {
            // Only words are for a Terminal that opens.
            pasted(None);
        } else {
            unsafe { gdk_clipboard_read_texture_async(clipboard, ptr::null_mut(), pasted_picture, ticket as Ptr) };
        }
    }
    /// Asks what text the clipboard holds, for all else than Paste. The
    /// program that copied it answers when it likes: `Event::Pasteboard`
    /// tells it, by the number given here. `first` has what is typed
    /// meanwhile come after it, as after Paste.
    pub fn ask_pasteboard(self, first: bool) -> usize {
        let asked = ticket();
        let Some((_here, s)) = self.enter() else { return asked };
        s.asked.borrow_mut().push(asked);
        if first && s.pasting.get() == 0 {
            s.pasting.set(asked);
            s.opening_paste.set(false);
        }
        let own = s.clipboard.borrow().clone();
        let clipboard = unsafe { gtk_widget_get_clipboard(s.area) };
        if own.is_none() && !holds_a_picture_alone(clipboard) {
            unsafe { gdk_clipboard_read_text_async(clipboard, ptr::null_mut(), answered, asked as Ptr) };
        } else if own.is_none() || !s.clipboard_waits.get() {
            told(asked, own);
        }
        asked
    }
}

/// What the clipboard has, by the names of its kinds.
fn offered(clipboard: Ptr) -> Vec<String> {
    let mut count = 0;
    // SAFETY: a live clipboard. The list is its own, and read before anything
    // else can be copied.
    unsafe {
        let kinds = gdk_content_formats_get_mime_types(gdk_clipboard_get_formats(clipboard), &raw mut count);
        if kinds.is_null() {
            return Vec::new();
        }
        std::slice::from_raw_parts(kinds, count).iter().map(|kind| text(*kind)).collect()
    }
}

/// Whether the clipboard offers a picture and no words. On X11, GTK asks for
/// words whether they are offered or not, and a program that gives what it
/// has to whoever asks, as xclip does, answers with the bytes of its picture.
fn holds_a_picture_alone(clipboard: Ptr) -> bool {
    let offered = offered(clipboard);
    offered.iter().any(|kind| kind.starts_with("image/")) && !offered.iter().any(|kind| kind.starts_with("text/plain"))
}

/// A number for what is asked of the clipboard: one window's, once.
fn ticket() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed).max(1)
}

extern "C" fn answered(clipboard: Ptr, result: Ptr, ticket: Ptr) {
    let value = unsafe { gdk_clipboard_read_text_finish(clipboard, result, ptr::null_mut()) };
    let content = (!value.is_null()).then(|| unsafe { text(value) });
    unsafe { g_free(value.cast()) };
    let ticket = ticket as usize;
    // Each ticket is one window's: the window that asked is found by it.
    if let Some(_here) = Here::find(|_, s| s.asked.borrow().contains(&ticket)) {
        told(ticket, content);
    } else if let Some(_here) = Here::find(|_, s| s.pasting.get() == ticket) {
        let opening = state().opening_paste.get();
        match content {
            // No text: a picture, if there is one. What was typed waits on.
            None if !opening => unsafe { gdk_clipboard_read_texture_async(clipboard, ptr::null_mut(), pasted_picture, ticket as Ptr) },
            // A Terminal that opens is for the words alone.
            Some(words) if !opening && offered(clipboard).iter().any(|kind| kind == "text/html") => {
                state().waits_for_html.replace(Some((ticket, words)));
                let kinds = [c"text/html".as_ptr(), ptr::null()];
                // SAFETY: a live clipboard, which copies the kinds; the
                // ticket is a number.
                unsafe {
                    gdk_clipboard_read_async(clipboard, kinds.as_ptr(), 0, ptr::null_mut(), html_comes, ticket as Ptr);
                    g_timeout_add(HTML_WAITS, html_late, ticket as Ptr);
                }
            }
            content => pasted(content.map(Event::Paste)),
        }
    }
}

/// How long the words of a paste wait for the HTML beside them, in
/// milliseconds; and how much of it is read.
const HTML_WAITS: u32 = 400;
const HTML_MOST: usize = 4 << 20;

extern "C" fn html_comes(clipboard: Ptr, result: Ptr, ticket: Ptr) {
    // SAFETY: the clipboard's answer to `answered`; the stream that takes it
    // in is let go of in `html_read`, the one it comes from by the reading.
    unsafe {
        let from = gdk_clipboard_read_finish(clipboard, result, ptr::null_mut(), ptr::null_mut());
        if from.is_null() {
            return with_html(ticket as usize, None);
        }
        // Both are closed at its end: 1 and 2.
        g_output_stream_splice_async(g_memory_output_stream_new_resizable(), from, 1 | 2, 0, ptr::null_mut(), html_read, ticket);
        g_object_unref(from);
    }
}

extern "C" fn html_read(to: Ptr, result: Ptr, ticket: Ptr) {
    // SAFETY: the stream made in `html_comes`, closed now; its bytes are
    // copied before they are let go of.
    let html = unsafe {
        let read = g_output_stream_splice_finish(to, result, ptr::null_mut());
        let html = (read > 0).then(|| {
            let bytes = g_memory_output_stream_steal_as_bytes(to);
            let mut size = 0;
            let data = g_bytes_get_data(bytes, &raw mut size);
            let html = (!data.is_null() && size <= HTML_MOST).then(|| html_of(std::slice::from_raw_parts(data, size)));
            g_bytes_unref(bytes);
            html
        });
        g_object_unref(to);
        html.flatten()
    };
    with_html(ticket as usize, html);
}

extern "C" fn html_late(ticket: Ptr) -> i32 {
    with_html(ticket as usize, None);
    0
}

/// HTML as a program put it on the clipboard: as UTF-8, or, as some do, in
/// two bytes for each letter behind a sign of which comes first.
fn html_of(bytes: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&bytes[2..].as_chunks::<2>().0.iter().map(|two| of(*two)).collect::<Vec<_>>());
    let html = match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    html.trim_end_matches('\0').to_owned()
}

/// The words of a paste go on, with the HTML beside them where that came in
/// time: what comes after is not heard.
fn with_html(ticket: usize, html: Option<String>) {
    let waits = |s: &State| s.pasting.get() == ticket && s.waits_for_html.borrow().as_ref().is_some_and(|(of, _)| *of == ticket);
    let Some(_here) = Here::find(|_, s| waits(s)) else { return };
    let Some((_, words)) = state().waits_for_html.take() else { return };
    state().pasted_html.replace(html);
    pasted(Some(Event::Paste(words)));
}

/// What waits until the clipboard answered.
enum Held {
    /// What came of the keyboard meanwhile.
    Event(Event),
    /// Another paste.
    Paste,
}

/// What waited for the clipboard goes on, up to the next paste.
fn go_on() {
    while let Some(s) = current().filter(|s| s.pasting.get() == 0) {
        let next = s.after_paste.borrow_mut().pop_front();
        match next {
            Some(Held::Event(event)) => emit(event),
            Some(Held::Paste) => here().read_paste(),
            None => return,
        }
    }
}

/// Tells the window at hand what it asked the clipboard for.
fn told(asked: usize, text: Option<String>) {
    let Some(s) = current() else { return };
    s.asked.borrow_mut().retain(|one| *one != asked);
    let first = s.pasting.get() == asked;
    if first {
        s.pasting.set(0);
    }
    emit(Event::Pasteboard { asked, text });
    if first {
        go_on();
    }
}

/// Tells the window at hand of the paste it waited for: none where there is
/// nothing to paste.
fn pasted(paste: Option<Event>) {
    let Some(s) = current() else { return };
    s.pasting.set(0);
    let opening = s.opening_paste.get();
    if opening && paste.as_ref().is_none_or(|paste| *paste == Event::Paste(String::new())) {
        // A queued Return must not run by itself if this read failed.
        s.after_paste.borrow_mut().clear();
    } else if let Some(paste) = paste {
        emit(paste);
    }
    if let Some(s) = current() {
        s.pasted_html.take();
    }
    go_on();
    // Settle an opening even if the provider returned no text. A
    // queued shortcut may have replaced the launch in the meantime.
    if opening {
        emit(Event::Wake);
    }
}

extern "C" fn pasted_picture(clipboard: Ptr, result: Ptr, ticket: Ptr) {
    let texture = unsafe { gdk_clipboard_read_texture_finish(clipboard, result, ptr::null_mut()) };
    let here = Here::find(|_, s| s.pasting.get() == ticket as usize);
    // Only words are for a Terminal that opens.
    let wanted = !texture.is_null() && here.is_some() && !state().opening_paste.get();
    let path = wanted.then(picture_path).flatten().map(|path| path.display().to_string());
    let saved = path.filter(|path| unsafe { gdk_texture_save_to_png(texture, name(path).as_ptr()) != 0 });
    if !texture.is_null() {
        unsafe { g_object_unref(texture) };
    }
    if here.is_some() {
        pasted(saved.map(Event::Picture));
    }
}

/// The pointer's shape over the window at hand.
pub fn set_pointer(pointer: Pointer) {
    let Some(s) = current() else { return };
    let cursor = match pointer {
        Pointer::Arrow => c"default",
        Pointer::Text => c"text",
        Pointer::ResizeAcross => c"col-resize",
        Pointer::ResizeDown => c"row-resize",
        Pointer::Link => c"pointer",
        Pointer::Grab => c"grab",
        Pointer::Grabbing => c"grabbing",
    };
    unsafe {
        gtk_widget_set_cursor_from_name(s.area, cursor.as_ptr());
    }
}

pub fn open_url(uri: &str) -> Result<(), String> {
    let mut child = std::process::Command::new("xdg-open")
        .arg(uri)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Whether the person asked the desktop for less motion.
pub fn less_motion() -> bool {
    input::less_motion()
}

/// Whether the person asked the desktop for more contrast.
pub fn more_contrast() -> bool {
    input::more_contrast()
}

/// Shows the folder of the file at `path`.
pub fn show_file(path: &str) -> Result<(), String> {
    let folder = std::path::Path::new(path).parent().filter(|folder| folder.is_dir()).ok_or("its folder is gone")?;
    open_url(&folder.display().to_string())
}

fn preference(key: &str) -> Option<std::path::PathBuf> {
    if !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?;
    Some(root.join("moonship/window").join(key))
}
pub fn remembered_number(key: &str) -> Option<f64> {
    std::fs::read_to_string(preference(key)?)
        .ok()?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}
pub fn remember_number(key: &str, n: Option<f64>) {
    let Some(path) = preference(key) else { return };
    if let Some(n) = n {
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let _ = std::fs::write(path, n.to_string());
    } else {
        let _ = std::fs::remove_file(path);
    }
}
pub fn remembered(key: &str) -> bool {
    remembered_number(key) == Some(1.)
}
pub fn remember(key: &str, on: bool) {
    remember_number(key, Some(f64::from(u8::from(on))));
}
pub fn secure_keyboard(on: bool) -> Result<(), String> {
    if on {
        Err("secure keyboard entry is a macOS feature".into())
    } else {
        Ok(())
    }
}
pub fn bundle() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.display().to_string())
}
/// Folders and files given to the App from outside it go to its first window.
pub fn open_with_app(paths: &[&str]) -> Result<(), String> {
    let _here = Here::first();
    for path in paths {
        emit(Event::Open((*path).into()));
    }
    Ok(())
}
/// There is no Dock: for tests alone, as the Mac asks its first window.
pub fn reopen_app() -> Result<(), String> {
    let _here = Here::first();
    emit(Event::Reopen);
    Ok(())
}
pub fn serve_through(_: &str, _: &str, uri: &str) -> Result<(), String> {
    open_with_app(&[uri.strip_prefix("file://").ok_or("expected a local folder")?])
}

mod menus;
pub use menus::{choose_in_dock, dock_titles, linux_keys, misplaced, shortcut_label};
