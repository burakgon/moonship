//! One GTK window. Only the main thread touches its state. A worker can
//! queue a wake, including after the window closed, without holding any
//! GTK object or a pointer to the window.
use super::graphics::{Buffer, Device, Frame, PixelFormat, Texture};
use super::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[path = "../../events.rs"]
mod events;
pub use events::*;
mod input;

type Source = extern "C" fn(Ptr) -> i32;
library!(c"libgtk-4.so.1",
    gtk_get_minor_version() -> u32;
    gtk_init_check() -> i32;
    gtk_window_new() -> Ptr;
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
    gtk_widget_set_cursor_from_name(widget:Ptr,name:*const c_char);
    gtk_widget_set_focusable(widget:Ptr,enabled:i32);
    gtk_widget_set_halign(widget:Ptr,align:i32);
    gtk_widget_grab_focus(widget:Ptr) -> i32;
    gtk_widget_get_scale_factor(widget:Ptr) -> i32;
    gtk_widget_get_width(widget:Ptr) -> i32;
    gtk_widget_get_height(widget:Ptr) -> i32;
    gtk_native_get_surface(native:Ptr) -> Ptr;
    gdk_surface_get_scale(surface:Ptr) -> f64;
    gtk_widget_get_mapped(widget:Ptr) -> i32;
    gtk_widget_get_visible(widget:Ptr) -> i32;
    gtk_widget_get_display(widget:Ptr) -> Ptr;
    gtk_widget_insert_action_group(widget:Ptr,name:*const c_char,group:Ptr);
    gtk_widget_add_tick_callback(widget:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr)->i32,data:Ptr,free:Ptr) -> u32;
    gtk_widget_get_clipboard(widget:Ptr) -> Ptr;
    gdk_clipboard_set_text(clipboard:Ptr,s:*const c_char);
    gdk_clipboard_read_text_async(clipboard:Ptr,cancel:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr),data:Ptr);
    gdk_clipboard_read_text_finish(clipboard:Ptr,result:Ptr,error:Ptr) -> *mut c_char;
    gdk_clipboard_read_texture_async(clipboard:Ptr,cancel:Ptr,callback:extern "C" fn(Ptr,Ptr,Ptr),data:Ptr);
    gdk_clipboard_read_texture_finish(clipboard:Ptr,result:Ptr,error:Ptr) -> Ptr;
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
    g_action_map_lookup_action(map:Ptr,name:*const c_char) -> Ptr;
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
pub struct Window;
#[derive(Debug, Clone, Copy)]
pub struct View(std::marker::PhantomData<Rc<()>>);
const VIEW: View = View(std::marker::PhantomData);

#[derive(Debug, Clone, Default)]
pub struct Waker(Arc<AtomicBool>);

thread_local! {
    static ACTIVE: RefCell<Option<Rc<State>>> = const { RefCell::new(None) };
    static DARK: Cell<Option<bool>> = const { Cell::new(None) };
    /// The look the window's Theme fixes, over the application's.
    static WINDOW_DARK: Cell<Option<bool>> = const { Cell::new(None) };
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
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
    menu_dirty: Cell<bool>,
    browser_commands: Cell<bool>,
    update_command: Cell<bool>,
    im: Cell<Ptr>,
    popover: Cell<Ptr>,
    handler: RefCell<Box<dyn Handler>>,
    queue: RefCell<VecDeque<Event>>,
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
    layout: RefCell<Option<String>>,
    cursor: Cell<[usize; 4]>,
    marked: RefCell<String>,
    typed: RefCell<Option<String>>,
    composed: Cell<bool>,
    im_sequence: Cell<bool>,
    sides: Cell<usize>,
    fullscreen: Cell<bool>,
    clipboard: RefCell<Option<String>>,
    // Zero means idle. A late reply can only finish its own paste.
    pasting: Cell<usize>,
    opening_paste: Cell<bool>,
    after_paste: RefCell<VecDeque<Event>>,
    menus: RefCell<Vec<(&'static str, &'static [MenuItem])>>,
    dock: Cell<&'static [MenuItem]>,
    checked: RefCell<HashSet<isize>>,
    titles: RefCell<HashMap<isize, String>>,
    pointer: Cell<(f64, f64)>,
    pressed: Cell<input::Buttons>,
    /// The press, or the button let go of, that GTK hands round now is told.
    told: Cell<bool>,
    down: RefCell<HashSet<u16>>,
    saved_frame: Cell<bool>,
    visible: Cell<bool>,
    dragging: Cell<Ptr>,
    drag_clicks: Cell<usize>,
    /// A press handed to the compositor to move the window.
    moving: Cell<bool>,
}

