//! Convert GDK input into the common event stream. The internal key
//! numbers are the ones stored in existing Moonship keyboard tests.
use super::*;
use modifiers::{
    CAPS_LOCK, COMMAND, CONTROL, FUNCTION, LEFT_COMMAND, LEFT_CONTROL, LEFT_OPTION, LEFT_SHIFT, OPTION, RIGHT_COMMAND,
    RIGHT_CONTROL, RIGHT_OPTION, RIGHT_SHIFT, SHIFT,
};

const GDK_SHIFT_MASK: u32 = 1 << 0;
const GDK_LOCK_MASK: u32 = 1 << 1;
const GDK_CONTROL_MASK: u32 = 1 << 2;
const GDK_ALT_MASK: u32 = 1 << 3;
const GDK_SUPER_MASK: u32 = 1 << 26;
const GTK_EVENT_SEQUENCE_CLAIMED: i32 = 1;
const GDK_BUTTON_PRESS: i32 = 2;
const GDK_BUTTON_RELEASE: i32 = 3;

const RETURN_KEY: u16 = 0x24;
const TAB_KEY: u16 = 0x30;
const SPACE_KEY: u16 = 0x31;
const DELETE_KEY: u16 = 0x33;
const KP_ENTER_KEY: u16 = 0x4c;
const HOME_KEY: u16 = 0x73;
const PAGE_UP_KEY: u16 = 0x74;
const FORWARD_DELETE_KEY: u16 = 0x75;
const END_KEY: u16 = 0x77;
const PAGE_DOWN_KEY: u16 = 0x79;
const LEFT_KEY: u16 = 0x7b;
const RIGHT_KEY: u16 = 0x7c;
const DOWN_KEY: u16 = 0x7d;
const UP_KEY: u16 = 0x7e;

#[repr(C)]
struct Node {
    data: Ptr,
    next: *mut Node,
}
#[repr(C)]
struct Value {
    kind: usize,
    data: [u64; 2],
}

library!(c"libgtk-4.so.1",
    gdk_x11_surface_set_user_time(surface:Ptr,time:u32);
    gtk_widget_add_controller(area:Ptr,controller:Ptr);
    gtk_event_controller_key_new() -> Ptr;
    gtk_event_controller_legacy_new() -> Ptr;
    gtk_event_controller_get_current_event(controller:Ptr) -> Ptr;
    gtk_event_controller_get_current_event_state(controller:Ptr) -> u32;
    gtk_event_controller_motion_new() -> Ptr;
    gtk_event_controller_scroll_new(flags:u32) -> Ptr;
    gtk_event_controller_scroll_get_unit(controller:Ptr) -> i32;
    gtk_gesture_click_new() -> Ptr;
    gtk_gesture_zoom_new() -> Ptr;
    gtk_gesture_get_bounding_box_center(gesture:Ptr,x:*mut f64,y:*mut f64) -> i32;
    gtk_gesture_single_set_button(gesture:Ptr,button:u32);
    gtk_gesture_single_get_current_button(gesture:Ptr) -> u32;
    gtk_gesture_set_state(gesture:Ptr,state:i32) -> i32;
    gtk_event_controller_reset(controller:Ptr);
    gtk_im_multicontext_new() -> Ptr;
    gtk_im_context_set_client_widget(im:Ptr,area:Ptr);
    gtk_im_context_set_use_preedit(im:Ptr,use_preedit:i32);
    gtk_im_context_set_cursor_location(im:Ptr,rect:*const [i32;4]);
    gtk_im_context_get_preedit_string(im:Ptr,s:*mut *mut c_char,attrs:Ptr,cursor:*mut i32);
    gtk_im_context_focus_in(im:Ptr);
    gtk_im_context_focus_out(im:Ptr);
    gtk_im_context_reset(im:Ptr);
    gtk_im_context_filter_keypress(im:Ptr,event:Ptr) -> i32;
    gtk_drop_target_new(ty:usize,actions:u32) -> Ptr;
    gtk_drop_target_set_gtypes(target:Ptr,types:*const usize,count:usize);
    gtk_drop_target_set_preload(target:Ptr,preload:i32);
    gtk_drop_target_get_value(target:Ptr) -> *const Value;
    gdk_file_list_get_type() -> usize;
    gdk_file_list_get_files(files:Ptr) -> *mut Node;
    g_file_get_path(file:Ptr) -> *mut c_char;
    g_file_get_uri(file:Ptr) -> *mut c_char;
    g_value_get_string(v:*const Value) -> *const c_char;
    g_value_get_boxed(v:*const Value) -> Ptr;
    g_value_init(v:*mut Value,kind:usize) -> *mut Value;
    g_value_set_boolean(v:*mut Value,b:i32);
    g_value_get_boolean(v:*const Value) -> i32;
    g_value_get_enum(v:*const Value) -> i32;
    g_value_set_enum(v:*mut Value,e:i32);
    g_object_class_find_property(class:Ptr,prop:*const c_char) -> Ptr;
    gtk_settings_reset_property(settings:Ptr,prop:*const c_char);
    gdk_toplevel_lower(surface:Ptr) -> i32;
    gdk_toplevel_show_window_menu(surface:Ptr,event:Ptr) -> i32;
    g_value_unset(v:*mut Value);
    g_value_set_int(v:*mut Value,n:i32);
    g_type_name(kind:usize) -> *const c_char;
    gdk_display_get_default() -> Ptr;
    g_object_set_property(o:Ptr,prop:*const c_char,v:*const Value);
    g_object_get_property(o:Ptr,prop:*const c_char,v:*mut Value);
    gdk_event_get_surface(event:Ptr) -> Ptr;
    gdk_event_get_display(event:Ptr) -> Ptr;
    gdk_event_get_device(event:Ptr) -> Ptr;
    gdk_event_get_time(event:Ptr) -> u32;
    gdk_event_get_event_type(event:Ptr) -> i32;
    gdk_button_event_get_button(event:Ptr) -> u32;
    gdk_event_get_position(event:Ptr,x:*mut f64,y:*mut f64) -> i32;
    gdk_key_event_get_layout(event:Ptr) -> u32;
    gdk_key_event_get_consumed_modifiers(event:Ptr) -> u32;
    gdk_display_translate_key(display:Ptr,keycode:u32,state:u32,group:i32,keyval:*mut u32,effective_group:*mut i32,level:*mut i32,consumed:*mut u32) -> i32;
    gdk_toplevel_begin_move(surface:Ptr,device:Ptr,button:i32,x:f64,y:f64,time:u32);
    gdk_keyval_to_unicode(key:u32) -> u32;
    gdk_keyval_to_lower(key:u32) -> u32;
    gdk_keyval_to_upper(key:u32) -> u32;
);

pub(super) unsafe fn install(s: &State) {
    // SAFETY: controller ownership transfers to the widget. All callbacks
    // run on GTK's thread, using its current, borrowed event.
    unsafe {
        let im = gtk_im_multicontext_new();
        s.im.set(im);
        gtk_im_context_set_client_widget(im, s.area);
        gtk_im_context_set_use_preedit(im, 1);
        connect(im, c"commit", commit as *const ());
        connect(im, c"preedit-start", preedit_start as *const ());
        connect(im, c"preedit-changed", preedit as *const ());
        connect(im, c"preedit-end", preedit_end as *const ());
        let keys = gtk_event_controller_key_new();
        connect(keys, c"key-pressed", press as *const ());
        connect(keys, c"key-released", release as *const ());
        gtk_widget_add_controller(s.area, keys);
        // GTK asks a widget's controllers from the last one added to the
        // first: this one hears of a press after the gesture that counts it.
        let presses = gtk_event_controller_legacy_new();
        connect(presses, c"event", unheard as *const ());
        gtk_widget_add_controller(s.area, presses);
        let pointer = gtk_event_controller_motion_new();
        connect(pointer, c"motion", motion as *const ());
        connect(pointer, c"leave", leave as *const ());
        gtk_widget_add_controller(s.area, pointer);
        let buttons = gtk_gesture_click_new();
        gtk_gesture_single_set_button(buttons, 0);
        connect(buttons, c"pressed", down as *const ());
        connect(buttons, c"released", up as *const ());
        gtk_widget_add_controller(s.area, buttons);
        let wheel = gtk_event_controller_scroll_new(3);
        connect(wheel, c"scroll-begin", scroll_begins as *const ());
        connect(wheel, c"scroll", scroll as *const ());
        connect(wheel, c"scroll-end", scroll_ends as *const ());
        gtk_widget_add_controller(s.area, wheel);
        let fingers = gtk_gesture_zoom_new();
        connect(fingers, c"begin", pinch_begins as *const ());
        connect(fingers, c"scale-changed", pinch as *const ());
        gtk_widget_add_controller(s.area, fingers);
        // Files before words: who offers files offers their paths as words
        // too, and a target for each would take the words.
        let target = gtk_drop_target_new(0, 1);
        let kinds = [gdk_file_list_get_type(), 64];
        gtk_drop_target_set_gtypes(target, kinds.as_ptr(), kinds.len());
        connect(target, c"drop", dropped as *const ());
        // What is held is read as it comes over the window, to say how many
        // files it is.
        gtk_drop_target_set_preload(target, 1);
        connect(target, c"notify::value", held as *const ());
        connect(target, c"leave", no_more_held as *const ());
        gtk_widget_add_controller(s.area, target);
    }
}

pub(super) unsafe fn uninstall(s: &State) {
    unsafe {
        let im = s.im.replace(ptr::null_mut());
        if !im.is_null() {
            gtk_im_context_set_client_widget(im, ptr::null_mut());
            g_object_unref(im);
        }
    }
}

pub(super) fn focus(active: bool) {
    let s = state();
    let im = s.im.get();
    if !active {
        s.sides.set(0);
        s.down.borrow_mut().clear();
        s.im_sequence.set(false);
        if !s.marked.borrow().is_empty() {
            s.marked.borrow_mut().clear();
            emit(Event::Marked {
                text: String::new(),
                selected: 0,
            });
            if !im.is_null() {
                unsafe {
                    gtk_im_context_reset(im);
                }
            }
        }
    }
    if !im.is_null() {
        unsafe {
            if active {
                gtk_im_context_focus_in(im);
            } else {
                gtk_im_context_focus_out(im);
            }
        }
    }
}

pub(super) fn cursor(rect: [usize; 4]) {
    let scale = here().size().2;
    let rect = rect.map(|v| (v as f64 / scale) as i32);
    let im = state().im.get();
    if !im.is_null() {
        unsafe {
            gtk_im_context_set_cursor_location(im, &rect);
        }
    }
}

