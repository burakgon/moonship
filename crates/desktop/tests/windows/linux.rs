//! What only GTK has to show of two windows: what it calls back is for the
//! window it was asked for, and for nobody once that closed.
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::process::Command;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use desktop::graphics::Target;
use desktop::window::{Dropped, Event, MenuItem, MouseKind, OptionKey, View, Window, choose_in_dock, dock_titles, open_with_app, reopen_app};

use super::{APP, DEVICE, Heard, MENUS, NEW_TAB, closes_in, letter, new_tab, open, open_to, until};

pub const CASES: &[(&str, fn())] = &[
    ("what_gtk_tells_is_for_the_window_it_is_told_of", what_gtk_tells_is_for_the_window_it_is_told_of),
    ("a_menu_is_answered_by_its_window", a_menu_is_answered_by_its_window),
    ("the_menu_is_made_as_it_opens", the_menu_is_made_as_it_opens),
    ("a_window_closes_in_the_middle_of_what_gtk_tells_it", a_window_closes_in_the_middle_of_what_gtk_tells_it),
    ("a_window_that_went_answers_with_nothing", a_window_that_went_answers_with_nothing),
    ("the_first_window_has_what_the_app_has_once", the_first_window_has_what_the_app_has_once),
    ("every_window_is_told_of_another_look", every_window_is_told_of_another_look),
    ("a_window_that_opens_while_the_app_runs_is_told_its_size", a_window_that_opens_while_the_app_runs_is_told_its_size),
];

pub const SHOWN: &[(&str, fn())] = &[
    ("each_window_shows_its_own_picture", each_window_shows_its_own_picture),
    ("a_window_put_away_is_there_again_as_it_was", a_window_put_away_is_there_again_as_it_was),
    ("a_window_says_that_it_is_minimized", a_window_says_that_it_is_minimized),
    ("a_window_shown_behind_another_leaves_it_the_keys", a_window_shown_behind_another_leaves_it_the_keys),
    ("a_window_that_closed_gives_its_memory_back", a_window_that_closed_gives_its_memory_back),
    ("a_window_goes_on_while_a_menu_of_another_is_open", a_window_goes_on_while_a_menu_of_another_is_open),
    ("a_folder_is_for_the_window_that_asked", a_folder_is_for_the_window_that_asked),
    ("a_paste_is_for_the_window_that_asked", a_paste_is_for_the_window_that_asked),
    ("words_that_have_a_look_are_offered_with_it_and_as_text", words_that_have_a_look_are_offered_with_it_and_as_text),
    ("pastes_keep_their_order_with_what_is_typed_between_them", pastes_keep_their_order_with_what_is_typed_between_them),
    ("a_question_to_the_clipboard_is_answered_by_its_number", a_question_to_the_clipboard_is_answered_by_its_number),
    ("a_picture_is_for_the_window_that_asked", a_picture_is_for_the_window_that_asked),
    ("the_keyboard_and_the_pointer_are_of_the_window_they_are_in", the_keyboard_and_the_pointer_are_of_the_window_they_are_in),
    ("a_window_closes_in_the_middle_of_what_a_person_does_in_it", a_window_closes_in_the_middle_of_what_a_person_does_in_it),
];

type Ptr = *mut c_void;

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> Ptr;
    fn dlsym(library: Ptr, name: *const c_char) -> Ptr;
    fn mallopt(what: i32, value: i32) -> i32;
}

/// A function of GTK's, or of a library it brings along.
fn function(name: &CStr) -> Ptr {
    static GTK: OnceLock<usize> = OnceLock::new();
    // SAFETY: terminated names; the library is never closed.
    let found = unsafe {
        let gtk = *GTK.get_or_init(|| dlopen(c"libgtk-4.so.1".as_ptr(), 1) as usize);
        dlsym(gtk as Ptr, name.as_ptr())
    };
    assert!(!found.is_null(), "GTK has no {name:?}");
    found
}

macro_rules! gtk {
    ($($name:ident($($arg:ident: $kind:ty),*) $(-> $out:ty)?;)+) => {$(
        #[allow(non_snake_case, clippy::too_many_arguments)]
        unsafe fn $name($($arg: $kind),*) $(-> $out)? {
            let name = CString::new(stringify!($name)).unwrap();
            // SAFETY: declared here as GTK has it; the rest is the caller's.
            unsafe { std::mem::transmute::<Ptr, unsafe extern "C" fn($($kind),*) $(-> $out)?>(function(&name))($($arg),*) }
        }
    )+};
}