fn current() -> Option<Rc<State>> {
    ACTIVE.with(|active| active.borrow().clone())
}
fn state() -> Rc<State> {
    current().expect("Moonship window is open")
}

fn emit(event: Event) {
    let Some(s) = current() else { return };
    if s.pasting.get() != 0
        && matches!(
            event,
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Command(_)
        )
    {
        s.after_paste.borrow_mut().push_back(event);
        return;
    }
    s.queue.borrow_mut().push_back(event);
    let Ok(mut handler) = s.handler.try_borrow_mut() else {
        return;
    };
    // Native calls made inside an event can deliver another synchronously.
    loop {
        let Some(event) = s.queue.borrow_mut().pop_front() else {
            break;
        };
        handler.event(VIEW, event);
    }
}

extern "C" fn wake(_: Ptr) -> i32 {
    if let Some(s) = current() {
        s.wake.0.store(false, Ordering::Release);
        emit(Event::Wake);
    }
    0
}

impl Waker {
    pub fn wake(&self) {
        if !self.0.swap(true, Ordering::AcqRel) {
            unsafe {
                g_idle_add_full(0, wake, ptr::null_mut(), ptr::null_mut());
            }
        }
    }
    pub fn wake_after(&self, delay: Duration) {
        unsafe {
            g_timeout_add(
                delay.as_millis().clamp(1, u32::MAX as u128) as u32,
                wake,
                ptr::null_mut(),
            );
        }
    }
}

unsafe fn connect(object: Ptr, signal: &CStr, callback: *const ()) {
    // SAFETY: each callback below matches its signal's C declaration.
    unsafe {
        g_signal_connect_data(object, signal.as_ptr(), callback, ptr::null_mut(), ptr::null_mut(), 0);
    }
}

extern "C" fn close(_: Ptr, _: Ptr) -> i32 {
    emit(Event::Close);
    1
}
extern "C" fn active(win: Ptr, _: Ptr, _: Ptr) {
    let focused = unsafe { gtk_window_is_active(win) } != 0;
    input::focus(focused);
    emit(Event::Focus(focused));
}
extern "C" fn fullscreen(win: Ptr, _: Ptr, _: Ptr) {
    let full = unsafe { gtk_window_is_fullscreen(win) } != 0;
    if let Some(s) = current() {
        s.fullscreen.set(full);
        menus::sync_fullscreen();
    }
    emit(Event::FullScreen(full));
}
/// The strip draws maximize or restore as the window is.
extern "C" fn maximized(_: Ptr, _: Ptr, _: Ptr) {
    if current().is_some() {
        let (width, height, scale) = VIEW.size();
        emit(Event::Resized { width, height, scale });
        VIEW.request_frame();
    }
}
extern "C" fn mapped(area: Ptr, _: Ptr) {
    if let Some(s) = current() {
        let shown = unsafe { gtk_widget_get_mapped(area) } != 0;
        s.visible.set(shown);
        s.frame.set(false);
        emit(Event::Visible(shown));
        if shown {
            VIEW.request_frame();
        }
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
            VIEW.resize(pixels(w), pixels(h), scale);
        }
    }
}
extern "C" fn resize(_: Ptr, _: i32, _: i32, _: Ptr) {
    fit_surface();
}
extern "C" fn scale_changed(_: Ptr, _: Ptr, _: Ptr) {
    fit_surface();
}
extern "C" fn realized(native: Ptr, _: Ptr) {
    // Moving between two fractional scales need not change the GL size.
    // SAFETY: the newly realized GtkWindow owns this GdkSurface.
    unsafe {
        let surface = gtk_native_get_surface(native);
        if !surface.is_null() {
            connect(surface, c"notify::scale", scale_changed as *const ());
        }
    }
}
extern "C" fn frame(_: Ptr) -> i32 {
    if let Some(s) = current()
        && s.frame.replace(false)
    {
        emit(Event::Frame);
    }
    0
}
extern "C" fn tick(_: Ptr, _: Ptr, _: Ptr) -> i32 {
    frame(ptr::null_mut())
}
extern "C" fn render(_: Ptr, _: Ptr, _: Ptr) -> i32 {
    if let Some(s) = current()
        && let Some(t) = s.texture.borrow().as_ref()
    {
        t.present();
    }
    1
}
pub(super) extern "C" fn browser_event(_: Ptr, id: u32, action: u32) {
    emit(Event::Browser { id, action });
}