/// What GTK calls the type of the display's connection: that of Wayland or
/// of X11.
unsafe fn display_kind(display: Ptr) -> String {
    // SAFETY: a live display; an instance starts with the pointer to its
    // class, and a class with its type.
    unsafe { text(g_type_name(**display.cast::<*const usize>())) }
}

/// A window that is about to show was not asked for by a person just now: an
/// X11 desktop gives the keys to one that was. Whether the desktop can be
/// told.
pub(super) unsafe fn nobody_asked(surface: Ptr) -> bool {
    // SAFETY: GTK is initialized, and the surface is of its display.
    unsafe {
        let display = gdk_display_get_default();
        let told = !display.is_null() && !surface.is_null() && display_kind(display) == "GdkX11Display";
        if told {
            gdk_x11_surface_set_user_time(surface, 0);
        }
        told
    }
}

const G_TYPE_BOOLEAN: usize = 20;
const G_TYPE_STRING: usize = 64;
const G_TYPE_INT: usize = 24;
/// GTK's font DPI that scales nothing: 96, in its units of 1/1024.
const UNSCALED_DPI: i32 = 96 * 1024;

/// GTK's own parts (the menus, the dialogs) draw their type at the size
/// Moonship draws its own. On Wayland the surface already carries the
/// display's scale; a font DPI is meant for X11, where it is the only scale
/// there is (Plasma writes 96 x its scale into GTK's settings for its X11
/// programs), and GTK applies it on top of the surface's: its type came out
/// twice scaled, 1.45 x 1.45 at 1.45. Moonship's own type takes no font DPI,
/// so GTK's takes none either, in this process only. Under X11 nothing
/// changes: there the DPI stays, as it is the scale.
pub(super) unsafe fn unscale_type() {
    // SAFETY: GTK is initialized.
    unsafe {
        let display = gdk_display_get_default();
        let settings = gtk_settings_get_default();
        if display.is_null() || settings.is_null() || !has_setting(settings, c"gtk-xft-dpi") {
            return;
        }
        if display_kind(display) != "GdkWaylandDisplay" {
            return;
        }
        let mut v = Value { kind: 0, data: [0; 2] };
        g_value_init(&mut v, G_TYPE_INT);
        g_value_set_int(&mut v, UNSCALED_DPI);
        g_object_set_property(settings, c"gtk-xft-dpi".as_ptr(), &v);
        g_value_unset(&mut v);
    }
}
const PREFER_DARK: &CStr = c"gtk-application-prefer-dark-theme";
/// GTK 4.20 and later read the desktop's light or dark preference here.
const COLOR_SCHEME: &CStr = c"gtk-interface-color-scheme";
const SCHEME_DARK: i32 = 2;
const SCHEME_LIGHT: i32 = 3;
/// And whether it asks for more contrast, and for less motion.
const CONTRAST: &CStr = c"gtk-interface-contrast";
const CONTRAST_MORE: i32 = 2;
const MOTION: &CStr = c"gtk-interface-reduced-motion";
const MOTION_LESS: i32 = 1;

thread_local! {
    /// What the desktop asks for, read while no Theme here overrides it.
    static SYSTEM_DARK: Cell<Option<bool>> = const { Cell::new(None) };
    /// The look a Theme here fixes, dark or not.
    static FORCED: Cell<Option<bool>> = const { Cell::new(None) };
    static WATCHED: Cell<bool> = const { Cell::new(false) };
}

unsafe fn has_setting(settings: Ptr, key: &CStr) -> bool {
    // SAFETY: an instance starts with the pointer to its class.
    unsafe { !g_object_class_find_property(*settings.cast::<Ptr>(), key.as_ptr()).is_null() }
}

unsafe fn string_setting(settings: Ptr, key: &CStr) -> String {
    let mut v = Value { kind: 0, data: [0; 2] };
    unsafe {
        g_value_init(&mut v, G_TYPE_STRING);
        g_object_get_property(settings, key.as_ptr(), &mut v);
        let value = text(g_value_get_string(&v));
        g_value_unset(&mut v);
        value
    }
}

/// What a setting that has a few values is at, where this GTK knows of it.
unsafe fn choice(settings: Ptr, key: &CStr) -> Option<i32> {
    if settings.is_null() {
        return None;
    }
    let mut v = Value { kind: 0, data: [0; 2] };
    unsafe {
        if !has_setting(settings, key) {
            return None;
        }
        g_object_get_property(settings, key.as_ptr(), &mut v);
        let chosen = g_value_get_enum(&v);
        g_value_unset(&mut v);
        Some(chosen)
    }
}

/// Whether the desktop asks for dark windows: its color scheme where GTK
/// knows it, else the older setting or a theme that is a dark one by name.
unsafe fn system_dark(settings: Ptr) -> bool {
    let mut v = Value { kind: 0, data: [0; 2] };
    unsafe {
        if has_setting(settings, COLOR_SCHEME) {
            g_object_get_property(settings, COLOR_SCHEME.as_ptr(), &mut v);
            let scheme = g_value_get_enum(&v);
            g_value_unset(&mut v);
            match scheme {
                SCHEME_DARK => return true,
                SCHEME_LIGHT => return false,
                _ => return string_setting(settings, c"gtk-theme-name").to_lowercase().contains("dark"),
            }
        }
        g_value_init(&mut v, G_TYPE_BOOLEAN);
        g_object_get_property(settings, PREFER_DARK.as_ptr(), &mut v);
        let prefers = g_value_get_boolean(&v) != 0;
        g_value_unset(&mut v);
        prefers || string_setting(settings, c"gtk-theme-name").to_lowercase().contains("dark")
    }
}

/// Asks GTK for a light or a dark look of its own parts, if it was not.
unsafe fn force(settings: Ptr, dark: bool) {
    let mut v = Value { kind: 0, data: [0; 2] };
    unsafe {
        if has_setting(settings, COLOR_SCHEME) {
            let wanted = if dark { SCHEME_DARK } else { SCHEME_LIGHT };
            g_object_get_property(settings, COLOR_SCHEME.as_ptr(), &mut v);
            if g_value_get_enum(&v) != wanted {
                g_value_set_enum(&mut v, wanted);
                g_object_set_property(settings, COLOR_SCHEME.as_ptr(), &v);
            }
        } else {
            g_value_init(&mut v, G_TYPE_BOOLEAN);
            g_object_get_property(settings, PREFER_DARK.as_ptr(), &mut v);
            if (g_value_get_boolean(&v) != 0) != dark {
                g_value_set_boolean(&mut v, dark as i32);
                g_object_set_property(settings, PREFER_DARK.as_ptr(), &v);
            }
        }
        g_value_unset(&mut v);
    }
}

/// The settings are GTK's own, one for all windows: every window is told.
extern "C" fn system_theme_changed(settings: Ptr, _: Ptr, _: Ptr) {
    // Chromium shares these settings, and puts in what the desktop prefers
    // as its first page opens: a Theme here goes before that.
    if let Some(dark) = FORCED.get() {
        // SAFETY: the settings this signal is of.
        return unsafe { force(settings, dark) };
    }
    if windows().is_empty() {
        return;
    }
    let now = unsafe { system_dark(settings) };
    if SYSTEM_DARK.replace(Some(now)) != Some(now) {
        looks_changed();
    }
}

/// The desktop asks for more contrast, or no longer does: every window is
/// told.
extern "C" fn contrast_changed(_: Ptr, _: Ptr, _: Ptr) {
    if !windows().is_empty() {
        looks_changed();
    }
}

/// The settings, told to say when the desktop changes its theme.
fn settings() -> Ptr {
    let settings = unsafe { gtk_settings_get_default() };
    if !settings.is_null() && !WATCHED.replace(true) {
        unsafe {
            connect(
                settings,
                c"notify::gtk-application-prefer-dark-theme",
                system_theme_changed as *const (),
            );
            connect(settings, c"notify::gtk-theme-name", system_theme_changed as *const ());
            if has_setting(settings, COLOR_SCHEME) {
                connect(
                    settings,
                    c"notify::gtk-interface-color-scheme",
                    system_theme_changed as *const (),
                );
            }
            if has_setting(settings, CONTRAST) {
                connect(settings, c"notify::gtk-interface-contrast", contrast_changed as *const ());
            }
        }
    }
    settings
}

/// Whether the desktop is dark, whatever Theme the window was given.
pub(super) fn dark() -> bool {
    let settings = settings();
    if !settings.is_null() && FORCED.get().is_none() {
        SYSTEM_DARK.set(Some(unsafe { system_dark(settings) }));
    }
    SYSTEM_DARK.get().unwrap_or(false)
}

/// Gives GTK's own parts of the window a light or a dark look, or the
/// desktop's again.
pub(super) fn appearance(dark: Option<bool>) {
    let settings = settings();
    if settings.is_null() {
        return;
    }
    unsafe {
        if FORCED.get().is_none() {
            SYSTEM_DARK.set(Some(system_dark(settings)));
        }
        match dark {
            Some(dark) => {
                FORCED.set(Some(dark));
                force(settings, dark);
            }
            None if FORCED.get().is_some() => {
                let property = if has_setting(settings, COLOR_SCHEME) { COLOR_SCHEME } else { PREFER_DARK };
                FORCED.set(None);
                gtk_settings_reset_property(settings, property.as_ptr());
                let now = system_dark(settings);
                if SYSTEM_DARK.replace(Some(now)) != Some(now) {
                    looks_changed();
                }
            }
            None => {}
        }
    }
}

fn mods(mask: u32) -> usize {
    let mut held = 0;
    for (flag, key) in [
        (GDK_SHIFT_MASK, SHIFT),
        (GDK_LOCK_MASK, CAPS_LOCK),
        (GDK_CONTROL_MASK, CONTROL),
        (GDK_ALT_MASK, OPTION),
        (GDK_SUPER_MASK, COMMAND),
    ] {
        if mask & flag != 0 {
            held |= key;
        }
    }
    held
}

fn modifier_info(code: u16) -> Option<(usize, usize, usize)> {
    Some(match code {
        0x38 => (SHIFT, LEFT_SHIFT, RIGHT_SHIFT),
        0x3c => (SHIFT, RIGHT_SHIFT, LEFT_SHIFT),
        0x3b => (CONTROL, LEFT_CONTROL, RIGHT_CONTROL),
        0x3e => (CONTROL, RIGHT_CONTROL, LEFT_CONTROL),
        0x3a => (OPTION, LEFT_OPTION, RIGHT_OPTION),
        0x3d => (OPTION, RIGHT_OPTION, LEFT_OPTION),
        0x37 => (COMMAND, LEFT_COMMAND, RIGHT_COMMAND),
        0x36 => (COMMAND, RIGHT_COMMAND, LEFT_COMMAND),
        0x39 => (CAPS_LOCK, 0, 0),
        _ => return None,
    })
}