gtk!(
    g_main_context_iteration(context: Ptr, wait: i32) -> i32;
    g_timeout_add(ms: u32, call: extern "C" fn(Ptr) -> i32, data: Ptr) -> u32;
    g_source_remove(source: u32) -> i32;
    g_type_name(kind: usize) -> *const c_char;
    g_object_unref(object: Ptr);
    g_menu_model_get_n_items(menu: Ptr) -> i32;
    g_menu_model_get_item_link(menu: Ptr, at: i32, link: *const c_char) -> Ptr;
    g_menu_model_get_item_attribute_value(menu: Ptr, at: i32, attribute: *const c_char, kind: Ptr) -> Ptr;
    g_variant_get_string(value: Ptr, length: *mut usize) -> *const c_char;
    g_variant_unref(value: Ptr);
    g_object_notify(object: Ptr, property: *const c_char);
    g_object_class_find_property(class: Ptr, name: *const c_char) -> Ptr;
    g_object_get_property(object: Ptr, name: *const c_char, value: *mut Value);
    g_object_set_property(object: Ptr, name: *const c_char, value: *const Value);
    g_list_model_get_n_items(list: Ptr) -> u32;
    g_list_model_get_item(list: Ptr, at: u32) -> Ptr;
    g_value_init(value: *mut Value, kind: usize) -> *mut Value;
    g_value_set_string(value: *mut Value, text: *const c_char);
    g_value_set_boolean(value: *mut Value, is: i32);
    g_value_set_enum(value: *mut Value, number: i32);
    g_bytes_new(data: *const u8, len: usize) -> Ptr;
    gtk_settings_get_default() -> Ptr;
    gtk_window_get_toplevels() -> Ptr;
    gtk_window_get_title(window: Ptr) -> *const c_char;
    gtk_window_get_child(window: Ptr) -> Ptr;
    gtk_window_close(window: Ptr);
    gtk_window_is_active(window: Ptr) -> i32;
    gtk_native_get_surface(native: Ptr) -> Ptr;
    gtk_native_get_renderer(native: Ptr) -> Ptr;
    gtk_widget_get_first_child(widget: Ptr) -> Ptr;
    gtk_widget_get_next_sibling(widget: Ptr) -> Ptr;
    gtk_widget_get_mapped(widget: Ptr) -> i32;
    gtk_widget_get_width(widget: Ptr) -> i32;
    gtk_widget_get_height(widget: Ptr) -> i32;
    gtk_widget_get_clipboard(widget: Ptr) -> Ptr;
    gtk_widget_observe_controllers(widget: Ptr) -> Ptr;
    gtk_widget_activate_action_variant(widget: Ptr, name: *const c_char, argument: Ptr) -> i32;
    gtk_popover_menu_get_menu_model(menu: Ptr) -> Ptr;
    gtk_widget_paintable_new(widget: Ptr) -> Ptr;
    gtk_snapshot_new() -> Ptr;
    gtk_snapshot_free_to_node(snapshot: Ptr) -> Ptr;
    gdk_paintable_snapshot(paintable: Ptr, snapshot: Ptr, width: f64, height: f64);
    gsk_renderer_render_texture(renderer: Ptr, node: Ptr, viewport: Ptr) -> Ptr;
    gsk_render_node_unref(node: Ptr);
    gdk_texture_get_width(texture: Ptr) -> i32;
    gdk_texture_get_height(texture: Ptr) -> i32;
    gdk_texture_download(texture: Ptr, data: *mut u8, stride: usize);
    gdk_memory_texture_new(width: i32, height: i32, format: i32, bytes: Ptr, stride: usize) -> Ptr;
    gdk_clipboard_set_texture(clipboard: Ptr, texture: Ptr);
    gdk_clipboard_get_formats(clipboard: Ptr) -> Ptr;
    gdk_content_formats_contain_mime_type(formats: Ptr, mime: *const c_char) -> i32;
    gdk_content_formats_contain_gtype(formats: Ptr, kind: usize) -> i32;
    gdk_display_get_default() -> Ptr;
    gdk_x11_display_get_screen(display: Ptr) -> Ptr;
    gdk_x11_screen_get_window_manager_name(screen: Ptr) -> *const c_char;
    gdk_x11_surface_get_xid(surface: Ptr) -> u64;
    gdk_x11_display_get_xdisplay(display: Ptr) -> Ptr;
    XInternAtom(display: Ptr, name: *const c_char, there: i32) -> u64;
    XChangeProperty(display: Ptr, window: u64, property: u64, kind: u64, bits: i32, how: i32, data: *const u64, count: i32) -> i32;
    XFlush(display: Ptr) -> i32;
);

#[repr(C)]
struct Value {
    kind: usize,
    data: [u64; 2],
}

/// `G_TYPE_BOOLEAN` and `G_TYPE_STRING`.
const BOOLEAN: usize = 20;
const STRING: usize = 64;

/// `M_PERTURB`: what is freed is overwritten.
const OVERWRITE: i32 = -6;

/// A folder of this process's own for what is remembered, the end of it
/// where GTK complains or uses what is gone, and GTK's own dialogs, which
/// are windows of this process too.
pub fn private_home() {
    // SAFETY: the process has no other thread yet.
    unsafe {
        mallopt(OVERWRITE, 0xa5);
        std::env::set_var("XDG_STATE_HOME", home());
        std::env::set_var("G_DEBUG", "fatal-criticals");
        std::env::set_var("GDK_DEBUG", "no-portals");
    }
}

fn home() -> PathBuf {
    std::env::temp_dir().join(format!("moonship-windows-{}", std::process::id()))
}

/// Where the crate writes the pictures that are pasted.
fn pictures() -> PathBuf {
    std::env::temp_dir().join(format!("moonship-pictures-{}", std::process::id()))
}

pub fn end(code: i32) -> ! {
    for folder in [home(), pictures()] {
        let _ = std::fs::remove_dir_all(folder);
    }
    desktop::leave(code)
}

