//! What a window tells the desktop's accessibility of what it draws, for
//! Orca and whatever else reads the screen. GTK tells AT-SPI of its widgets
//! alone, so each thing told of is one: a label or a button nobody sees or
//! meets with the pointer, over the place where Moonship drew the thing. What
//! is new is announced, as GTK can since 4.14.
//!
//! No such widget is made before a screen reader runs, as the desktop's
//! accessibility bus says.
use super::heard::{Heard, Part};
use super::*;
use std::sync::atomic::AtomicBool;

library!(c"libgtk-4.so.1",
    gtk_fixed_new() -> Ptr;
    gtk_fixed_put(fixed: Ptr, widget: Ptr, x: f64, y: f64);
    gtk_fixed_move(fixed: Ptr, widget: Ptr, x: f64, y: f64);
    gtk_fixed_remove(fixed: Ptr, widget: Ptr);
    gtk_overlay_add_overlay(overlay: Ptr, widget: Ptr);
    gtk_widget_set_opacity(widget: Ptr, opacity: f64);
    gtk_widget_set_can_target(widget: Ptr, can: i32);
    gtk_widget_set_can_focus(widget: Ptr, can: i32);
    gtk_widget_set_size_request(widget: Ptr, width: i32, height: i32);
    gtk_widget_set_name(widget: Ptr, name: *const c_char);
    gtk_widget_get_name(widget: Ptr) -> *const c_char;
    gtk_label_new(text: *const c_char) -> Ptr;
    gtk_label_set_text(label: Ptr, text: *const c_char);
    gtk_label_set_ellipsize(label: Ptr, mode: i32);
    gtk_button_new() -> Ptr;
    gtk_accessible_role_get_type() -> usize;
    gtk_accessible_property_init_value(property: i32, value: *mut Value);
    gtk_accessible_update_property_value(accessible: Ptr, count: i32, properties: *const i32, values: *const Value);
    gtk_accessible_announce(accessible: Ptr, words: *const c_char, priority: i32);
    g_type_class_ref(kind: usize) -> Ptr;
    g_enum_get_value_by_nick(class: Ptr, nick: *const c_char) -> *const i32;
    g_value_set_enum(value: *mut Value, choice: i32);
    g_object_set_property(object: Ptr, name: *const c_char, value: *const Value);
);
library!(c"libgio-2.0.so.0",
    g_bus_get_sync(kind: i32, cancellable: Ptr, error: Ptr) -> Ptr;
    g_dbus_connection_call_sync(bus: Ptr, whose: *const c_char, object: *const c_char, interface: *const c_char, method: *const c_char, parameters: Ptr, reply: *const c_char, flags: i32, timeout: i32, cancellable: Ptr, error: Ptr) -> Ptr;
    g_variant_parse(kind: *const c_char, text: *const c_char, end: *const c_char, next: Ptr, error: Ptr) -> Ptr;
    g_variant_print(value: Ptr, types: i32) -> *mut c_char;
    g_variant_unref(value: Ptr);
);

/// `GTK_ACCESSIBLE_PROPERTY_LABEL`, `PANGO_ELLIPSIZE_END`, and the ranks of
/// what is announced.
const LABEL: i32 = 4;
const END: i32 = 3;
const AFTER: i32 = 1;
const NOW: i32 = 2;
/// How often it is asked whether a screen reader runs.
const LOOKED: Duration = Duration::from_secs(10);

struct Told {
    widget: Ptr,
    heard: Heard,
}

/// What one window told.
#[derive(Default)]
pub(super) struct Reader {
    over: Cell<Ptr>,
    told: RefCell<Vec<Told>>,
}

/// Whether a screen reader runs, as was heard last; asked aside, as the bus
/// may take its time.
fn runs() -> bool {
    static RUNS: AtomicBool = AtomicBool::new(false);
    thread_local!(static ASKED: Cell<Option<Instant>> = const { Cell::new(None) });
    if ASKED.get().is_none_or(|asked| asked.elapsed() > LOOKED) {
        ASKED.set(Some(Instant::now()));
        std::thread::spawn(|| RUNS.store(ask().unwrap_or(false), Ordering::Relaxed));
    }
    RUNS.load(Ordering::Relaxed)
}

fn ask() -> Option<bool> {
    if super::super::handle(c"libgio-2.0.so.0") == 0 {
        return None;
    }
    let null = ptr::null_mut();
    // SAFETY: GLib's own objects, each let go of once, on this thread alone.
    unsafe {
        let bus = g_bus_get_sync(2, null, null);
        if bus.is_null() {
            return None;
        }
        let what = g_variant_parse(c"(ss)".as_ptr(), c"('org.a11y.Status', 'ScreenReaderEnabled')".as_ptr(), ptr::null(), null, null);
        // No service is begun for the question.
        let said = g_dbus_connection_call_sync(bus, c"org.a11y.Bus".as_ptr(), c"/org/a11y/bus".as_ptr(), c"org.freedesktop.DBus.Properties".as_ptr(), c"Get".as_ptr(), what, c"(v)".as_ptr(), 1, 2_000, null, null);
        g_object_unref(bus);
        if said.is_null() {
            return None;
        }
        let words = g_variant_print(said, 0);
        let runs = text(words).contains("true");
        g_free(words.cast());
        g_variant_unref(said);
        Some(runs)
    }
}

/// What a thing is called with how it stands.
fn called(heard: &Heard) -> String {
    let mut name = heard.name.clone();
    if heard.part == Part::Field && !heard.value.is_empty() {
        name = format!("{name}: {}", heard.value);
    }
    match heard.open {
        Some(true) => name.push_str(", expanded"),
        Some(false) => name.push_str(", collapsed"),
        None => {}
    }
    if heard.chosen {
        name.push_str(", selected");
    }
    name
}