fn resync_sides(mut sides: usize, mask_mods: usize, skip_group: usize) -> usize {
    for (group, pair) in [
        (SHIFT, LEFT_SHIFT | RIGHT_SHIFT),
        (CONTROL, LEFT_CONTROL | RIGHT_CONTROL),
        (OPTION, LEFT_OPTION | RIGHT_OPTION),
        (COMMAND, LEFT_COMMAND | RIGHT_COMMAND),
    ] {
        if group != skip_group && mask_mods & group == 0 {
            sides &= !pair;
        }
    }
    sides
}

/// Apply a GTK modifier key press or release to produce the post-event
/// modifier flags (including left/right side bits) expected by `keys.rs`.
fn update_modifier(code: u16, mask_mods: usize, sides: usize, pressed: bool) -> Option<(usize, usize)> {
    let (group, this_side, other_side) = modifier_info(code)?;
    let mut sides = resync_sides(sides, mask_mods, group);
    let mut held = mask_mods;
    if group == CAPS_LOCK {
        // On X11/Wayland, CapsLock toggles lock state on press only.
        if !pressed {
            return None;
        }
        held ^= CAPS_LOCK;
        return Some((sides, held | sides));
    }
    if pressed {
        if sides & this_side != 0 {
            return None;
        }
        sides |= this_side;
        held |= group;
    } else {
        sides &= !this_side;
        if sides & other_side != 0 {
            held |= group;
        } else {
            held &= !group;
        }
    }
    Some((sides, held | sides))
}

fn is_ignored_modifier_keyval(key: u32) -> bool {
    matches!(key, 0xfe03 | 0xfe11 | 0xff7e | 0xffe6 | 0xffed | 0xffee)
}

fn unicode(key: u32) -> String {
    char::from_u32(unsafe { gdk_keyval_to_unicode(key) })
        .filter(|c| !c.is_control())
        .map(|c| c.to_string())
        .unwrap_or_default()
}

fn printable_text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(*c as u32, 0xf700..=0xf8ff))
        .collect()
}

fn special_char(code: u16, held: usize) -> &'static str {
    match code {
        TAB_KEY if held & SHIFT != 0 => "\u{19}",
        TAB_KEY => "\t",
        RETURN_KEY | KP_ENTER_KEY => "\r",
        0x35 => "\x1b",
        DELETE_KEY => "\x7f",
        FORWARD_DELETE_KEY => "\u{f728}",
        HOME_KEY => "\u{f729}",
        END_KEY => "\u{f72b}",
        PAGE_UP_KEY => "\u{f72c}",
        PAGE_DOWN_KEY => "\u{f72d}",
        UP_KEY => "\u{f700}",
        DOWN_KEY => "\u{f701}",
        LEFT_KEY => "\u{f702}",
        RIGHT_KEY => "\u{f703}",
        _ => "",
    }
}

fn keyval_special(key: u32) -> &'static str {
    match key {
        0xff0d | 0xff8d => "\r",
        0xff09 | 0xff89 => "\t",
        0xfe20 => "\u{19}",
        0xff1b => "\x1b",
        0xff08 => "\x7f",
        0xffff | 0xff9f => "\u{f728}",
        0xff50 | 0xff95 => "\u{f729}",
        0xff57 | 0xff9c => "\u{f72b}",
        0xff55 | 0xff9a => "\u{f72c}",
        0xff56 | 0xff9b => "\u{f72d}",
        0xff52 | 0xff97 => "\u{f700}",
        0xff54 | 0xff99 => "\u{f701}",
        0xff51 | 0xff96 => "\u{f702}",
        0xff53 | 0xff98 => "\u{f703}",
        _ => "",
    }
}

fn keyval_text(key: u32) -> String {
    let special = keyval_special(key);
    if !special.is_empty() {
        return special.to_owned();
    }
    unicode(key)
}

fn us_char(code: u16) -> Option<char> {
    const KEYS: &[u8; 51] = b"asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.\0 `";
    KEYS.get(usize::from(code)).filter(|&&b| b != 0).map(|&b| char::from(b))
}

fn control_char(c: char) -> Option<char> {
    let byte = match c.to_ascii_lowercase() {
        ' ' | '2' | '@' => 0,
        c @ 'a'..='z' => c as u8 - b'a' + 1,
        '3' | '[' => 27,
        '4' | '\\' => 28,
        '5' | ']' => 29,
        '6' | '^' | '~' => 30,
        '7' | '/' | '_' => 31,
        '8' | '?' => 127,
        _ => return None,
    };
    Some(char::from(byte))
}

fn characters_for_key(code: u16, keyval: u32, held: usize, base: &str, shifted: &str) -> String {
    let special = special_char(code, held);
    if !special.is_empty() {
        return special.to_owned();
    }
    if held & CONTROL != 0 && held & COMMAND == 0 {
        let shift_sym = (held & SHIFT != 0)
            .then(|| shifted.chars().next())
            .flatten()
            .filter(|c| matches!(c, '/' | '_' | '^' | '@' | '?'));
        let source = shift_sym
            .or_else(|| base.chars().next().filter(char::is_ascii))
            .or_else(|| us_char(code));
        if let Some(ctrl) = source.and_then(control_char) {
            return ctrl.to_string();
        }
    }
    keyval_text(keyval)
}

fn code(key: u32, hardware: u32) -> u16 {
    match key {
        0xff0d => RETURN_KEY,
        0xff09 | 0xfe20 | 0xff89 => TAB_KEY,
        0xff08 => DELETE_KEY,
        0xffff | 0xff9f => FORWARD_DELETE_KEY,
        0xff1b => 0x35,
        0xff63 | 0xff9e => 0x72,
        0xff50 | 0xff95 => HOME_KEY,
        0xff57 | 0xff9c => END_KEY,
        0xff55 | 0xff9a => PAGE_UP_KEY,
        0xff56 | 0xff9b => PAGE_DOWN_KEY,
        0xff51 | 0xff96 => LEFT_KEY,
        0xff53 | 0xff98 => RIGHT_KEY,
        0xff54 | 0xff99 => DOWN_KEY,
        0xff52 | 0xff97 => UP_KEY,
        0xff67 => 0x6e,
        0xff7f => 0x47,
        0xff80 => SPACE_KEY,
        0xff8d => KP_ENTER_KEY,
        0xffae | 0xffac => 0x41,
        0xffaa => 0x43,
        0xffab => 0x45,
        0xffaf => 0x4b,
        0xffad => 0x4e,
        0xffbd => 0x51,
        0xffb0..=0xffb7 => 0x52 + (key - 0xffb0) as u16,
        0xffb8 => 0x5b,
        0xffb9 => 0x5c,
        0xffbe..=0xffd1 => [
            0x7a, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6d, 0x67, 0x6f, 0x69, 0x6b, 0x71, 0x6a, 0x40, 0x4f,
            0x50, 0x5a,
        ][(key - 0xffbe) as usize],
        0xffe1 => 0x38,
        0xffe2 => 0x3c,
        0xffe3 => 0x3b,
        0xffe4 => 0x3e,
        0xffe5 => 0x39,
        0xffe9 | 0xffe7 => 0x3a,
        0xffea | 0xffe8 => 0x3d,
        0xffeb => 0x37,
        0xffec => 0x36,
        _ => {
            // evdev + 8, on Wayland as well as X11. Keep the physical
            // position separate from the active layout's character.
            const ROWS: &[(u32, &[u16])] = &[
                (10, &[18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 27, 24]),
                (24, &[12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30]),
                (38, &[0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39, 50]),
                (51, &[42, 6, 7, 8, 9, 11, 45, 46, 43, 47, 44]),
                (65, &[SPACE_KEY]),
                (94, &[0x0a]),
            ];
            if let Some(mapped) = ROWS
                .iter()
                .find_map(|(start, row)| row.get(hardware.checked_sub(*start)? as usize).copied())
            {
                return mapped;
            }
            if key == 0x20 {
                return SPACE_KEY;
            }
            0x100 + hardware.min(0xfeff) as u16
        }
    }
}

fn translate_base_shifted(raw: Ptr, key: u32, hardware: u32) -> (String, String) {
    let display = unsafe {
        if !raw.is_null() {
            gdk_event_get_display(raw)
        } else {
            gtk_widget_get_display(state().area)
        }
    };
    let group = if !raw.is_null() {
        unsafe { gdk_key_event_get_layout(raw) as i32 }
    } else {
        0
    };
    let mut base_kv = 0u32;
    let mut shifted_kv = 0u32;
    if !display.is_null() && hardware != 0 {
        unsafe {
            if gdk_display_translate_key(
                display,
                hardware,
                0,
                group,
                &mut base_kv,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            ) == 0
            {
                base_kv = 0;
            }
            if gdk_display_translate_key(
                display,
                hardware,
                GDK_SHIFT_MASK,
                group,
                &mut shifted_kv,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            ) == 0
            {
                shifted_kv = 0;
            }
        }
    }
    let base = if base_kv != 0 {
        keyval_text(base_kv)
    } else {
        keyval_text(unsafe { gdk_keyval_to_lower(key) })
    };
    let shifted = if shifted_kv != 0 {
        keyval_text(shifted_kv)
    } else {
        keyval_text(unsafe { gdk_keyval_to_upper(key) })
    };
    (base, shifted)
}

fn make_gtk_key(raw: Ptr, key: u32, hardware: u32, mask: u32, pressed: bool) -> Option<(Key, u32)> {
    let s = state();
    let code = code(key, hardware);
    let mask_mods = mods(mask);
    if modifier_info(code).is_some() {
        let (sides, held) = update_modifier(code, mask_mods, s.sides.get(), pressed)?;
        s.sides.set(sides);
        return Some((
            Key {
                code,
                kind: Some(KeyKind::Modifiers),
                modifiers: held,
                ..Key::default()
            },
            0,
        ));
    }
    let sides = resync_sides(s.sides.get(), mask_mods, 0);
    s.sides.set(sides);
    let held = mask_mods | sides;
    let (base, shifted) = translate_base_shifted(raw, key, hardware);
    let characters = characters_for_key(code, key, held, &base, &shifted);
    let repeat = if pressed {
        !s.down.borrow_mut().insert(hardware)
    } else {
        s.down.borrow_mut().remove(&hardware);
        false
    };
    let consumed = if !raw.is_null() {
        unsafe { gdk_key_event_get_consumed_modifiers(raw) }
    } else {
        0
    };
    Some((
        Key {
            code,
            kind: Some(if pressed { KeyKind::Down } else { KeyKind::Up }),
            modifiers: held,
            base,
            shifted,
            characters,
            text: String::new(),
            repeat,
            composing: false,
            menu: None,
        },
        consumed,
    ))
}