/// Lets the main loop do for this long what there is to do.
pub fn turn(time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        // SAFETY: the main thread's own loop.
        if unsafe { g_main_context_iteration(null_mut(), 0) } == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn on_x11() -> bool {
    // SAFETY: the display the App opened.
    kind(unsafe { gdk_display_get_default() }) == "GdkX11Display"
}

/// Whether the display is one that nobody has windows on: an X server
/// without a window manager, as Xvfb is.
pub fn nobody_is_at_work() -> bool {
    // SAFETY: the display the App opened, on X11; the name is GTK's.
    on_x11() && unsafe { CStr::from_ptr(gdk_x11_screen_get_window_manager_name(gdk_x11_display_get_screen(gdk_display_get_default()))) } == c"unknown"
}

/// What GTK calls the type of an object.
fn kind(object: Ptr) -> String {
    // SAFETY: a live object, which begins with its class, and that with its
    // type.
    unsafe { CStr::from_ptr(g_type_name(**object.cast::<*const usize>())) }.to_string_lossy().into_owned()
}

/// What is in one of GTK's lists, which has it for as long as it is there.
fn items(list: Ptr) -> Vec<Ptr> {
    // SAFETY: a live list, whose items are given with a reference each.
    unsafe {
        let all: Vec<_> = (0..g_list_model_get_n_items(list)).map(|at| g_list_model_get_item(list, at)).collect();
        all.iter().for_each(|item| g_object_unref(*item));
        all
    }
}

/// GTK's own window, by its title.
fn titled(title: &str) -> Option<Ptr> {
    // SAFETY: the main thread's windows; a title is read at once.
    let is = |window: &Ptr| unsafe {
        let shown = gtk_window_get_title(*window);
        !shown.is_null() && CStr::from_ptr(shown).to_str() == Ok(title)
    };
    items(unsafe { gtk_window_get_toplevels() }).into_iter().find(is)
}

fn native(title: &str) -> Ptr {
    titled(title).unwrap_or_else(|| panic!("no window is called {title}"))
}

/// What the window has of this type: what it is drawn in, or its menus.
fn parts(title: &str, of: &str) -> Vec<Ptr> {
    // SAFETY: a live window, and the widgets in it.
    let mut next = unsafe { gtk_widget_get_first_child(gtk_window_get_child(native(title))) };
    let mut all = Vec::new();
    while !next.is_null() {
        if kind(next) == of {
            all.push(next);
        }
        // SAFETY: as above.
        next = unsafe { gtk_widget_get_next_sibling(next) };
    }
    all
}

fn area(title: &str) -> Ptr {
    parts(title, "GtkGLArea")[0]
}

/// What hears for the window what GTK has of this type.
fn controller(title: &str, of: &str) -> Ptr {
    // SAFETY: a live widget, which has its controllers without this list.
    unsafe {
        let list = gtk_widget_observe_controllers(area(title));
        let found = items(list).into_iter().find(|controller| kind(*controller) == of).unwrap();
        g_object_unref(list);
        found
    }
}

/// GTK's own way to tell of a signal, with what that takes, and for one that
/// answers with a place for the answer.
fn tell() -> unsafe extern "C" fn(Ptr, *const c_char, ...) {
    // SAFETY: declared here as GTK has it.
    unsafe { std::mem::transmute(function(c"g_signal_emit_by_name")) }
}

fn words(text: &CStr) -> Value {
    let mut value = Value { kind: 0, data: [0; 2] };
    // SAFETY: an empty value, made one of text, which it copies.
    unsafe {
        g_value_init(&mut value, STRING);
        g_value_set_string(&mut value, text.as_ptr());
    }
    value
}

/// Chooses what is called this in a menu the window has, as a press on its
/// row does: whether there is any.
fn choose(title: &str, action: &str) -> bool {
    let action = CString::new(action).unwrap();
    let within = [native(title)].into_iter().chain(parts(title, "GtkPopoverMenu"));
    // SAFETY: a live window and its live menus.
    within.into_iter().any(|widget| unsafe { gtk_widget_activate_action_variant(widget, action.as_ptr(), null_mut()) } != 0)
}

fn what_gtk_tells_is_for_the_window_it_is_told_of() {
    let heard = Heard::default();
    let _windows = (open("one", &heard), open("other", &heard));
    let mut answer = 0i32;
    let answer = &raw mut answer;
    for (title, still, x) in [("one", "other", 10f64), ("other", "one", 20.), ("one", "other", 30.)] {
        let text = words(c"words");
        // SAFETY: each signal with what it takes.
        unsafe {
            let keys = controller(title, "GtkEventControllerKey");
            tell()(keys, c"key-pressed".as_ptr(), u32::from('a'), 38u32, 0u32, answer);
            tell()(keys, c"key-released".as_ptr(), u32::from('a'), 38u32, 0u32);
            let pointer = controller(title, "GtkEventControllerMotion");
            tell()(pointer, c"motion".as_ptr(), x, 8f64);
            let buttons = controller(title, "GtkGestureClick");
            tell()(buttons, c"pressed".as_ptr(), 1i32, x, 8f64);
            tell()(buttons, c"released".as_ptr(), 1i32, x, 8f64);
            tell()(controller(title, "GtkEventControllerScroll"), c"scroll".as_ptr(), 0f64, 1f64, answer);
            tell()(pointer, c"leave".as_ptr());
            tell()(controller(title, "GtkDropTarget"), c"drop".as_ptr(), &raw const text, x, 8f64, answer);
            tell()(native(title), c"close-request".as_ptr(), answer);
            g_object_notify(native(title), c"is-active".as_ptr());
        }
        let pixels = 2. * x;
        assert_eq!(heard.of(title), [
            "key a".into(),
            "Some(Up) a".into(),
            format!("moved {pixels}"),
            format!("down {pixels}"),
            format!("up {pixels}"),
            format!("scroll {pixels}"),
            "left".into(),
            format!("drop {{ items: [text(\"words\")], x: {pixels:?}, y: 16.0 }}"),
            "close".into(),
            "focus(false)".into(),
        ]);
        assert_eq!(heard.of(still), [""; 0]);
    }
}

/// The numbers furthest from none that a row can stand for.
const FAR: [isize; 2] = [i32::MIN as isize, i32::MAX as isize];

fn rows() -> Vec<MenuItem> {
    FAR.map(|number| MenuItem::Choice(number.to_string(), number)).into()
}

fn a_menu_is_answered_by_its_window() {
    let heard = Heard::default();
    let windows = [open("one", &heard), open("other", &heard)];
    for window in &windows {
        window.view().set_menus(MENUS).unwrap();
        window.view().open_main_menu();
        window.view().pop_up_menu_at(rows(), 20., 20.);
    }
    for (title, still) in [("one", "other"), ("other", "one"), ("one", "other")] {
        assert!(choose(title, "win.cmd-7") && choose(title, "ctx.cmd-n2147483648") && choose(title, "ctx.cmd-2147483647"));
        assert_eq!(heard.of(title), ["command(7)", "command(-2147483648)", "command(2147483647)"]);
        assert_eq!(heard.of(still), [""; 0]);
    }
}

/// What the rows of a menu say, those of its sections and pages among them.
fn labels(menu: Ptr) -> Vec<String> {
    let mut all = Vec::new();
    // SAFETY: a live menu; what is asked of it is given with a reference.
    unsafe {
        for at in 0..g_menu_model_get_n_items(menu) {
            let label = g_menu_model_get_item_attribute_value(menu, at, c"label".as_ptr(), null_mut());
            if !label.is_null() {
                all.push(CStr::from_ptr(g_variant_get_string(label, null_mut())).to_string_lossy().into_owned());
                g_variant_unref(label);
            }
            for link in [c"section", c"submenu"] {
                let linked = g_menu_model_get_item_link(menu, at, link.as_ptr());
                if !linked.is_null() {
                    all.extend(labels(linked));
                    g_object_unref(linked);
                }
            }
        }
    }
    all
}

/// GTK keeps for good what it makes of a menu, so that there is none until it
/// is asked for, however often what it is to say has changed before.
fn the_menu_is_made_as_it_opens() {
    let heard = Heard::default();
    let one = open("one", &heard);
    let view = one.view();
    // SAFETY: a live menu, as each is in turn.
    let menus = || parts("one", "GtkPopoverMenu").into_iter().map(|menu| labels(unsafe { gtk_popover_menu_get_menu_model(menu) })).collect::<Vec<_>>();
    view.set_menus(MENUS).unwrap();
    for title in ["New Work", "New Page"] {
        view.retitle(NEW_TAB, title).unwrap();
    }
    view.check(NEW_TAB, true).unwrap();
    assert_eq!(menus(), [[""; 0]; 0]);
    view.open_main_menu();
    assert_eq!(menus(), [["New Page"]]);
    // What changes under it is there the next time.
    view.retitle(NEW_TAB, "New Work").unwrap();
    assert_eq!(menus(), [["New Page"]]);
    view.open_main_menu();
    view.open_main_menu();
    assert_eq!(menus(), [["New Work"]]);
}

fn a_window_closes_in_the_middle_of_what_gtk_tells_it() {
    // SAFETY: each signal with what it takes.
    let told = |of: &'static str, signal: &'static CStr| {
        move |_: View| unsafe {
            let (mut answer, text) = (0i32, words(c"words"));
            let answer = &raw mut answer;
            match signal.to_str().unwrap() {
                "close-request" => tell()(native("one"), signal.as_ptr(), answer),
                "notify" => g_object_notify(native("one"), c"is-active".as_ptr()),
                "key-pressed" => tell()(controller("one", of), signal.as_ptr(), u32::from('a'), 38u32, 0u32, answer),
                "key-released" => tell()(controller("one", of), signal.as_ptr(), u32::from('a'), 38u32, 0u32),
                "pressed" | "released" => tell()(controller("one", of), signal.as_ptr(), 1i32, 10f64, 8f64),
                "motion" => tell()(controller("one", of), signal.as_ptr(), 10f64, 8f64),
                "leave" => tell()(controller("one", of), signal.as_ptr()),
                "scroll" => tell()(controller("one", of), signal.as_ptr(), 0f64, 1f64, answer),
                "drop" => tell()(controller("one", of), signal.as_ptr(), &raw const text, 10f64, 8f64, answer),
                signal => panic!("what does {signal} take?"),
            }
        }
    };
    let menu = |action: &'static str| {
        move |window: View| {
            window.set_menus(MENUS).unwrap();
            window.open_main_menu();
            window.pop_up_menu_at(rows(), 20., 20.);
            choose("one", action);
        }
    };
    closes_in(&[
        ("close", &told("", c"close-request")),
        ("focus(false)", &told("", c"notify")),
        ("key a", &told("GtkEventControllerKey", c"key-pressed")),
        ("Some(Up) a", &told("GtkEventControllerKey", c"key-released")),
        ("down 20", &told("GtkGestureClick", c"pressed")),
        ("up 20", &told("GtkGestureClick", c"released")),
        ("moved 20", &told("GtkEventControllerMotion", c"motion")),
        ("left", &told("GtkEventControllerMotion", c"leave")),
        ("scroll 0", &told("GtkEventControllerScroll", c"scroll")),
        ("drop { items: [text(\"words\")], x: 20.0, y: 16.0 }", &told("GtkDropTarget", c"drop")),
        ("command(7)", &menu("win.cmd-7")),
        ("command(2147483647)", &menu("ctx.cmd-2147483647")),
        ("command(7)", &|window| {
            window.set_menus(MENUS).unwrap();
            window.key(&new_tab()).unwrap();
        }),
    ]);
}