fn pressed_as(part: Part) -> bool {
    matches!(part, Part::Button | Part::Link | Part::Picture)
}

/// A widget for a thing, with the role it has.
unsafe fn made(heard: &Heard) -> Ptr {
    let role = match heard.part {
        Part::Words | Part::Field => None,
        Part::Heading => Some(c"heading"),
        Part::Button => Some(c"button"),
        Part::Link => Some(c"link"),
        Part::Picture => Some(c"img"),
    };
    // SAFETY: new widgets of GTK's, given what they are before they show.
    unsafe {
        let widget = if pressed_as(heard.part) { gtk_button_new() } else { gtk_label_new(c"".as_ptr()) };
        if let Some(role) = role {
            let kind = gtk_accessible_role_get_type();
            let found = g_enum_get_value_by_nick(g_type_class_ref(kind), role.as_ptr());
            if !found.is_null() {
                let mut value: Value = [0; 3];
                g_value_init(&mut value, kind);
                g_value_set_enum(&mut value, *found);
                g_object_set_property(widget, c"accessible-role".as_ptr(), &value);
                g_value_unset(&mut value);
            }
        }
        if pressed_as(heard.part) {
            connect(widget, c"clicked", clicked as *const ());
        } else {
            gtk_label_set_ellipsize(widget, END);
        }
        gtk_widget_set_can_focus(widget, 0);
        gtk_widget_set_can_target(widget, 0);
        widget
    }
}

extern "C" fn clicked(button: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    // SAFETY: the button that tells, whose name is the key of what it is.
    let key = unsafe { text(gtk_widget_get_name(button)) };
    emit(Event::Heard(key));
}

unsafe fn set(widget: Ptr, heard: &Heard) {
    let words = name(&called(heard).replace('\0', ""));
    // SAFETY: a live widget of the kind `made` gave it.
    unsafe {
        gtk_widget_set_name(widget, name(&heard.key).as_ptr());
        if !pressed_as(heard.part) {
            gtk_label_set_text(widget, words.as_ptr());
            return;
        }
        let mut value: Value = [0; 3];
        gtk_accessible_property_init_value(LABEL, &mut value);
        g_value_set_string(&mut value, words.as_ptr());
        gtk_accessible_update_property_value(widget, 1, &LABEL, &value);
        g_value_unset(&mut value);
    }
}

impl View {
    /// Whether anybody hears what is told of the window: a screen reader
    /// runs.
    pub fn is_heard(self) -> bool {
        runs()
    }

    /// Tells what is in the window now. What was there before and is there
    /// still is the same thing to the system.
    pub fn tell(self, all: Vec<Heard>) {
        self.at(|s| {
            let scale = s.size.get().2.max(0.1);
            // SAFETY: widgets of this window, on the thread of its loop: each
            // is the layer's, which is the overlay's.
            unsafe {
                if s.reader.over.get().is_null() {
                    let over = gtk_fixed_new();
                    gtk_widget_set_opacity(over, 0.);
                    gtk_widget_set_can_target(over, 0);
                    gtk_widget_set_can_focus(over, 0);
                    gtk_overlay_add_overlay(s.overlay, over);
                    s.reader.over.set(over);
                }
                let over = s.reader.over.get();
                let mut before = s.reader.told.take();
                let mut now = Vec::with_capacity(all.len());
                for heard in all {
                    let [x, y, width, height] = heard.place.map(|n| f64::from(n) / scale);
                    let was = before.iter().position(|told| told.heard.key == heard.key && told.heard.part == heard.part).map(|k| before.swap_remove(k));
                    let widget = match &was {
                        Some(told) => told.widget,
                        None => {
                            let widget = made(&heard);
                            gtk_fixed_put(over, widget, x, y);
                            widget
                        }
                    };
                    if was.as_ref().is_none_or(|told| told.heard.place != heard.place) {
                        gtk_fixed_move(over, widget, x, y);
                        gtk_widget_set_size_request(widget, width.max(1.) as i32, height.max(1.) as i32);
                    }
                    if was.as_ref().is_none_or(|told| called(&told.heard) != called(&heard)) {
                        set(widget, &heard);
                    }
                    // GTK's own focus is the drawing's: what has the keyboard
                    // in it is said.
                    if heard.keys && was.as_ref().is_none_or(|told| !told.heard.keys) {
                        announce(s.area, &called(&heard), NOW);
                    }
                    now.push(Told { widget, heard });
                }
                before.into_iter().for_each(|told| gtk_fixed_remove(over, told.widget));
                s.reader.told.replace(now);
            }
        });
    }

    /// Has the screen reader say `words`: at once and in place of what it
    /// says where that is `now`, else after it.
    pub fn announce(self, words: &str, now: bool) {
        self.at(|s| announce(s.area, words, if now { NOW } else { AFTER }));
    }

    /// What a press by the system on what the window told of does: for tests.
    pub fn presses_heard(self, key: &str) -> bool {
        let there = self.at(|s| s.reader.told.borrow().iter().any(|told| told.heard.key == key && pressed_as(told.heard.part))).unwrap_or(false);
        if there {
            self.at(|_| emit(Event::Heard(key.to_owned())));
        }
        there
    }
}

fn announce(area: Ptr, words: &str, rank: i32) {
    // SAFETY: a live widget and a string for the call; GTK has it since 4.14.
    unsafe {
        if gtk_get_minor_version() >= 14 {
            gtk_accessible_announce(area, name(&words.replace('\0', "")).as_ptr(), rank);
        }
    }
}