impl App {
    pub fn new(policy: Policy) -> Result<Self, String> {
        // SAFETY: the GTK 4 version query needs no display or initialized state.
        if handle(c"libgtk-4.so.1") == 0 || unsafe { gtk_get_minor_version() } < 14 {
            return Err("install GTK 4.14 or later".into());
        }
        // SAFETY: App startup happens once, on the main thread.
        unsafe {
            g_set_prgname(c"moonship".as_ptr());
            g_set_application_name(c"Moonship".as_ptr());
            if gtk_init_check() == 0 {
                return Err("cannot open Wayland or X11 display".into());
            }
            input::unscale_type();
            HIDDEN.set(policy == Policy::Prohibited);
            Ok(App(g_main_loop_new(ptr::null_mut(), 0)))
        }
    }
    pub fn run(&self) {
        let (width, height, scale) = VIEW.size();
        emit(Event::Resized { width, height, scale });
        unsafe {
            g_main_loop_run(self.0);
            if let Some(s) = current() {
                super::browser::quit(s.overlay);
            }
            g_main_loop_unref(self.0);
        }
    }
    pub fn terminate(&self) {
        // The first browser tab can enter Chromium's GLib loop inside
        // ours. Ask it to return before leaving the outer GTK loop.
        if let Some(s) = current() {
            let _ = super::browser::call(s.overlay, "stop-loop");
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
        if current().is_some() {
            input::appearance(WINDOW_DARK.get().or(dark));
            emit(Event::Appearance);
        }
        Ok(())
    }
    pub fn set_badge(&self, label: Option<&str>) -> Result<(), String> {
        state().badge.replace(label.unwrap_or_default().into());
        update_title();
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
        if current().is_some() {
            return Err("another window is already open".into());
        }
        let null = ptr::null_mut();
        // SAFETY: GTK owns each child through its parent. Window::drop
        // destroys the parent after the main loop returns.
        unsafe {
            let native = gtk_window_new();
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
                wake: Waker::default(),
                texture: RefCell::default(),
                frame: Cell::new(false),
                option: Cell::default(),
                every_key: Cell::new(false),
                layout: RefCell::new(None),
                cursor: Cell::default(),
                marked: RefCell::default(),
                typed: RefCell::default(),
                composed: Cell::new(false),
                im_sequence: Cell::new(false),
                sides: Cell::new(0),
                fullscreen: Cell::new(false),
                clipboard: RefCell::default(),
                pasting: Cell::default(),
                opening_paste: Cell::default(),
                after_paste: RefCell::default(),
                menus: RefCell::default(),
                dock: Cell::new(&[]),
                checked: RefCell::default(),
                titles: RefCell::default(),
                pointer: Cell::default(),
                pressed: Cell::default(),
                told: Cell::new(false),
                down: RefCell::default(),
                badge: RefCell::default(),
                saved_frame: Cell::default(),
                visible: Cell::default(),
                dragging: Cell::new(null),
                drag_clicks: Cell::new(0),
                moving: Cell::new(false),
            });
            ACTIVE.with(|active| active.replace(Some(s.clone())));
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
        Ok(Self)
    }
    pub fn view(&self) -> View {
        VIEW
    }
    pub fn show(&self) {
        unsafe {
            gtk_window_present(state().native);
            gtk_widget_grab_focus(state().area);
        }
    }
    pub fn set_appearance(&self, dark: Option<bool>) -> Result<(), String> {
        VIEW.set_window_appearance(dark)
    }
    pub fn remember_frame(&self, _: &str) -> Result<(), String> {
        if let (Some(w), Some(h)) = (remembered_number("Width"), remembered_number("Height")) {
            VIEW.set_size(w.clamp(320., 16384.), h.clamp(200., 16384.));
        }
        state().saved_frame.set(true);
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let Some(s) = current() else { return };
        if s.saved_frame.get() && unsafe { gtk_window_is_fullscreen(s.native) } == 0 {
            let (w, h, scale) = s.size.get();
            remember_number("Width", Some(w as f64 / scale));
            remember_number("Height", Some(h as f64 / scale));
        }
        unsafe {
            input::uninstall(&s);
            menus::uninstall(&s);
            gtk_window_destroy(s.native);
        }
        ACTIVE.with(|active| active.take());
    }
}