fn a_window_that_went_answers_with_nothing() {
    let heard = Heard::default();
    let one = open("one", &heard);
    let other = open("other", &heard);
    let (view, waker) = (one.view(), one.view().waker());
    let drawable = view.next_drawable().unwrap();
    let frame = DEVICE.with(|device| device.frame(Target::Borrowed(drawable.texture()), [0.; 4], |_| {}).unwrap());
    drop(one);
    for refused in [
        view.browser("list").map(drop),
        view.set_menus(MENUS),
        view.menus().map(drop),
        view.serve(DOCK, false),
        view.retitle(7, "New Terminal"),
        view.check(7, true),
        view.choose_files("Choose", "Open", false),
        view.choose_folder("Choose", "Open"),
        view.compose("´", 1),
        view.commit("words"),
        view.key(&letter("a")),
        view.key(&new_tab()),
        view.key_equivalent(&new_tab()).map(drop),
        view.mouse(MouseKind::Down, 0, 1., 1., 0, 1),
        view.scroll(0, 1, false, 1., 1.),
        view.paste("words"),
        view.paste_picture(&[]),
        view.set_pasteboard_text("words"),
    ] {
        assert!(refused.is_err());
    }
    drawable.present(&frame);
    view.request_frame();
    waker.wake();
    view.waker().wake();
    view.set_size(500., 400.);
    view.set_text_cursor(1, 2, 3, 4);
    view.set_window_title("one");
    view.tool_tip(Some("Close"));
    view.set_window_appearance(Some(true)).unwrap();
    view.bring_forward();
    view.minimize();
    view.toggle_maximize();
    view.close_window();
    view.place_main_menu(1, 2, 3, 4);
    view.open_main_menu();
    view.set_option(OptionKey::Alt);
    view.take_every_key(true);
    view.enter_full_screen();
    view.exit_full_screen();
    view.fail_full_screen();
    view.set_desktop_commands(true, true);
    view.pop_up_menu(rows());
    view.pop_up_menu_at(rows(), 1., 1.);
    view.copy();
    view.pretend_drop(vec![Dropped::Text("words".into())], 1., 1.);
    view.focus(true);
    view.visible(true);
    view.leave();
    view.pretend_layout("us");
    view.use_private_pasteboard("").unwrap();
    view.release_private_pasteboard();
    view.cancel_paste();
    view.read_paste();
    view.ask_pasteboard(true);
    assert!(view.next_drawable().is_none());
    assert_eq!((view.size(), view.text_cursor(), view.option()), ((0, 0, 1.), [0; 4], OptionKey::default()));
    assert_eq!((view.window_title(), view.menu_title(7), view.held_tip(), view.private_pasteboard_text(), view.pending_paste()), Default::default());
    assert!(!(view.put_tip_away() || view.on_screen() || view.maximized() || view.checked(7) || view.claim_opening_paste()));
    assert!(!(view.move_window() || view.title_bar_press(1)));
    turn(Duration::from_millis(50));
    assert_eq!((heard.of("one"), heard.of("other")), (vec![], vec![]));
    assert_eq!(other.view().size(), (800, 600, 2.));
}

const DOCK: &[MenuItem] = MENUS[0].items;