fn is_us_layout(layout: &str) -> bool {
    matches!(
        layout,
        "us" | "com.apple.keylayout.US" | "com.apple.keylayout.ABC" | "com.apple.keylayout.USInternational-PC"
    )
}

fn option_is_alt(option: OptionKey, layout: Option<&str>, held: usize, alt_consumed: bool) -> bool {
    match option {
        OptionKey::Alt => true,
        OptionKey::Types => false,
        OptionKey::LeftAlt => held & LEFT_OPTION != 0,
        OptionKey::RightAlt => held & RIGHT_OPTION != 0,
        OptionKey::AltOnUsLayouts => match layout {
            Some(layout) => is_us_layout(layout),
            None => !alt_consumed,
        },
    }
}

fn option_is_alt_now(held: usize, alt_consumed: bool) -> bool {
    let s = state();
    let layout = s.layout.borrow();
    option_is_alt(s.option.get(), layout.as_deref(), held, alt_consumed)
}

extern "C" fn press(controller: Ptr, key: u32, hardware: u32, mask: u32, window: Ptr) -> i32 {
    let Some(_here) = Here::of(window) else { return 0 };
    if is_ignored_modifier_keyval(key) {
        return 0;
    }
    let raw = unsafe { gtk_event_controller_get_current_event(controller) };
    let Some((mut event, consumed)) = make_gtk_key(raw, key, hardware, mask, true) else {
        return 1;
    };
    if event.kind == Some(KeyKind::Modifiers) {
        emit(Event::Key(event));
        return 1;
    }
    let s = state();
    let was_composing = !s.marked.borrow().is_empty() || s.im_sequence.get();
    let held = event.modifiers & (SHIFT | CONTROL | OPTION | COMMAND);
    if !was_composing && key == 0xffc7 && held == 0 {
        menus::open_main_menu();
        return 1;
    }
    if !was_composing && linux_shortcut(&event) {
        return 1;
    }
    if !was_composing && held & (COMMAND | CONTROL) != 0 && take_equivalent(&event) {
        emit(Event::Key(event));
        return 1;
    }
    if !was_composing && shortcut(&event) {
        return 1;
    }
    if !was_composing
        && event.modifiers & OPTION != 0
        && option_is_alt_now(event.modifiers, consumed & GDK_ALT_MASK != 0)
    {
        event.text.clear();
        event.composing = false;
        emit(Event::Key(event));
        return 1;
    }
    if was_composing || event.modifiers & (CONTROL | COMMAND) == 0 {
        *s.typed.borrow_mut() = Some(String::new());
        s.composed.set(false);
        let im = s.im.get();
        let filtered = !raw.is_null() && !im.is_null() && unsafe { gtk_im_context_filter_keypress(im, raw) } != 0;
        let typed = s.typed.borrow_mut().take().unwrap_or_default();
        let still_composing = !s.marked.borrow().is_empty();
        let composed = s.composed.get();
        if filtered && typed.is_empty() {
            s.im_sequence.set(true);
        } else if !typed.is_empty() || (!still_composing && !filtered) {
            s.im_sequence.set(false);
        }
        event.composing = was_composing || composed || still_composing || (filtered && typed.is_empty());
        if !typed.is_empty() {
            event.text = typed;
        } else if !filtered && !event.composing && event.modifiers & (CONTROL | COMMAND) == 0 {
            event.text = printable_text(&event.characters);
        }
    }
    emit(Event::Key(event));
    1
}

extern "C" fn release(controller: Ptr, key: u32, hardware: u32, mask: u32, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    if is_ignored_modifier_keyval(key) {
        return;
    }
    let raw = unsafe { gtk_event_controller_get_current_event(controller) };
    let s = state();
    let im = s.im.get();
    if !raw.is_null() && !im.is_null() && (!s.marked.borrow().is_empty() || s.im_sequence.get()) {
        unsafe {
            gtk_im_context_filter_keypress(im, raw);
        }
    }
    if let Some((event, _)) = make_gtk_key(raw, key, hardware, mask, false) {
        emit(Event::Key(event));
    }
}

extern "C" fn commit(_: Ptr, s: *const c_char, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let active = state();
    let committed = unsafe { text(s) };
    if !active.marked.borrow().is_empty() {
        active.marked.borrow_mut().clear();
        active.composed.set(true);
        emit(Event::Marked {
            text: String::new(),
            selected: 0,
        });
    }
    active.im_sequence.set(false);
    let mut typed = active.typed.borrow_mut();
    match typed.as_mut() {
        Some(buf) => buf.push_str(&committed),
        None => {
            drop(typed);
            emit(Event::Text(committed));
        }
    }
}

extern "C" fn preedit_start(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    state().composed.set(true);
}

extern "C" fn preedit(im: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let mut s = ptr::null_mut();
    let mut index = 0;
    unsafe {
        gtk_im_context_get_preedit_string(im, &mut s, ptr::null_mut(), &mut index);
        let value = text(s);
        g_free(s.cast());
        let active = state();
        active.composed.set(true);
        active.marked.borrow_mut().clone_from(&value);
        emit(Event::Marked {
            text: value,
            selected: index.max(0) as usize,
        });
    }
}

extern "C" fn preedit_end(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let s = state();
    s.composed.set(true);
    if !s.marked.borrow().is_empty() {
        s.marked.borrow_mut().clear();
        emit(Event::Marked {
            text: String::new(),
            selected: 0,
        });
    }
}

/// Matches AppKit's `StandardKeyBinding.dict` Command keys that neither
/// `performKeyEquivalent:` nor menus take, so synthetic Command with Space
/// or `.` does not leak to `keyDown:`.
fn standard_command_binding(key: &Key) -> bool {
    let held = key.modifiers & (SHIFT | CONTROL | OPTION | COMMAND);
    if held & COMMAND == 0 {
        return false;
    }
    match key.code {
        SPACE_KEY => held == COMMAND || held == COMMAND | CONTROL || held == COMMAND | OPTION,
        _ => held == COMMAND && key.base == ".",
    }
}

fn take_equivalent(key: &Key) -> bool {
    owed(key) || for_text(key)
}

/// Keys that go to the Terminal's program whatever the menus say, such as
/// Ctrl+Enter, and Ctrl+/ where Shift types the slash.
fn owed(key: &Key) -> bool {
    let held = key.modifiers & (SHIFT | CONTROL | OPTION | COMMAND);
    held & CONTROL != 0
        && held & COMMAND == 0
        && (key.code == RETURN_KEY
            || held == CONTROL && key.base == "/"
            || held == CONTROL | SHIFT && key.shifted == "/" && key.base != "/")
        || held == COMMAND && matches!(key.code, LEFT_KEY | RIGHT_KEY | DELETE_KEY | FORWARD_DELETE_KEY)
}

fn dispatch_synthetic_down(mut event: Key) {
    let s = state();
    let was_composing = !s.marked.borrow().is_empty();
    if event.modifiers & OPTION != 0 && !was_composing && option_is_alt_now(event.modifiers, false) {
        event.text.clear();
        event.composing = false;
        emit(Event::Key(event));
        return;
    }
    let typed = if event.modifiers & (CONTROL | COMMAND) == 0 {
        printable_text(&event.characters)
    } else {
        String::new()
    };
    if !typed.is_empty() && was_composing {
        s.marked.borrow_mut().clear();
        emit(Event::Marked {
            text: String::new(),
            selected: 0,
        });
    }
    event.text = typed;
    event.composing = was_composing;
    emit(Event::Key(event));
}

pub(super) fn send(event: Key) {
    if event.kind == Some(KeyKind::Down) {
        let held = event.modifiers & (SHIFT | CONTROL | OPTION | COMMAND);
        // Raw key injection also drives programs that speak the kitty
        // protocol. Leave an unmodified function key with the program
        // unless the caller explicitly requested a menu equivalent.
        if (held != 0 || event.modifiers & FUNCTION != 0)
            && state().marked.borrow().is_empty()
            && linux_shortcut(&event)
        {
            return;
        }
        if held & (COMMAND | CONTROL) != 0 && take_equivalent(&event) {
            dispatch_synthetic_down(event);
            return;
        }
        if (held & (COMMAND | CONTROL) != 0 || event.modifiers & FUNCTION != 0) && shortcut(&event) {
            return;
        }
        if standard_command_binding(&event) {
            return;
        }
        dispatch_synthetic_down(event);
        return;
    }
    emit(Event::Key(event));
}

pub(super) fn equivalent(key: &Key) -> bool {
    let take = key.kind == Some(KeyKind::Down) && take_equivalent(key);
    if take {
        dispatch_synthetic_down(key.clone());
    }
    take
}

fn non_latin_us_fallback(code: u16, base: &str) -> Option<char> {
    let c = base.chars().next()?;
    if c.is_ascii() || ('\u{00c0}'..='\u{024f}').contains(&c) {
        return None;
    }
    us_char(code)
}