#[derive(Debug)]
pub struct Drawable(Rc<Texture>);
impl Drawable {
    pub fn texture(&self) -> &Texture {
        &self.0
    }
    pub fn copy(&self, _: &Frame) -> Result<(Buffer, usize, usize), String> {
        Ok((self.0.copy(), self.0.width, self.0.height))
    }
    pub fn present(&self, _: &Frame) {
        let s = state();
        if s.visible.get() {
            unsafe {
                gtk_gl_area_queue_render(s.area);
            }
        }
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

impl View {
    pub fn browser(self, action: &str) -> Result<String, String> {
        super::browser::call(state().overlay, action)
    }
    pub fn request_frame(self) {
        let s = state();
        if s.frame.replace(true) {
            return;
        }
        unsafe {
            if s.visible.get() {
                gtk_widget_add_tick_callback(s.area, tick, ptr::null_mut(), ptr::null_mut());
            } else if HIDDEN.get() {
                g_idle_add_full(100, frame, ptr::null_mut(), ptr::null_mut());
            } else {
                s.frame.set(false);
            }
        }
    }
    pub fn next_drawable(self) -> Option<Drawable> {
        let s = state();
        let (w, h, _) = s.size.get();
        let mut texture = s.texture.borrow_mut();
        if texture.as_ref().is_none_or(|t| (t.width, t.height) != (w, h)) {
            *texture = Some(Rc::new(s.device.texture(PixelFormat::Bgra8, w, h, true).ok()?));
        }
        texture.clone().map(Drawable)
    }
    pub fn waker(self) -> Waker {
        state().wake.clone()
    }
    pub fn size(self) -> (usize, usize, f64) {
        state().size.get()
    }
    fn resize(self, width: usize, height: usize, scale: f64) {
        let next = (width, height, scale);
        if state().size.replace(next) != next {
            emit(Event::Resized { width, height, scale });
        }
    }
    pub fn set_size(self, w: f64, h: f64) {
        unsafe {
            gtk_window_set_default_size(state().native, w as i32, h as i32);
        }
        let scale = self.size().2;
        self.resize((w * scale) as usize, (h * scale) as usize, scale);
    }
    pub fn set_text_cursor(self, x: usize, y: usize, w: usize, h: usize) {
        let rect = [x, y, w, h];
        if state().cursor.replace(rect) != rect {
            input::cursor(rect);
        }
    }
    pub fn text_cursor(self) -> [usize; 4] {
        state().cursor.get()
    }
    pub fn set_window_title(self, title: &str) {
        state().title.replace(title.into());
        update_title();
    }
    pub fn window_title(self) -> String {
        state().title.borrow().clone()
    }
    /// The tip of what the pointer is on. Moonship draws its own tips, in
    /// its look: the view keeps the words and wakes the window when they
    /// have been held long enough to be shown.
    pub fn tool_tip(self, tip: Option<&str>) {
        if let Some(after) = super::tip::hold(tip) {
            self.waker().wake_after(after);
        }
    }

    /// The tip of what the pointer is on in this window, held long enough to
    /// be shown, unless a press put it away: Moonship draws it.
    pub fn held_tip(&self) -> Option<String> {
        super::tip::held()
    }

    /// Puts the tip away until the pointer is on something else, as a
    /// press does: whether one showed.
    pub fn put_tip_away(self) -> bool {
        super::tip::put_away()
    }
    pub fn on_screen(self) -> bool {
        state().visible.get()
    }
    /// The header bar and the menus take the Theme's side, light or dark, or
    /// the application's when it fixes one, or else the desktop's own.
    pub fn set_window_appearance(self, dark: Option<bool>) -> Result<(), String> {
        WINDOW_DARK.set(dark);
        input::appearance(dark.or(DARK.get()));
        Ok(())
    }
    pub fn bring_forward(self) {
        unsafe {
            gtk_window_present(state().native);
        }
    }
    pub fn move_window(self) -> bool {
        input::begin_move()
    }
    /// The window's buttons as the desktop asks for them, GTK's
    /// `gtk-decoration-layout`: those before the colon at the window's
    /// left, those after it at its right ("menu:minimize,maximize,close").
    pub fn decoration_layout(self) -> String {
        input::decoration_layout()
    }
    pub fn maximized(self) -> bool {
        unsafe { gtk_window_is_maximized(state().native) != 0 }
    }
    pub fn minimize(self) {
        unsafe { gtk_window_minimize(state().native) }
    }
    pub fn toggle_maximize(self) {
        let native = state().native;
        unsafe {
            if gtk_window_is_maximized(native) != 0 {
                gtk_window_unmaximize(native);
            } else {
                gtk_window_maximize(native);
            }
        }
    }
    /// Closes the window as its close button does: the App hears Close
    /// and decides.
    pub fn close_window(self) {
        unsafe { gtk_window_close(state().native) }
    }
    /// Where the primary menu's button is, in pixels of the window: the
    /// menu opens under it, by a press there and by F10.
    pub fn place_main_menu(self, x: usize, y: usize, width: usize, height: usize) {
        let scale = self.size().2.max(1.);
        let at = [x, y, width, height].map(|n| (n as f64 / scale).round() as i32);
        state().menu_at.set(at);
    }
    pub fn open_main_menu(self) {
        menus::open_main_menu();
    }
    /// What a right or middle press on the strip's empty room does, as the
    /// desktop says for a title bar: whether it did something.
    pub fn title_bar_press(self, button: usize) -> bool {
        input::title_bar_press(button)
    }
    pub fn set_option(self, o: OptionKey) {
        state().option.set(o);
    }
    pub fn option(self) -> OptionKey {
        state().option.get()
    }
    /// Has the window take every key pressed before the menus do, or no
    /// longer: so that a key a command has can be recorded for another.
    pub fn take_every_key(self, all: bool) {
        state().every_key.set(all);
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
    pub fn enter_full_screen(self) {
        if HIDDEN.get() {
            state().fullscreen.set(true);
            menus::sync_fullscreen();
            emit(Event::FullScreen(true));
        } else {
            unsafe {
                gtk_window_fullscreen(state().native);
            }
        }
    }
    pub fn exit_full_screen(self) {
        if HIDDEN.get() {
            state().fullscreen.set(false);
            menus::sync_fullscreen();
            emit(Event::FullScreen(false));
        } else {
            unsafe {
                gtk_window_unfullscreen(state().native);
            }
        }
    }
    pub fn fail_full_screen(self) {
        state().fullscreen.set(false);
        menus::sync_fullscreen();
        emit(Event::FullScreen(false));
    }
    pub fn compose(self, s: &str, selected: usize) -> Result<(), String> {
        state().marked.borrow_mut().clone_from(&s.to_owned());
        emit(Event::Marked {
            text: s.into(),
            selected,
        });
        Ok(())
    }
    pub fn commit(self, s: &str) -> Result<(), String> {
        let active = state();
        if !active.marked.borrow().is_empty() {
            active.marked.borrow_mut().clear();
            emit(Event::Marked {
                text: String::new(),
                selected: 0,
            });
        }
        emit(Event::Text(s.into()));
        Ok(())
    }
    pub fn paste(self, s: &str) -> Result<(), String> {
        if state().clipboard.borrow().is_none() {
            return Err("no pasteboard of its own".into());
        }
        self.set_pasteboard_text(s)?;
        emit(Event::Paste(s.into()));
        Ok(())
    }
    /// A PNG picture pasted from a pasteboard of its own that holds no
    /// text: for tests.
    /// None apart: files on this clipboard come as text, their paths.
    pub fn pasteboard_files(self) -> Vec<String> {
        Vec::new()
    }
    pub fn paste_file(self, _: &str) -> Result<(), String> {
        Err("files come as text here".into())
    }
    pub fn paste_picture(self, png: &[u8]) -> Result<(), String> {
        if state().clipboard.borrow().is_none() {
            return Err("no pasteboard of its own".into());
        }
        let path = picture_path().ok_or("no folder for pictures")?;
        std::fs::write(&path, png).map_err(|e| e.to_string())?;
        emit(Event::Picture(path.display().to_string()));
        Ok(())
    }
    pub fn copy(self) {
        emit(Event::Copy);
    }
    pub fn pretend_drop(self, items: Vec<Dropped>, x: f64, y: f64) {
        emit(Event::Drop { items, x, y });
    }
    pub fn focus(self, on: bool) {
        emit(Event::Focus(on));
    }
    pub fn visible(self, on: bool) {
        emit(Event::Visible(on));
    }
    pub fn leave(self) {
        emit(Event::Left);
    }
    pub fn pretend_layout(self, layout: &str) {
        *state().layout.borrow_mut() = Some(layout.into());
    }
    pub fn key(self, key: &Key) -> Result<(), String> {
        input::send(key.clone());
        Ok(())
    }
    pub fn key_equivalent(self, key: &Key) -> Result<bool, String> {
        Ok(input::equivalent(key))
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
        emit(Event::Mouse(Mouse {
            kind,
            button,
            x,
            y,
            modifiers,
            clicks,
        }));
        Ok(())
    }
    pub fn scroll(self, dx: i32, dy: i32, precise: bool, x: f64, y: f64) -> Result<(), String> {
        emit(Event::Scroll(Scroll {
            dx: dx as f64,
            dy: dy as f64,
            precise,
            x,
            y,
            modifiers: 0,
        }));
        Ok(())
    }
    pub fn use_private_pasteboard(self, _: &str) -> Result<(), String> {
        state().clipboard.replace(Some(String::new()));
        Ok(())
    }
    pub fn release_private_pasteboard(self) {
        state().clipboard.take();
    }
    pub fn pasteboard_text(self) -> Option<String> {
        state().clipboard.borrow().clone()
    }
    pub fn set_pasteboard_text(self, s: &str) -> Result<(), String> {
        let active = state();
        if let Some(private) = active.clipboard.borrow_mut().as_mut() {
            *private = s.into();
        } else {
            unsafe {
                gdk_clipboard_set_text(gtk_widget_get_clipboard(active.area), name(s).as_ptr());
            }
        }
        Ok(())
    }
    /// A delayed clipboard provider must never deliver text, or the
    /// keystrokes behind it, to a different terminal or computer.
    pub fn cancel_paste(self) {
        let s = state();
        s.pasting.set(0);
        s.after_paste.borrow_mut().clear();
    }
    pub fn pending_paste(self) -> Option<usize> {
        let ticket = state().pasting.get();
        (ticket != 0).then_some(ticket)
    }
    /// Only the first claim starts the launch's input deadline.
    pub fn claim_opening_paste(self) -> bool {
        !state().opening_paste.replace(true)
    }
    pub fn read_paste(self) {
        if let Some(content) = self.pasteboard_text() {
            emit(Event::Paste(content));
            return;
        }
        let s = state();
        if s.pasting.get() == 0 {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(1);
            let ticket = NEXT.fetch_add(1, Ordering::Relaxed).max(1);
            s.pasting.set(ticket);
            s.opening_paste.set(false);
            // Let a pending launch take ownership before the provider
            // responds, even when the request produces no more GTK input.
            emit(Event::Wake);
            if s.pasting.get() != ticket {
                return;
            }
            unsafe {
                gdk_clipboard_read_text_async(
                    gtk_widget_get_clipboard(s.area),
                    ptr::null_mut(),
                    pasted,
                    ticket as Ptr,
                );
            }
        }
    }
}

extern "C" fn pasted(clipboard: Ptr, result: Ptr, ticket: Ptr) {
    let value = unsafe { gdk_clipboard_read_text_finish(clipboard, result, ptr::null_mut()) };
    if let Some(s) = current().filter(|s| s.pasting.get() == ticket as usize) {
        s.pasting.set(0);
        let opening = s.opening_paste.get();
        let content = (!value.is_null()).then(|| unsafe { text(value) });
        if opening && content.as_ref().is_none_or(String::is_empty) {
            // A queued Return must not run by itself if this read failed.
            s.after_paste.borrow_mut().clear();
        } else if let Some(text) = content {
            emit(Event::Paste(text));
        } else if !opening {
            // No text: a picture, if there is one.
            unsafe { gdk_clipboard_read_texture_async(clipboard, ptr::null_mut(), pasted_picture, ptr::null_mut()) };
        }
        for event in s.after_paste.take() {
            emit(event);
        }
        // Settle an opening even if the provider returned no text. A
        // queued shortcut may have replaced the launch in the meantime.
        if opening {
            emit(Event::Wake);
        }
    }
    unsafe {
        g_free(value.cast());
    }
}

extern "C" fn pasted_picture(clipboard: Ptr, result: Ptr, _: Ptr) {
    let texture = unsafe { gdk_clipboard_read_texture_finish(clipboard, result, ptr::null_mut()) };
    if texture.is_null() {
        return;
    }
    let path = picture_path();
    let saved = path.as_ref().is_some_and(|path| unsafe { gdk_texture_save_to_png(texture, name(&path.display().to_string()).as_ptr()) != 0 });
    unsafe { g_object_unref(texture) };
    if let (true, Some(path)) = (saved, path) {
        emit(Event::Picture(path.display().to_string()));
    }
}

pub fn set_pointer(pointer: Pointer) {
    let cursor = match pointer {
        Pointer::Arrow => c"default",
        Pointer::Text => c"text",
        Pointer::ResizeAcross => c"col-resize",
        Pointer::ResizeDown => c"row-resize",
        Pointer::Link => c"pointer",
    };
    unsafe {
        gtk_widget_set_cursor_from_name(state().area, cursor.as_ptr());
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
pub fn open_with_app(paths: &[&str]) -> Result<(), String> {
    for path in paths {
        emit(Event::Open((*path).into()));
    }
    Ok(())
}
pub fn serve_through(_: &str, _: &str, uri: &str) -> Result<(), String> {
    open_with_app(&[uri.strip_prefix("file://").ok_or("expected a local folder")?])
}

mod menus;
pub use menus::{choose_in_dock, dock_titles, linux_keys, misplaced, shortcut_label};