fn the_first_window_has_what_the_app_has_once() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    let badge = |label| APP.with(|app| app.set_badge(label)).unwrap();
    badge(Some("3"));
    assert!(titled("(3) one").is_some() && titled("other").is_some());
    one.view().serve(DOCK, false).unwrap();
    assert_eq!(dock_titles(), ["New Tab"]);
    choose_in_dock("New Tab").unwrap();
    open_with_app(&["/one"]).unwrap();
    assert_eq!((heard.of("one"), heard.of("other")), (vec!["command(7)".into(), "open(\"/one\")".into()], vec![]));
    drop(one);
    open_with_app(&["/other"]).unwrap();
    reopen_app().unwrap();
    assert_eq!(heard.of("other"), ["open(\"/other\")", "reopen"]);
    badge(Some("4"));
    assert!(titled("(4) other").is_some());
    drop(other);
    // With no window there is nobody to tell.
    badge(None);
    open_with_app(&["/nobody"]).unwrap();
    assert!(dock_titles().is_empty() && choose_in_dock("New Tab").is_err());
}

/// Has GTK hear of the desktop that it is dark now, or light.
fn the_desktop_turns(dark: bool) {
    let mut value = Value { kind: 0, data: [0; 2] };
    // SAFETY: GTK's settings, which begin with their class, and a value of
    // the type that the one of them has.
    unsafe {
        let settings = gtk_settings_get_default();
        let mut name = c"gtk-interface-color-scheme".as_ptr();
        if g_object_class_find_property(*settings.cast::<Ptr>(), name).is_null() {
            // GTK before 4.20.
            name = c"gtk-application-prefer-dark-theme".as_ptr();
            g_value_init(&mut value, BOOLEAN);
            g_value_set_boolean(&mut value, dark.into());
        } else {
            g_object_get_property(settings, name, &mut value);
            g_value_set_enum(&mut value, if dark { 2 } else { 3 });
        }
        g_object_set_property(settings, name, &value);
    }
}

fn every_window_is_told_of_another_look() {
    let heard = Heard::default();
    let (_one, other) = (open("one", &heard), open("other", &heard));
    let told = || {
        let heard = std::mem::take(&mut *heard.0.borrow_mut());
        ["one", "other"].map(|name| heard.iter().any(|(of, _, event)| *of == name && *event == Event::Appearance))
    };
    let dark = APP.with(|app| app.dark()).unwrap();
    for look in [Some(!dark), Some(dark), None] {
        APP.with(|app| app.set_appearance(look)).unwrap();
        assert_eq!((told(), APP.with(|app| app.dark())), ([true; 2], Ok(look.unwrap_or(dark))));
    }
    for look in [!dark, dark] {
        the_desktop_turns(look);
        assert_eq!((told(), APP.with(|app| app.dark())), ([true; 2], Ok(look)));
    }
    // GTK's own parts have one look between all windows.
    other.view().set_window_appearance(Some(!dark)).unwrap();
    other.view().set_window_appearance(None).unwrap();
}

extern "C" fn end_the_loop(_: Ptr) -> i32 {
    APP.with(|app| app.terminate());
    1
}

/// The one test that runs the App's loop, which is gone once it ended.
fn a_window_that_opens_while_the_app_runs_is_told_its_size() {
    let heard = Heard::default();
    let (ears, second) = (heard.clone(), RefCell::<Option<Window>>::default());
    let one = open_to("one", &heard, move |view, event| {
        if *event == Event::Wake {
            // It opens in the middle of the first one's event, and the loop
            // ends in the next.
            if second.borrow().is_none() {
                *second.borrow_mut() = Some(open("other", &ears));
                view.waker().wake();
            } else {
                APP.with(|app| app.terminate());
            }
        }
    });
    let size = |name| heard.0.borrow().iter().find(|(of, ..)| *of == name).map(|(.., event)| event.clone());
    assert_eq!(size("one"), None);
    one.view().waker().wake();
    // SAFETY: the main thread's own loop, which ends after a while where no
    // window hears that it is to.
    let late = unsafe { g_timeout_add(10_000, end_the_loop, null_mut()) };
    APP.with(|app| app.run());
    // SAFETY: it is there until now.
    unsafe { g_source_remove(late) };
    let told = Some(Event::Resized { width: 800, height: 600, scale: 2. });
    assert_eq!((size("one"), size("other")), (told.clone(), told));
}

/// Opens a window that draws itself full of this color, and shows it.
fn show(name: &'static str, heard: &Heard, color: [f64; 4]) -> Window {
    let window = open_to(name, heard, move |view, event| {
        if *event == Event::Frame
            && let Some(drawable) = view.next_drawable()
        {
            let frame = DEVICE.with(|device| device.frame(Target::Borrowed(drawable.texture()), color, |_| {})).unwrap();
            drawable.present(&frame);
            frame.commit();
        }
    });
    window.show();
    assert!(until(|| shows(name) == Some(color)), "{name} shows {:?}", shows(name));
    window
}

const RED: [f64; 4] = [1., 0., 0., 1.];
const BLUE: [f64; 4] = [0., 0., 1., 1.];

/// Without what the display says by itself of a window that shows: that it
/// has the keyboard, and what the pointer does wherever it rests.
fn but_the_displays(mut heard: Vec<String>) -> Vec<String> {
    heard.retain(|event| !["focus", "moved", "left"].iter().any(|own| event.starts_with(own)));
    heard
}

/// The color in the middle of what GTK shows of the window: none before it
/// shows any.
fn shows(title: &str) -> Option<[f64; 4]> {
    let (window, area) = (native(title), area(title));
    // SAFETY: a live window; what is made here is given back.
    unsafe {
        let (width, height) = (gtk_widget_get_width(area), gtk_widget_get_height(area));
        if gtk_widget_get_mapped(area) == 0 || width == 0 || height == 0 {
            return None;
        }
        let (picture, snapshot) = (gtk_widget_paintable_new(area), gtk_snapshot_new());
        gdk_paintable_snapshot(picture, snapshot, width.into(), height.into());
        let node = gtk_snapshot_free_to_node(snapshot);
        g_object_unref(picture);
        if node.is_null() {
            return None;
        }
        let texture = gsk_renderer_render_texture(gtk_native_get_renderer(window), node, null_mut());
        gsk_render_node_unref(node);
        let (width, height) = (gdk_texture_get_width(texture) as usize, gdk_texture_get_height(texture) as usize);
        let mut pixels = vec![0; 4 * width * height];
        gdk_texture_download(texture, pixels.as_mut_ptr(), 4 * width);
        g_object_unref(texture);
        let middle = 4 * (height / 2 * width + width / 2);
        let [blue, green, red, alpha] = [0, 1, 2, 3].map(|at| f64::from(pixels[middle + at]) / 255.);
        Some([red, green, blue, alpha])
    }
}