fn is_non_alpha_symbol(s: &str) -> bool {
    !s.is_empty() && !s.chars().all(char::is_alphabetic)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchTarget {
    Command(isize),
    Action(&'static [u8]),
}

fn item_target(item: &MenuItem, strict_linux: bool, browser: bool) -> Option<(&'static str, usize, MatchTarget)> {
    match *item {
        MenuItem::Command(title, tag, key, flags) => {
            if strict_linux && !menus::is_linux_command(title, browser) {
                return None;
            }
            Some((key, flags, MatchTarget::Command(tag)))
        }
        MenuItem::Hidden(tag, key, flags) => Some((key, flags, MatchTarget::Command(tag))),
        MenuItem::Action(_, action, key, flags) => {
            let bytes = action.to_bytes();
            if !menus::is_linux_action(bytes) {
                return None;
            }
            Some((key, flags, MatchTarget::Action(bytes)))
        }
        MenuItem::Separator | MenuItem::Services | MenuItem::Choice(..) | MenuItem::Chosen(..) | MenuItem::Heading(_) => None,
    }
}

/// What a key is called in the App's menus when it types no character.
fn key_label(code: u16, held: usize) -> &'static str {
    match code {
        0x61 => menus::F6,
        0x67 => menus::F11,
        code => special_char(code, held),
    }
}

/// The command whose Linux key this is: the one its menu item shows.
fn match_linux(menus: &[(&'static str, &'static [MenuItem])], key: &Key, browser: bool) -> Option<MatchTarget> {
    if key.kind != Some(KeyKind::Down) {
        return None;
    }
    let held = key.modifiers & (CONTROL | SHIFT | COMMAND | OPTION);
    let special = key_label(key.code, held);
    // Typing never looks through the menus.
    if held & (CONTROL | OPTION) == 0 && special != menus::F11 {
        return None;
    }
    let base = key.base.to_lowercase();
    let fallback = non_latin_us_fallback(key.code, &base).map(|c| c.to_string());
    for &(_, items) in menus {
        for item in items {
            let Some((label, flags, target)) = item_target(item, true, browser) else {
                continue;
            };
            let Some((label, wanted)) = menus::linux_accel(label, flags, browser) else {
                continue;
            };
            let hit = if !special.is_empty() {
                held == wanted && label == special
            } else {
                held == wanted && (label == base || fallback.as_deref() == Some(label))
                    // A symbol Shift types, as the plus of a U.S. keyboard. A key
                    // that holds Shift itself is matched by its place alone, so
                    // that Ctrl+/ stays the program's where Shift types the slash.
                    || wanted & SHIFT == 0
                        && held == wanted | SHIFT
                        && is_non_alpha_symbol(label)
                        && label == key.shifted
                        && key.shifted != key.base
            };
            if hit {
                return Some(target);
            }
        }
    }
    None
}

fn match_shortcut(
    menus: &[(&'static str, &'static [MenuItem])],
    key: &Key,
    browser_available: bool,
) -> Option<MatchTarget> {
    if key.kind != Some(KeyKind::Down) {
        return None;
    }
    let raw_held = key.modifiers & (CONTROL | SHIFT | COMMAND | OPTION);
    if raw_held & (COMMAND | CONTROL) == 0 {
        return None;
    }
    let base = key.base.to_lowercase();
    let special = special_char(key.code, raw_held);
    let fallback = non_latin_us_fallback(key.code, &base).map(|c| c.to_string());

    let find = |target_flags: usize,
                allow_shifted_symbol: bool,
                allow_chars: bool,
                strict_linux: bool|
     -> Option<MatchTarget> {
        for &(_, items) in menus {
            for item in items {
                let Some((label, flags, target)) = item_target(item, strict_linux, browser_available) else {
                    continue;
                };
                if flags != target_flags || label.is_empty() {
                    continue;
                }
                // A letter with Shift is another key than the letter; only a
                // symbol or a digit can need Shift to be typed at all.
                if raw_held & !flags == SHIFT && !is_non_alpha_symbol(label) {
                    continue;
                }
                // Where the menu shows another letter with these same keys
                // held, that one is the command's and this one nobody's.
                if strict_linux
                    && menus::linux_accel(label, flags, browser_available).is_some_and(|(shown, held)| held == raw_held && shown != label)
                {
                    continue;
                }
                let exact = label == base
                    || (!special.is_empty() && label == special)
                    || (allow_chars && label == key.characters)
                    || fallback.as_deref() == Some(label);
                let shifted_symbol = allow_shifted_symbol
                    && is_non_alpha_symbol(label)
                    && label == key.shifted
                    && key.shifted != key.base;
                if exact || shifted_symbol {
                    return Some(target);
                }
            }
        }
        None
    };

    if raw_held & COMMAND != 0 {
        if let Some(hit) = find(raw_held, false, raw_held & SHIFT == 0, false) {
            return Some(hit);
        }
        if raw_held & SHIFT != 0
            && let Some(hit) = find(raw_held & !SHIFT, true, false, false)
        {
            return Some(hit);
        }
        return None;
    }

    // Direct Control shortcuts (e.g. Ctrl+Tab, Ctrl+Shift+Tab).
    if let Some(hit) = find(raw_held, false, raw_held & SHIFT == 0, false) {
        return Some(hit);
    }

    // Linux Ctrl+Shift equivalents for macOS Command shortcuts.
    if raw_held & (CONTROL | SHIFT) == CONTROL | SHIFT && key.code != TAB_KEY {
        let mapped = (raw_held & !(CONTROL | SHIFT)) | COMMAND;
        let letter = fallback.as_deref().unwrap_or(base.as_str());
        if mapped == COMMAND {
            let prefer_shift = match letter {
                "p" => true,
                "b" | "m" => browser_available,
                _ => false,
            };
            if prefer_shift && let Some(hit) = find(COMMAND | SHIFT, false, false, true) {
                return Some(hit);
            }
        }
        if let Some(hit) = find(mapped, true, false, true) {
            return Some(hit);
        }
    }
    None
}

/// The command a key gives before the program sees it. A key owed to the
/// program stays the program's: Ctrl+Shift+7 is Ctrl+/ on a Turkish keyboard,
/// not the seventh Terminal. Only Ctrl+Shift+Enter is a command's, as in Ghostty.
fn linux_command(
    menus: &[(&'static str, &'static [MenuItem])],
    key: &Key,
    browser: bool,
) -> Option<MatchTarget> {
    let held = key.modifiers & (CONTROL | SHIFT | COMMAND | OPTION);
    if owed(key) && !(key.code == RETURN_KEY && held == CONTROL | SHIFT) {
        return None;
    }
    match_linux(menus, key, browser)
}

/// Does what the key's command says, if it is one of the keys the menu shows.
/// One that text answers too goes to the window, which knows whether text
/// has the keyboard.
pub(super) fn linux_shortcut(key: &Key) -> bool {
    let s = state();
    if s.every_key.get() {
        return false;
    }
    let hit = linux_command(&s.menus.borrow(), key, s.browser_commands.get());
    match hit {
        Some(MatchTarget::Command(tag)) if for_text(key) => {
            emit(Event::Key(Key { menu: Some(tag), ..key.clone() }));
            true
        }
        hit => hit.is_some_and(|hit| run(hit, key.repeat)),
    }
}

/// The keys from before the menu had Linux ones: Super as Command, and
/// Ctrl+Shift for every key Command has.
pub(super) fn shortcut(key: &Key) -> bool {
    let s = state();
    if s.every_key.get() {
        return false;
    }
    let hit = match_shortcut(&s.menus.borrow(), key, s.browser_commands.get());
    hit.is_some_and(|hit| run(hit, key.repeat))
}

/// A command by its keys, typed in a page, and the key that was pressed.
pub(super) fn command(tag: isize, hardware: u32) {
    let repeats = !state().down.borrow_mut().insert(hardware);
    run(MatchTarget::Command(tag), repeats);
}

/// A key let go in a page.
pub(super) fn released(hardware: u32) {
    state().down.borrow_mut().remove(&hardware);
}

/// Does what a key says, which `repeats` where it is held down.
fn run(target: MatchTarget, repeats: bool) -> bool {
    match target {
        MatchTarget::Command(tag) => {
            let s = state();
            s.repeats.set(repeats);
            emit(Event::Command(tag));
            s.repeats.set(false);
            true
        }
        MatchTarget::Action(action) => menus::execute_action(action),
    }
}

/// The buttons of the mouse that are down, each a bit by its number: every
/// press of one is told once, and so is its release.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Buttons(u32);

impl Buttons {
    /// As the App numbers them: the left one, the right one, the middle one,
    /// then the others as GDK has them.
    fn number(button: u32) -> usize {
        match button {
            1 => 0,
            3 => 1,
            2 => 2,
            n => n.saturating_sub(1).min(31) as usize,
        }
    }

    fn has(self, button: usize) -> bool {
        self.0 & (1 << button) != 0
    }

    fn with(self, button: usize) -> Self {
        Self(self.0 | 1 << button)
    }

    fn without(self, button: usize) -> Self {
        Self(self.0 & !(1 << button))
    }

    /// What the pointer drags by.
    fn first(self) -> Option<usize> {
        (self.0 != 0).then(|| self.0.trailing_zeros() as usize)
    }
}

fn mouse(controller: Ptr, kind: MouseKind, button: usize, count: i32, x: f64, y: f64) {
    let s = state();
    let scale = here().size().2;
    let (x, y) = (x * scale, y * scale);
    s.pointer.set((x, y));
    let raw_state = unsafe { gtk_event_controller_get_current_event_state(controller) };
    let mask_mods = mods(raw_state);
    let sides = resync_sides(s.sides.get(), mask_mods, 0);
    s.sides.set(sides);
    let held = mask_mods | sides;
    if kind == MouseKind::Down {
        s.pressed.set(s.pressed.get().with(button));
        unsafe {
            gtk_widget_grab_focus(s.area);
        }
    }
    if kind == MouseKind::Up {
        s.pressed.set(s.pressed.get().without(button));
    }
    s.dragging
        .set(unsafe { gtk_event_controller_get_current_event(controller) });
    s.drag_clicks.set(count.max(0) as usize);
    let _ = here().mouse(kind, button, x, y, held, count.max(0) as usize);
    s.dragging.set(ptr::null_mut());
    s.drag_clicks.set(0);
    // The compositor took the press to move the window and ends the move
    // itself: GTK never hears that button let go. Its press is let go of
    // here, and the App's with it, as GTK's own title bar does; else the
    // next press was lost and nothing lit under the pointer until then.
    if s.moving.replace(false) {
        s.pressed.set(Buttons::default());
        unsafe { gtk_event_controller_reset(controller) };
        let _ = here().mouse(MouseKind::Up, button, x, y, held, 1);
    }
}

pub(super) fn decoration_layout() -> String {
    let settings = unsafe { gtk_settings_get_default() };
    if settings.is_null() || !unsafe { has_setting(settings, c"gtk-decoration-layout") } {
        return "menu:minimize,maximize,close".into();
    }
    unsafe { string_setting(settings, c"gtk-decoration-layout") }
}

/// Whether the person asked the desktop for less motion: by the setting for
/// it (GTK 4.22), or by turning its animations off, GTK's
/// `gtk-enable-animations`.
pub(super) fn less_motion() -> bool {
    // SAFETY: GTK is initialized before a window asks.
    unsafe {
        let settings = gtk_settings_get_default();
        if choice(settings, MOTION) == Some(MOTION_LESS) {
            return true;
        }
        if settings.is_null() || !has_setting(settings, c"gtk-enable-animations") {
            return false;
        }
        let mut v = Value { kind: 0, data: [0; 2] };
        g_value_init(&mut v, G_TYPE_BOOLEAN);
        g_object_get_property(settings, c"gtk-enable-animations".as_ptr(), &mut v);
        let moves = g_value_get_boolean(&v) != 0;
        g_value_unset(&mut v);
        !moves
    }
}

/// Whether the person asked the desktop for more contrast: where GTK knows of
/// that (4.20), else by its theme, which is one for that by name.
pub(super) fn more_contrast() -> bool {
    // SAFETY: GTK is initialized before a window asks.
    unsafe {
        let settings = gtk_settings_get_default();
        if let Some(contrast) = choice(settings, CONTRAST) {
            return contrast == CONTRAST_MORE;
        }
        if settings.is_null() || !has_setting(settings, c"gtk-theme-name") {
            return false;
        }
        let theme = string_setting(settings, c"gtk-theme-name").to_lowercase();
        theme.starts_with("highcontrast") || theme.contains("-hc")
    }
}

/// A right press (1) or a middle press (2) on the strip's empty room, as
/// the desktop says for a title bar: GTK's `gtk-titlebar-right-click` and
/// `gtk-titlebar-middle-click`.
pub(super) fn title_bar_press(button: usize) -> bool {
    let s = state();
    let event = s.dragging.get();
    let key = match button {
        1 => c"gtk-titlebar-right-click",
        2 => c"gtk-titlebar-middle-click",
        _ => return false,
    };
    if event.is_null() || unsafe { gtk_window_is_fullscreen(s.native) != 0 } {
        return false;
    }
    unsafe {
        let settings = gtk_settings_get_default();
        let action = if settings.is_null() || !has_setting(settings, key) { String::new() } else { string_setting(settings, key) };
        let surface = gdk_event_get_surface(event);
        match action.as_str() {
            "menu" => {
                gdk_toplevel_show_window_menu(surface, event);
            }
            "minimize" => gtk_window_minimize(s.native),
            "lower" => {
                gdk_toplevel_lower(surface);
            }
            "toggle-maximize" | "toggle-maximize-horizontally" | "toggle-maximize-vertically" => {
                if gtk_window_is_maximized(s.native) != 0 {
                    gtk_window_unmaximize(s.native);
                } else {
                    gtk_window_maximize(s.native);
                }
            }
            _ => return false,
        }
    }
    true
}

pub(super) fn begin_move() -> bool {
    let s = state();
    let event = s.dragging.get();
    if event.is_null() || unsafe { gtk_window_is_fullscreen(s.native) != 0 } {
        return false;
    }
    if s.drag_clicks.get() >= 2 {
        // What a double click on a title bar does is the desktop's to say.
        unsafe {
            let surface = gdk_event_get_surface(event);
            match string_setting(gtk_settings_get_default(), c"gtk-titlebar-double-click").as_str() {
                "none" => return false,
                "minimize" => gtk_window_minimize(s.native),
                "lower" => {
                    gdk_toplevel_lower(surface);
                }
                "menu" => {
                    gdk_toplevel_show_window_menu(surface, event);
                }
                _ if gtk_window_is_maximized(s.native) != 0 => gtk_window_unmaximize(s.native),
                _ => gtk_window_maximize(s.native),
            }
        }
        return true;
    }
    let (mut sx, mut sy) = (0.0, 0.0);
    unsafe {
        if gdk_event_get_position(event, &mut sx, &mut sy) == 0 {
            let (x, y) = s.pointer.get();
            let scale = here().size().2;
            (sx, sy) = (x / scale, y / scale);
        }
        s.moving.set(true);
        gdk_toplevel_begin_move(
            gdk_event_get_surface(event),
            gdk_event_get_device(event),
            1,
            sx,
            sy,
            gdk_event_get_time(event),
        );
    }
    true
}

/// The button a gesture's press or release is of.
fn button_of(gesture: Ptr) -> usize {
    Buttons::number(unsafe { gtk_gesture_single_get_current_button(gesture) })
}

extern "C" fn down(g: Ptr, count: i32, x: f64, y: f64, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let s = state();
    mouse(g, MouseKind::Down, button_of(g), count, x, y);
    s.told.set(true);
    let popup = s.popover.get();
    if !popup.is_null() && unsafe { gtk_widget_get_visible(popup) != 0 } {
        s.pressed.set(Buttons::default());
        unsafe {
            gtk_gesture_set_state(g, GTK_EVENT_SEQUENCE_CLAIMED);
        }
    }
}
extern "C" fn up(g: Ptr, count: i32, x: f64, y: f64, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let s = state();
    mouse(g, MouseKind::Up, button_of(g), count, x, y);
    s.told.set(true);
}
extern "C" fn motion(g: Ptr, x: f64, y: f64, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let held = state().pressed.get().first();
    let kind = if held.is_some() { MouseKind::Dragged } else { MouseKind::Moved };
    mouse(g, kind, held.unwrap_or(0), 0, x, y);
}
/// Whether a press, or a button let go of, is still to be told, with these
/// buttons down. Not where the gesture `told` of it just before: a menu that
/// opened, or the window that moves with the press, has let go of all since.
fn untold(held: Buttons, told: bool, kind: MouseKind, button: usize) -> bool {
    !told && held.has(button) != (kind == MouseKind::Down)
}

/// Tells what GTK's gesture keeps to itself. With one button down, a press of
/// another has it give up both: it tells neither that press nor either
/// button let go of, and what was dragged stayed on the pointer until the
/// next press. GTK asks this one after the gesture, of every event.
extern "C" fn unheard(g: Ptr, event: Ptr, window: Ptr) -> i32 {
    // What the gesture told of may have closed the window.
    let Some(_here) = Here::of(window) else { return 0 };
    let s = state();
    let told = s.told.replace(false);
    let kind = match unsafe { gdk_event_get_event_type(event) } {
        GDK_BUTTON_PRESS => MouseKind::Down,
        GDK_BUTTON_RELEASE => MouseKind::Up,
        _ => return 0,
    };
    let button = Buttons::number(unsafe { gdk_button_event_get_button(event) });
    if untold(s.pressed.get(), told, kind, button) {
        let ((x, y), scale) = (s.pointer.get(), here().size().2);
        mouse(g, kind, button, 1, x / scale, y / scale);
    }
    0
}
extern "C" fn leave(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    emit(Event::Left);
}
/// GTK tells both ends of a scroll of the fingers, of a wheel neither.
extern "C" fn scroll_begins(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    state().scrolls.set(true);
}
extern "C" fn scroll_ends(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let s = state();
    if s.scrolls.replace(false) {
        let (x, y) = s.pointer.get();
        emit(Event::Scroll(Scroll { dx: 0., dy: 0., precise: true, glide: Glide::Left, x, y, modifiers: s.sides.get() }));
    }
}
extern "C" fn scroll(g: Ptr, dx: f64, dy: f64, window: Ptr) -> i32 {
    let Some(_here) = Here::of(window) else { return 0 };
    let s = state();
    let (x, y) = s.pointer.get();
    let raw_state = unsafe { gtk_event_controller_get_current_event_state(g) };
    let mask_mods = mods(raw_state);
    let sides = resync_sides(s.sides.get(), mask_mods, 0);
    s.sides.set(sides);
    let precise = unsafe { gtk_event_controller_scroll_get_unit(g) } != 0;
    emit(Event::Scroll(Scroll {
        dx: -dx,
        dy: -dy,
        precise,
        glide: if s.scrolls.get() { Glide::Held } else { Glide::Wheel },
        x,
        y,
        modifiers: mask_mods | sides,
    }));
    1
}
extern "C" fn pinch_begins(_: Ptr, _: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    state().apart.set(1.);
}
/// GTK says how far apart the fingers are to how they began.
extern "C" fn pinch(g: Ptr, apart: f64, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    let s = state();
    if !apart.is_finite() || apart <= 0. {
        return;
    }
    let by = Some(apart / s.apart.replace(apart));
    let (mut x, mut y, scale) = (0., 0., here().size().2);
    let (x, y) = if unsafe { gtk_gesture_get_bounding_box_center(g, &raw mut x, &raw mut y) } != 0 { (x * scale, y * scale) } else { s.pointer.get() };
    emit(Event::Pinch(Pinch { by, x, y }));
}
extern "C" fn held(target: Ptr, _: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    // SAFETY: the target's own value, null where nothing is read, and the
    // list in it, both its while this runs.
    let files = unsafe {
        let value = gtk_drop_target_get_value(target);
        if value.is_null() || (*value).kind == 64 {
            0
        } else {
            let mut file = gdk_file_list_get_files(g_value_get_boxed(value));
            let mut files = 0;
            while !file.is_null() {
                files += 1;
                file = (*file).next;
            }
            files
        }
    };
    crate::drag::hold(files);
    here().request_frame();
}

extern "C" fn no_more_held(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    crate::drag::hold(0);
    here().request_frame();
}

extern "C" fn dropped(_: Ptr, value: *const Value, x: f64, y: f64, window: Ptr) -> i32 {
    let Some(_here) = Here::of(window) else { return 0 };
    crate::drag::hold(0);
    let mut items = Vec::new();
    // SAFETY: GTK owns the GValue and list through this callback.
    unsafe {
        if (*value).kind == 64 {
            items.push(Dropped::Text(text(g_value_get_string(value))));
        } else {
            let mut file = gdk_file_list_get_files(g_value_get_boxed(value));
            while !file.is_null() {
                // A link from a browser comes as a file too, with an address
                // and no path.
                let path = g_file_get_path((*file).data);
                let at = if path.is_null() { g_file_get_uri((*file).data) } else { path };
                if !at.is_null() {
                    items.push(if path.is_null() { Dropped::Text(text(at)) } else { Dropped::File(text(at)) });
                    g_free(at.cast());
                }
                file = (*file).next;
            }
        }
    }
    if items.is_empty() {
        return 0;
    }
    let scale = here().size().2;
    emit(Event::Drop {
        items,
        x: x * scale,
        y: y * scale,
    });
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_down(code: u16, modifiers: usize, chars: &str, base: &str, shifted: &str) -> Key {
        Key {
            kind: Some(KeyKind::Down),
            code,
            modifiers,
            characters: chars.into(),
            base: base.into(),
            shifted: shifted.into(),
            ..Key::default()
        }
    }

    #[test]
    fn each_button_held_is_told_by_itself_and_the_first_drags() {
        let none = Buttons::default();
        assert_eq!((none.first(), none.has(0)), (None, false));
        let left = none.with(Buttons::number(1));
        assert_eq!((left.first(), left.has(0), left.has(1)), (Some(0), true, false));
        // The right one pressed over it, and the left one let go of first.
        let both = left.with(Buttons::number(3));
        assert_eq!((both.first(), both.has(1)), (Some(0), true));
        assert_eq!(both.without(0).first(), Some(1));
        assert_eq!(both.without(0).without(1), none);
        // The middle one, the ones at a mouse's side, and none by a number
        // beyond all.
        assert_eq!([2, 8, 9, 400].map(Buttons::number), [2, 7, 8, 31]);
    }

    #[test]
    fn a_press_is_told_once_also_where_it_opened_a_menu_or_moves_the_window() {
        let none = Buttons::default();
        let left = none.with(0);
        // The gesture tells of a press and of its button let go of.
        assert!(!untold(left, true, MouseKind::Down, 0) && !untold(none, true, MouseKind::Up, 0));
        // It keeps another one pressed over it to itself, and both let go of.
        assert!(untold(left, false, MouseKind::Down, 1));
        assert!(untold(left.with(1), false, MouseKind::Up, 0) && untold(none.with(1), false, MouseKind::Up, 1));
        // A menu that opened, or the window that moves, let go of the button
        // that was told of just before.
        assert!(!untold(none, true, MouseKind::Down, 0) && !untold(none, true, MouseKind::Down, 1));
        // The press that puts a menu away is the menu's: what is let go of
        // after it is of no button that is down here.
        assert!(!untold(none, false, MouseKind::Up, 0));
    }

    #[test]
    fn modifier_state_tracks_sides_and_post_event_flags() {
        // Left Shift press (mask before press is 0).
        let (sides, held) = update_modifier(0x38, 0, 0, true).unwrap();
        assert_eq!(sides, LEFT_SHIFT);
        assert_eq!(held, SHIFT | LEFT_SHIFT);
        // Repeated Left Shift press is ignored.
        assert_eq!(update_modifier(0x38, SHIFT, sides, true), None);
        // Right Shift press while Left Shift is held.
        let (sides, held) = update_modifier(0x3c, SHIFT, sides, true).unwrap();
        assert_eq!(sides, LEFT_SHIFT | RIGHT_SHIFT);
        assert_eq!(held, SHIFT | LEFT_SHIFT | RIGHT_SHIFT);
        // Left Shift release while Right Shift remains down.
        let (sides, held) = update_modifier(0x38, SHIFT, sides, false).unwrap();
        assert_eq!(sides, RIGHT_SHIFT);
        assert_eq!(held, SHIFT | RIGHT_SHIFT);
        // Right Shift release clears SHIFT completely.
        let (sides, held) = update_modifier(0x3c, SHIFT, sides, false).unwrap();
        assert_eq!(sides, 0);
        assert_eq!(held, 0);
        // CapsLock toggles on press and ignores release.
        let (_, held) = update_modifier(0x39, 0, 0, true).unwrap();
        assert_eq!(held, CAPS_LOCK);
        assert_eq!(update_modifier(0x39, CAPS_LOCK, 0, false), None);
        let (_, held) = update_modifier(0x39, CAPS_LOCK, 0, true).unwrap();
        assert_eq!(held, 0);
    }

    #[test]
    fn keycode_mapping_covers_caps_numlock_kp_and_iso() {
        assert_eq!(code(0xffe5, 66), 0x39); // CapsLock
        assert_eq!(code(0xff7f, 77), 0x47); // NumLock
        assert_eq!(code(0xffbd, 125), 0x51); // KP_Equal
        assert_eq!(code(0xffe7, 64), 0x3a); // Meta_L -> LeftAlt
        assert_eq!(code(0xffe8, 108), 0x3d); // Meta_R -> RightAlt
        assert_eq!(code(0x3c, 94), 0x0a); // ISO 102nd key
        assert_eq!(code(0xff95, 79), HOME_KEY); // KP_Home
    }

    #[test]
    fn option_is_alt_respects_all_modes_and_linux_consumed_alt() {
        assert!(option_is_alt(
            OptionKey::Alt,
            Some("com.apple.keylayout.Turkish-QWERTY-PC"),
            OPTION,
            true
        ));
        assert!(!option_is_alt(
            OptionKey::Types,
            Some("com.apple.keylayout.US"),
            OPTION,
            false
        ));
        assert!(option_is_alt(OptionKey::LeftAlt, None, OPTION | LEFT_OPTION, false));
        assert!(!option_is_alt(OptionKey::LeftAlt, None, OPTION | RIGHT_OPTION, false));
        assert!(option_is_alt(OptionKey::RightAlt, None, OPTION | RIGHT_OPTION, false));
        assert!(!option_is_alt(OptionKey::RightAlt, None, OPTION | LEFT_OPTION, false));
        // Pretended layout in tests matches macOS US layout list.
        assert!(option_is_alt(
            OptionKey::AltOnUsLayouts,
            Some("com.apple.keylayout.US"),
            OPTION,
            false
        ));
        assert!(!option_is_alt(
            OptionKey::AltOnUsLayouts,
            Some("com.apple.keylayout.Turkish-QWERTY-PC"),
            OPTION,
            false
        ));
        // Real Linux GTK window: Alt is Alt unless XKB consumed Alt to shift levels.
        assert!(option_is_alt(OptionKey::AltOnUsLayouts, None, OPTION, false));
        assert!(!option_is_alt(OptionKey::AltOnUsLayouts, None, OPTION, true));
    }

    #[test]
    fn shortcuts_handle_shifted_symbols_and_linux_ctrl_shift() {
        static SAMPLE: &[(&str, &[MenuItem])] = &[
            (
                "Moonship",
                &[
                    MenuItem::Command("Settings…", 1, ",", COMMAND),
                    MenuItem::Action("Hide Moonship", c"hide:", "h", COMMAND),
                ],
            ),
            (
                "File",
                &[
                    MenuItem::Command("New Terminal", 2, "t", COMMAND),
                    MenuItem::Command("New Helper", 54, "t", COMMAND | OPTION),
                ],
            ),
            (
                "Edit",
                &[
                    MenuItem::Action("Copy", c"copy:", "c", COMMAND),
                    MenuItem::Action("Paste", c"paste:", "v", COMMAND),
                    MenuItem::Command("Copy Mode", 53, "c", COMMAND | SHIFT),
                ],
            ),
            (
                "View",
                &[
                    MenuItem::Command("Command Palette…", 57, "p", COMMAND | SHIFT),
                    MenuItem::Command("Hide Sidebar", 26, "/", COMMAND),
                    MenuItem::Command("Toggle Browser Pane", 55, "b", COMMAND | SHIFT),
                    MenuItem::Command("Mark Up Browser Screenshot…", 61, "m", COMMAND | SHIFT),
                    MenuItem::Command("Bigger", 11, "+", COMMAND),
                    MenuItem::Hidden(11, "=", COMMAND),
                    MenuItem::Command("Scroll to Top", 15, "\u{f729}", COMMAND),
                ],
            ),
            (
                "Window",
                &[
                    MenuItem::Action("Minimize", c"performMiniaturize:", "m", COMMAND),
                    MenuItem::Command("Show Next Terminal", 3, "\t", CONTROL),
                    MenuItem::Command("Show Previous Terminal", 4, "\u{19}", CONTROL | SHIFT),
                    MenuItem::Command("Go to Terminal…", 25, "p", COMMAND),
                    MenuItem::Command("Focus Pane Left", 36, "\u{f702}", COMMAND | OPTION),
                ],
            ),
        ];

        // Turkish ⌘/ (⌘⇧7 where base='7', shifted='/') matches Hide Sidebar.
        let tr_slash = key_down(0x1a, COMMAND | SHIFT, "/", "7", "/");
        assert_eq!(match_shortcut(SAMPLE, &tr_slash, false), Some(MatchTarget::Command(26)));

        // US ⌘+ (⌘⇧= where base='=', shifted='+') matches Bigger.
        let us_plus = key_down(0x18, COMMAND | SHIFT, "+", "=", "+");
        assert_eq!(match_shortcut(SAMPLE, &us_plus, false), Some(MatchTarget::Command(11)));

        // ⌘⇧C matches Copy Mode, not Copy.
        let cmd_shift_c = key_down(0x08, COMMAND | SHIFT, "C", "c", "C");
        assert_eq!(
            match_shortcut(SAMPLE, &cmd_shift_c, false),
            Some(MatchTarget::Command(53))
        );

        // Linux Ctrl+Shift+C / V match Copy / Paste; Ctrl+Shift+, matches Settings.
        let cs_c = key_down(0x08, CONTROL | SHIFT, "C", "c", "C");
        assert_eq!(
            match_shortcut(SAMPLE, &cs_c, false),
            Some(MatchTarget::Action(b"copy:"))
        );
        let cs_v = key_down(0x09, CONTROL | SHIFT, "V", "v", "V");
        assert_eq!(
            match_shortcut(SAMPLE, &cs_v, false),
            Some(MatchTarget::Action(b"paste:"))
        );
        let cs_comma = key_down(0x2b, CONTROL | SHIFT, "<", ",", "<");
        assert_eq!(match_shortcut(SAMPLE, &cs_comma, false), Some(MatchTarget::Command(1)));

        // Linux Ctrl+Shift+P opens Command Palette; Ctrl+Shift+Alt+T opens New Helper.
        let cs_p = key_down(0x23, CONTROL | SHIFT, "P", "p", "P");
        assert_eq!(match_shortcut(SAMPLE, &cs_p, false), Some(MatchTarget::Command(57)));
        let csa_t = key_down(0x11, CONTROL | SHIFT | OPTION, "T", "t", "T");
        assert_eq!(match_shortcut(SAMPLE, &csa_t, false), Some(MatchTarget::Command(54)));

        // Ctrl+Shift+Home matches Scroll to Top; Ctrl+Shift+Alt+Left matches Focus Pane Left.
        let cs_home = key_down(HOME_KEY, CONTROL | SHIFT, "\u{f729}", "\u{f729}", "\u{f729}");
        assert_eq!(match_shortcut(SAMPLE, &cs_home, false), Some(MatchTarget::Command(15)));
        let csa_left = key_down(LEFT_KEY, CONTROL | SHIFT | OPTION, "\u{f702}", "\u{f702}", "\u{f702}");
        assert_eq!(match_shortcut(SAMPLE, &csa_left, false), Some(MatchTarget::Command(36)));

        // Ctrl+Shift+Tab stays Show Previous Terminal.
        let cs_tab = key_down(TAB_KEY, CONTROL | SHIFT, "\u{19}", "\t", "\u{19}");
        assert_eq!(match_shortcut(SAMPLE, &cs_tab, false), Some(MatchTarget::Command(4)));

        // Ctrl+Shift+H does not swallow unsupported macOS hide: action.
        let cs_h = key_down(0x04, CONTROL | SHIFT, "H", "h", "H");
        assert_eq!(match_shortcut(SAMPLE, &cs_h, false), None);

        // Ctrl+Shift+B does not swallow when browser is unavailable; triggers when available.
        let cs_b = key_down(0x0b, CONTROL | SHIFT, "B", "b", "B");
        assert_eq!(match_shortcut(SAMPLE, &cs_b, false), None);
        assert_eq!(match_shortcut(SAMPLE, &cs_b, true), Some(MatchTarget::Command(55)));

        // Ctrl+Shift+M minimizes when browser is unavailable, marks up when available.
        let cs_m = key_down(0x2e, CONTROL | SHIFT, "M", "m", "M");
        assert_eq!(
            match_shortcut(SAMPLE, &cs_m, false),
            Some(MatchTarget::Action(b"performMiniaturize:"))
        );
        assert_eq!(match_shortcut(SAMPLE, &cs_m, true), Some(MatchTarget::Command(61)));

        // Russian layout Ctrl+Shift+С (code 0x08) maps to Copy via non-Latin US fallback.
        let ru_cs_c = key_down(0x08, CONTROL | SHIFT, "С", "с", "С");
        assert_eq!(
            match_shortcut(SAMPLE, &ru_cs_c, false),
            Some(MatchTarget::Action(b"copy:"))
        );
    }

    #[test]
    fn the_keys_the_menu_shows_reach_their_commands_on_any_keyboard() {
        let app = menus::sample::APP;
        let hit = |code, held, base: &str, shifted: &str| {
            linux_command(app, &key_down(code, held, "", base, shifted), false)
        };
        let command = |tag| Some(MatchTarget::Command(tag));
        const CS: usize = CONTROL | SHIFT;

        assert_eq!(hit(0x11, CS, "t", "T"), command(2));
        assert_eq!(hit(0x0b, CS | OPTION, "b", "B"), command(26));
        assert_eq!(hit(0x08, CS, "c", "C"), Some(MatchTarget::Action(b"copy:")));
        assert_eq!(hit(0x09, CS, "v", "V"), Some(MatchTarget::Action(b"paste:")));
        // No Super: the list of Terminals, copy mode, finding backward, a pane below.
        assert_eq!(hit(0x1f, CS, "o", "O"), command(25));
        assert_eq!(hit(0x25, CS, "l", "L"), command(69));
        assert_eq!(hit(0x2d, CS, "n", "N"), command(81));
        assert_eq!(hit(0x05, CS | OPTION, "g", "G"), command(67));
        assert_eq!(hit(0x23, CS, "p", "P"), command(57));
        assert_eq!(hit(0x07, CS, "x", "X"), command(53));
        assert_eq!(hit(0x04, CS, "h", "H"), command(10));
        assert_eq!(hit(0x02, CS | OPTION, "d", "D"), command(20));
        assert_eq!(hit(RETURN_KEY, CS, "\r", "\r"), command(40));
        // The text's size: Ctrl with plus, minus and zero, wherever the plus is.
        assert_eq!(hit(0x18, CONTROL | SHIFT, "=", "+"), command(11));
        assert_eq!(hit(0x18, CONTROL, "=", "+"), command(11));
        assert_eq!(hit(0x1e, CONTROL, "+", "*"), command(11)); // German
        assert_eq!(hit(0x15, CONTROL | SHIFT, "4", "+"), command(11)); // Turkish
        assert_eq!(hit(0x1b, CONTROL, "-", "_"), command(12));
        assert_eq!(hit(0x1d, CONTROL, "0", ")"), command(13));
        assert_eq!(hit(0x67, 0, "", ""), Some(MatchTarget::Action(b"toggleFullScreen:")));
        // Panes by Ctrl+Shift and an arrow, dividers by Alt+Shift and one.
        assert_eq!(hit(LEFT_KEY, CS, "\u{f702}", "\u{f702}"), command(36));
        assert_eq!(hit(DOWN_KEY, CS, "\u{f701}", "\u{f701}"), command(39));
        assert_eq!(hit(LEFT_KEY, OPTION | SHIFT, "\u{f702}", "\u{f702}"), command(47));
        assert_eq!(hit(TAB_KEY, CONTROL, "\t", "\u{19}"), command(3));
        assert_eq!(hit(TAB_KEY, CS, "\t", "\u{19}"), command(4));
        assert_eq!(hit(0x12, CS, "1", "!"), command(27));
        // A Russian keyboard reaches a letter's command by the key's place.
        assert_eq!(hit(0x1f, CS, "щ", "Щ"), command(25));

        // What is typed, and what belongs to the program, is no command.
        assert_eq!(hit(0x1f, 0, "o", "O"), None);
        assert_eq!(hit(0x1f, SHIFT, "o", "O"), None);
        assert_eq!(hit(0x08, CONTROL, "c", "C"), None);
        assert_eq!(hit(0x1f, CONTROL, "o", "O"), None);
        assert_eq!(hit(LEFT_KEY, CONTROL, "\u{f702}", "\u{f702}"), None);
        assert_eq!(hit(LEFT_KEY, SHIFT, "\u{f702}", "\u{f702}"), None);
        assert_eq!(hit(0x74, SHIFT, "\u{f72c}", "\u{f72c}"), None);
        assert_eq!(hit(0x2c, CONTROL, "/", "?"), None);
        // Ctrl+/ of a Turkish keyboard, where Shift and 7 type the slash, and
        // Ctrl+Enter stay the program's. Elsewhere the 7 is the seventh Terminal.
        assert_eq!(hit(0x1a, CS, "7", "/"), None);
        assert_eq!(hit(0x1a, CS, "7", "&"), command(33));
        assert_eq!(hit(0x2c, CS, "/", "?"), command(26));
        assert_eq!(hit(RETURN_KEY, CONTROL, "\r", "\r"), None);
        // Chromium's commands have keys only where Chromium is.
        assert_eq!(hit(0x0b, CS, "b", "B"), None);
        assert_eq!(hit(0x2e, CS, "m", "M"), None);
        let with_browser = |code, base: &str| match_linux(app, &key_down(code, CS, "", base, ""), true);
        assert_eq!(with_browser(0x0b, "b"), command(55));
        assert_eq!(with_browser(0x2e, "m"), command(61));
        let mut up = key_down(0x11, CS, "", "t", "T");
        up.kind = Some(KeyKind::Up);
        assert_eq!(match_linux(app, &up, false), None);
    }

    #[test]
    fn the_keys_from_before_still_reach_their_commands() {
        let app = menus::sample::APP;
        let old = |code, held, base: &str, shifted: &str| match_shortcut(app, &key_down(code, held, "", base, shifted), false);
        let command = |tag| Some(MatchTarget::Command(tag));
        // Super as Command, where the desktop leaves it to the window.
        assert_eq!(old(0x23, COMMAND, "p", "P"), command(25));
        assert_eq!(old(0x08, COMMAND | SHIFT, "c", "C"), command(53));
        assert_eq!(old(0x03, CONTROL | COMMAND, "f", "F"), Some(MatchTarget::Action(b"toggleFullScreen:")));
        assert_eq!(old(LEFT_KEY, CONTROL | COMMAND, "\u{f702}", "\u{f702}"), command(47));
        // Ctrl+Shift for Command, and Ctrl+Shift+Alt with an arrow on KDE.
        assert_eq!(old(0x1b, CONTROL | SHIFT, "-", "_"), command(12));
        assert_eq!(old(0x2b, CONTROL | SHIFT, ",", "<"), command(1));
        assert_eq!(old(LEFT_KEY, CONTROL | SHIFT | OPTION, "\u{f702}", "\u{f702}"), command(36));
        assert_eq!(old(0x2e, CONTROL | SHIFT, "m", "M"), Some(MatchTarget::Action(b"performMiniaturize:")));
    }

    /// Find's letter with one more key held is no command's: neither Find's,
    /// nor Find and Replace's, whose own key here is an H.
    #[test]
    fn the_letter_of_find_with_more_held_is_nobodys() {
        static EDIT: &[(&str, &[MenuItem])] = &[(
            "Edit",
            &[
                MenuItem::Command("Find…", 8, "f", COMMAND),
                MenuItem::Command("Find and Replace…", 323, "f", COMMAND | OPTION),
                MenuItem::Command("Terminal 1", 27, "1", COMMAND),
            ],
        )];
        let command = |tag| Some(MatchTarget::Command(tag));
        // As a press goes: the keys the menu shows, then those from before.
        let hit = |held, base: &str, shifted: &str| {
            let key = key_down(if base == "f" { 0x03 } else { 0x12 }, held, "", base, shifted);
            linux_command(EDIT, &key, false).or_else(|| match_shortcut(EDIT, &key, false))
        };
        assert_eq!(hit(CONTROL | SHIFT, "f", "F"), command(8));
        assert_eq!(hit(COMMAND, "f", "F"), command(8));
        assert_eq!(hit(COMMAND | OPTION, "f", "F"), command(323));
        assert_eq!(hit(COMMAND | SHIFT, "f", "F"), None);
        assert_eq!(hit(CONTROL | SHIFT | OPTION, "f", "F"), None);
        assert_eq!(hit(CONTROL, "f", "F"), None);
        // A digit that a French keyboard types with Shift is that digit's.
        assert_eq!(hit(COMMAND | SHIFT, "&", "1"), command(27));
        // One's own command there has both keys.
        static OWN: &[(&str, &[MenuItem])] = &[("Edit", &[MenuItem::Command("Find…", 8, "f", COMMAND), MenuItem::Command("Copy Mode", 53, "f", COMMAND | SHIFT)])];
        for held in [COMMAND | SHIFT, CONTROL | SHIFT | OPTION] {
            let key = key_down(0x03, held, "", "f", "F");
            assert_eq!(linux_command(OWN, &key, false).or_else(|| match_shortcut(OWN, &key, false)), command(53));
        }
    }

    #[test]
    fn control_characters_work_across_us_turkish_and_russian() {
        assert_eq!(characters_for_key(0x08, 0x63, CONTROL, "c", "C"), "\x03");
        assert_eq!(characters_for_key(0x09, 0x06cd, CONTROL, "м", "М"), "\x16");
        assert_eq!(characters_for_key(0x1a, 0x2f, CONTROL | SHIFT, "7", "/"), "\x1f");
        assert_eq!(characters_for_key(RETURN_KEY, 0xff0d, 0, "\r", "\r"), "\r");
    }
}