fn each_window_shows_its_own_picture() {
    let heard = Heard::default();
    let (one, other) = (show("one", &heard, RED), show("other", &heard, BLUE));
    assert_eq!((shows("one"), shows("other")), (Some(RED), Some(BLUE)));
    assert!(one.view().on_screen() && other.view().on_screen());
    // One of another size, while the other one draws as well.
    one.view().set_size(300., 200.);
    for (window, title) in [(&one, "one"), (&other, "other"), (&one, "one")] {
        heard.0.borrow_mut().clear();
        window.view().request_frame();
        assert_eq!(but_the_displays(heard.once(title, "frame")), ["frame"]);
    }
    assert_eq!((shows("one"), shows("other")), (Some(RED), Some(BLUE)));
    heard.0.borrow_mut().clear();
    drop(one);
    other.view().request_frame();
    assert_eq!(but_the_displays(heard.once("other", "frame")), ["frame"]);
    assert_eq!(shows("other"), Some(BLUE));
    // One that closes is not told that it went off the screen either.
    assert_eq!(heard.of("one"), [""; 0]);
}

/// As the main window is closed while others are open: it is out of sight,
/// goes on hearing what it is woken for, and comes back as it was.
fn a_window_put_away_is_there_again_as_it_was() {
    let heard = Heard::default();
    let (one, other) = (show("one", &heard, RED), show("other", &heard, BLUE));
    let size = one.view().size();
    heard.0.borrow_mut().clear();
    one.view().put_away();
    assert!(but_the_displays(heard.once("one", "visible")).contains(&"visible(false)".to_owned()));
    assert!(!one.view().on_screen() && other.view().on_screen() && shows("one").is_none());
    one.view().waker().wake();
    assert_eq!(but_the_displays(heard.once("one", "wake")), ["wake"]);
    one.view().bring_forward();
    assert!(but_the_displays(heard.once("one", "visible")).contains(&"visible(true)".to_owned()));
    assert!(until(|| shows("one") == Some(RED)));
    assert_eq!((one.view().size(), shows("other")), (size, Some(BLUE)));
}

/// Says of the window what a window manager does as it is minimized, or as it
/// is back.
fn minimize(title: &str, on: bool) {
    // SAFETY: a shown window, on X11; the atom is read at once.
    unsafe {
        let display = gdk_x11_display_get_xdisplay(gdk_display_get_default());
        let window = gdk_x11_surface_get_xid(gtk_native_get_surface(native(title)));
        let [state, kind, hidden] = [c"_NET_WM_STATE", c"ATOM", c"_NET_WM_STATE_HIDDEN"].map(|name| XInternAtom(display, name.as_ptr(), 0));
        // PropModeReplace.
        XChangeProperty(display, window, state, kind, 32, 0, &hidden, on.into());
        XFlush(display);
    }
}

/// It is out of sight then, as one that was put away, and goes on.
fn a_window_says_that_it_is_minimized() {
    let heard = Heard::default();
    let (one, other) = (show("one", &heard, RED), show("other", &heard, BLUE));
    heard.0.borrow_mut().clear();
    for on in [true, false] {
        minimize("one", on);
        assert!(but_the_displays(heard.once("one", "visible")).contains(&format!("visible({})", !on)));
        assert_eq!((one.view().minimized(), one.view().on_screen()), (on, !on));
        assert!(!other.view().minimized() && other.view().on_screen());
    }
    assert!(!heard.of("other").iter().any(|event| event.starts_with("visible")));
}

/// As windows come back at the start: each is seen, and the keys stay.
fn a_window_shown_behind_another_leaves_it_the_keys() {
    let heard = Heard::default();
    let one = show("one", &heard, RED);
    one.view().bring_forward();
    assert!(until(|| active("one")));
    let other = open_to("other", &heard, |view, event| {
        if *event == Event::Frame
            && let Some(drawable) = view.next_drawable()
        {
            let frame = DEVICE.with(|device| device.frame(Target::Borrowed(drawable.texture()), BLUE, |_| {})).unwrap();
            drawable.present(&frame);
            frame.commit();
        }
    });
    other.view().show_behind(one.view());
    assert!(until(|| shows("other") == Some(BLUE)));
    turn(Duration::from_millis(200));
    assert!(active("one") && !active("other") && other.view().on_screen());
    // Later it gets them as any other.
    other.view().bring_forward();
    assert!(until(|| active("other") && !active("one")));
}

/// The memory of this process that is nobody else's, in megabytes.
fn memory() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let own = status.lines().find_map(|line| line.strip_prefix("RssAnon:")).unwrap();
    own.trim().trim_end_matches(" kB").parse::<usize>().unwrap() / 1024
}

fn a_window_that_closed_gives_its_memory_back() {
    let heard = Heard::default();
    let _one = show("one", &heard, RED);
    let large = || {
        let window = show("other", &heard, BLUE);
        window.view().set_size(1600., 1200.);
        assert!(until(|| shows("other") == Some(BLUE)));
        turn(Duration::from_millis(200));
        window
    };
    // The C library keeps blocks as large as it has seen freed before: what
    // it keeps of this one the next would find there, and leave again.
    drop(large());
    turn(Duration::from_millis(200));
    let alone = memory();
    let other = large();
    let both = memory();
    drop(other);
    assert!(until(|| memory() < alone.midpoint(both)), "{alone} MB with one window, {both} with two, {} after", memory());
}

/// Whether the window has a menu open.
fn menu(title: &str) -> bool {
    // SAFETY: live menus of a live window.
    parts(title, "GtkPopoverMenu").into_iter().any(|menu| unsafe { gtk_widget_get_mapped(menu) } != 0)
}

fn a_window_goes_on_while_a_menu_of_another_is_open() {
    let heard = Heard::default();
    let (one, other) = (show("one", &heard, RED), show("other", &heard, BLUE));
    other.view().set_menus(MENUS).unwrap();
    one.view().pop_up_menu_at(rows(), 20., 20.);
    assert!(until(|| menu("one")));
    for (window, title) in [(&other, "other"), (&one, "one")] {
        heard.0.borrow_mut().clear();
        window.view().key(&letter("a")).unwrap();
        window.view().request_frame();
        assert_eq!(but_the_displays(heard.once(title, "frame")), ["key a", "frame"]);
    }
    // It closes as the other window opens one, and that as this does.
    for (window, title, still) in [(&other, "other", "one"), (&one, "one", "other")] {
        window.view().pop_up_menu_at(rows(), 20., 20.);
        assert!(until(|| menu(title)) && !menu(still), "{title}");
        assert!(choose(title, "ctx.cmd-2147483647"));
        assert_eq!((but_the_displays(heard.of(title)), but_the_displays(heard.of(still))), (vec!["command(2147483647)".into()], vec![]));
    }
    // A window closes under its open menu.
    drop(one);
    other.view().open_main_menu();
    assert!(until(|| menu("other")));
    other.view().open_main_menu();
    assert!(until(|| !menu("other")));
    drop(other);
    turn(Duration::from_millis(50));
}

fn a_folder_is_for_the_window_that_asked() {
    let heard = Heard::default();
    let (one, other) = (show("one", &heard, RED), show("other", &heard, BLUE));
    // SAFETY: the desktop's own dialog, a live window.
    let close = |title| unsafe { gtk_window_close(native(title)) };
    one.view().choose_folder("A Folder", "Open").unwrap();
    other.view().choose_files("Some Files", "Open", false).unwrap();
    assert!(until(|| titled("A Folder").is_some() && titled("Some Files").is_some()));
    // Each window goes on under its own.
    heard.0.borrow_mut().clear();
    for (window, title) in [(&one, "one"), (&other, "other")] {
        window.view().request_frame();
        assert_eq!(but_the_displays(heard.once(title, "frame")), ["frame"]);
    }
    let none = || Vec::<String>::new();
    close("Some Files");
    assert_eq!((but_the_displays(heard.once("other", "files")), but_the_displays(heard.of("one"))), (vec!["files([])".into()], none()));
    close("A Folder");
    assert_eq!((but_the_displays(heard.once("one", "folder")), but_the_displays(heard.of("other"))), (vec!["folder(none)".into()], none()));
    // The answer to one that closed meanwhile is nobody's.
    one.view().choose_folder("A Folder", "Open").unwrap();
    assert!(until(|| titled("A Folder").is_some()));
    drop(one);
    if titled("A Folder").is_some() {
        close("A Folder");
    }
    assert!(until(|| titled("A Folder").is_none()));
    turn(Duration::from_millis(50));
    assert_eq!((but_the_displays(heard.of("one")), but_the_displays(heard.of("other"))), (none(), none()));
}

fn a_paste_is_for_the_window_that_asked() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    other.view().set_pasteboard_text("words").unwrap();
    let pasted = "paste(\"words\")";
    one.view().read_paste();
    // What is typed meanwhile comes after it: in this window alone.
    one.view().key(&letter("a")).unwrap();
    other.view().key(&letter("b")).unwrap();
    assert_eq!(heard.of("other"), ["key b"]);
    assert_eq!(heard.once("one", "key a"), ["wake", pasted, "key a"]);
    one.view().read_paste();
    other.view().read_paste();
    assert_ne!(one.view().pending_paste(), other.view().pending_paste());
    assert_eq!(heard.once("one", pasted), ["wake", pasted]);
    assert_eq!(heard.once("other", pasted), ["wake", pasted]);
    // The answer to one that closed meanwhile is nobody's.
    one.view().read_paste();
    drop(one);
    other.view().read_paste();
    assert_eq!(heard.once("other", pasted), ["wake", pasted]);
    turn(Duration::from_millis(50));
    assert_eq!((heard.of("one"), heard.of("other")), (vec!["wake".to_owned()], vec![]));
}

/// A program that shows looks is offered them; a Terminal, a field and
/// whatever else takes text are given what was written.
fn words_that_have_a_look_are_offered_with_it_and_as_text() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    one.view().set_pasteboard_words("**words**", "<b>words</b>").unwrap();
    // SAFETY: the clipboard of a live widget, whose formats it holds.
    let offers = || unsafe {
        let formats = gdk_clipboard_get_formats(gtk_widget_get_clipboard(area("one")));
        (gdk_content_formats_contain_mime_type(formats, c"text/html".as_ptr()) != 0, gdk_content_formats_contain_gtype(formats, STRING) != 0)
    };
    assert_eq!(offers(), (true, true));
    let pasted = "paste(\"**words**\")";
    other.view().read_paste();
    assert_eq!(heard.once("other", pasted), ["wake", pasted]);
    one.view().set_pasteboard_text("words").unwrap();
    assert_eq!(offers(), (false, true));
}

fn pastes_keep_their_order_with_what_is_typed_between_them() {
    let heard = Heard::default();
    let one = open("one", &heard);
    one.view().set_pasteboard_text("words").unwrap();
    for typed in ["a", "b", "c"] {
        one.view().read_paste();
        one.view().key(&letter(typed)).unwrap();
    }
    let pasted = "paste(\"words\")";
    assert_eq!(heard.once("one", "key c"), ["wake", pasted, "key a", "wake", pasted, "key b", "wake", pasted, "key c"]);
    // One that is given up takes with it what waited.
    one.view().read_paste();
    one.view().key(&letter("a")).unwrap();
    one.view().read_paste();
    one.view().cancel_paste();
    one.view().key(&letter("b")).unwrap();
    turn(Duration::from_millis(50));
    assert_eq!(heard.of("one"), ["wake", "key b"]);
}

fn a_question_to_the_clipboard_is_answered_by_its_number() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    other.view().set_pasteboard_text("words").unwrap();
    let told = |asked: usize| format!("pasteboard {{ asked: {asked}, text: some(\"words\") }}");
    // What is typed meanwhile comes after it where that is asked for.
    let asked = one.view().ask_pasteboard(true);
    one.view().key(&letter("a")).unwrap();
    assert_eq!(heard.once("one", "key a"), [told(asked), "key a".into()]);
    let asked = other.view().ask_pasteboard(false);
    other.view().key(&letter("b")).unwrap();
    assert_eq!(heard.once("other", &told(asked)), ["key b".into(), told(asked)]);
    // One given up is not answered, one asked beside it is.
    let beside = one.view().ask_pasteboard(false);
    one.view().ask_pasteboard(true);
    one.view().cancel_paste();
    one.view().key(&letter("a")).unwrap();
    assert_eq!(heard.once("one", &told(beside)), ["key a".into(), told(beside)]);
    // The answer to one that closed meanwhile is nobody's.
    one.view().ask_pasteboard(true);
    drop(one);
    turn(Duration::from_millis(50));
    assert_eq!((heard.of("one"), heard.of("other")), (vec![], vec![]));
}

fn a_picture_is_for_the_window_that_asked() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    // SAFETY: a picture of one pixel, whose bytes GTK copies, and the
    // clipboard of a live widget, which keeps it.
    unsafe {
        let bytes = g_bytes_new([255u8; 4].as_ptr(), 4);
        let picture = gdk_memory_texture_new(1, 1, 0, bytes, 4);
        gdk_clipboard_set_texture(gtk_widget_get_clipboard(area("one")), picture);
        g_object_unref(picture);
    }
    let came = |name| heard.0.borrow().iter().any(|(of, _, event)| *of == name && matches!(event, Event::Picture(_)));
    other.view().read_paste();
    assert!(until(|| came("other")) && !came("one"));
    // What is typed meanwhile comes after it too.
    one.view().read_paste();
    one.view().key(&letter("a")).unwrap();
    let order = heard.once("one", "key a");
    assert!(matches!(&order[..], [wake, picture, _] if wake == "wake" && picture.starts_with("picture(")), "{order:?}");
    // One that closes before it is there, however far it has come.
    let pictures = || std::fs::read_dir(pictures()).unwrap().count();
    drop(one);
    for steps in 0..20 {
        let closes = open("closes", &heard);
        closes.view().read_paste();
        for _ in 0..steps {
            // SAFETY: the main thread's own loop, a step of it.
            unsafe { g_main_context_iteration(null_mut(), 0) };
        }
        let (waits, before) = (closes.view().pending_paste().is_some(), pictures());
        drop(closes);
        turn(Duration::from_millis(20));
        assert!(!waits || !came("closes") && pictures() == before, "{steps}");
        heard.0.borrow_mut().clear();
    }
}

fn run(program: &str, words: &[&str]) {
    let done = Command::new(program).args(words).status();
    assert!(done.is_ok_and(|status| status.success()), "{program} {words:?}");
}

/// Whether the window has the keyboard.
fn active(title: &str) -> bool {
    // SAFETY: a live window.
    unsafe { gtk_window_is_active(native(title)) != 0 }
}

/// Real keys and a real pointer, which GTK gives to a window as it does a
/// person's, on a keyboard with an accent that waits for its letter.
fn with_hands(test: impl FnOnce()) {
    assert!(on_x11(), "xdotool, which has the hands, is for X11 alone");
    run("setxkbmap", &["us", "-variant", "intl"]);
    test();
    run("setxkbmap", &["us"]);
}

fn the_keyboard_and_the_pointer_are_of_the_window_they_are_in() {
    with_hands(|| {
        let heard = Heard::default();
        let (one, other) = (show("one", &heard, RED), show("other", &heard, BLUE));
        // SAFETY: a live window, and its surface on X11.
        let id = |title| unsafe { gdk_x11_surface_get_xid(gtk_native_get_surface(native(title))) }.to_string();
        run("xdotool", &["windowmove", &id("other"), "500", "300"]);
        for (window, title, still, x) in [(&one, "one", "other", "60"), (&other, "other", "one", "70"), (&one, "one", "other", "80")] {
            window.view().bring_forward();
            assert!(until(|| active(title) && !active(still)));
            turn(Duration::from_millis(50));
            heard.0.borrow_mut().clear();
            run("xdotool", &["key", "a"]);
            assert_eq!(heard.once(title, "Some(Up) a"), ["key a", "Some(Up) a"]);
            run("xdotool", &["key", "dead_acute", "key", "e"]);
            let accent = heard.once(title, "Some(Up) e");
            assert!(accent.contains(&"key é".to_owned()) && accent.iter().any(|event| event.starts_with("marked")), "{accent:?}");
            run("xdotool", &["mousemove", "--window", &id(title), x, "40", "click", "1"]);
            let pressed = heard.once(title, "up");
            assert!(pressed.iter().any(|event| event.starts_with("down")), "{pressed:?}");
            // The other one hears at most that the pointer left it.
            assert!(heard.of(still).iter().all(|event| event == "left"));
        }
    });
}

/// GTK goes on after it told of something, with what the window had.
fn a_window_closes_in_the_middle_of_what_a_person_does_in_it() {
    let front = |window: View| {
        window.bring_forward();
        assert!(until(|| active("one")));
    };
    let does = |words: &'static [&'static str]| {
        move |window: View| {
            front(window);
            run("xdotool", words);
        }
    };
    let chooses = |words: &'static [&'static str]| {
        move |window: View| {
            front(window);
            window.pop_up_menu_at(rows(), 20., 20.);
            assert!(until(|| menu("one")));
            // By then it has the keyboard.
            turn(Duration::from_millis(100));
            run("xdotool", words);
        }
    };
    with_hands(|| {
        closes_in(&[
            ("visible(true)", &View::bring_forward),
            ("frame", &View::bring_forward),
            ("focus(true)", &View::bring_forward),
            ("key a", &does(&["key", "a"])),
            ("Some(Up) a", &does(&["key", "a"])),
            ("marked { text: \"'\"", &does(&["key", "dead_acute", "key", "e"])),
            ("marked { text: \"\"", &does(&["key", "dead_acute", "key", "e"])),
            ("key é", &does(&["key", "dead_acute", "key", "e"])),
            ("moved", &does(&["mousemove", "100", "100", "mousemove", "120", "120"])),
            ("down", &does(&["mousemove", "100", "100", "click", "1"])),
            ("up", &does(&["mousemove", "100", "100", "click", "1"])),
            ("scroll", &does(&["mousemove", "100", "100", "click", "5"])),
            ("left", &does(&["mousemove", "100", "100", "mousemove", "1000", "900"])),
            ("command(", &chooses(&["key", "Down", "key", "Return"])),
            ("command(", &chooses(&["mousemove", "80", "65", "click", "1"])),
            ("folder(none)", &|window| {
                window.bring_forward();
                window.choose_folder("A Folder", "Open").unwrap();
                assert!(until(|| titled("A Folder").is_some()));
                // SAFETY: the desktop's own dialog, a live window.
                unsafe { gtk_window_close(native("A Folder")) };
            }),
            ("paste(\"words\")", &|window| {
                window.set_pasteboard_text("words").unwrap();
                window.read_paste();
            }),
        ]);
    });
}
