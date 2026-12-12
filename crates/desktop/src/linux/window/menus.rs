use super::*;
use modifiers::{COMMAND, CONTROL, OPTION, SHIFT};

const GTK_POPOVER_MENU_NESTED: u32 = 1;
const GTK_ALIGN_START: i32 = 1;

const ACT_COPY: usize = 1;
const ACT_PASTE: usize = 2;
const ACT_FULLSCREEN: usize = 3;
const ACT_MINIMIZE: usize = 4;
const ACT_ZOOM: usize = 5;
const ACT_FRONT: usize = 6;

fn action_spec(action: &[u8]) -> Option<(usize, &'static str)> {
    Some(match action {
        b"copy:" => (ACT_COPY, "act-copy"),
        b"paste:" => (ACT_PASTE, "act-paste"),
        b"toggleFullScreen:" => (ACT_FULLSCREEN, "act-fullscreen"),
        b"performMiniaturize:" => (ACT_MINIMIZE, "act-minimize"),
        b"performZoom:" => (ACT_ZOOM, "act-zoom"),
        b"arrangeInFront:" => (ACT_FRONT, "act-front"),
        _ => return None,
    })
}

fn action_bytes(id: usize) -> Option<&'static [u8]> {
    Some(match id {
        ACT_COPY => b"copy:",
        ACT_PASTE => b"paste:",
        ACT_FULLSCREEN => b"toggleFullScreen:",
        ACT_MINIMIZE => b"performMiniaturize:",
        ACT_ZOOM => b"performZoom:",
        ACT_FRONT => b"arrangeInFront:",
        _ => return None,
    })
}

pub(super) fn is_linux_action(action: &[u8]) -> bool {
    action_spec(action).is_some()
}

/// Omit macOS-only items and unavailable browser commands from the visible GTK
/// menu so Linux never advertises settings or actions it does not implement.
pub(super) fn is_linux_command(title: &str, browser: bool) -> bool {
    if title == "Secure Keyboard Entry" {
        return false;
    }
    if title.contains("Browser") && !browser {
        return false;
    }
    true
}

pub(super) fn execute_action(action: &[u8]) -> bool {
    let s = state();
    match action {
        b"copy:" => emit(Event::Copy),
        b"paste:" => VIEW.read_paste(),
        b"toggleFullScreen:" => {
            let full = if HIDDEN.get() {
                s.fullscreen.get()
            } else {
                unsafe { gtk_window_is_fullscreen(s.native) != 0 }
            };
            if full {
                VIEW.exit_full_screen();
            } else {
                VIEW.enter_full_screen();
            }
        }
        b"performMiniaturize:" => unsafe { gtk_window_minimize(s.native) },
        b"performZoom:" => unsafe {
            if gtk_window_is_maximized(s.native) != 0 {
                gtk_window_unmaximize(s.native);
            } else {
                gtk_window_maximize(s.native);
            }
        },
        b"arrangeInFront:" => VIEW.bring_forward(),
        _ => return false,
    }
    true
}

fn escape_label(title: &str) -> String {
    title.replace('_', "__")
}

fn command_action_name(tag: isize) -> String {
    if tag < 0 {
        format!("cmd-n{}", tag.unsigned_abs())
    } else {
        format!("cmd-{tag}")
    }
}

fn accel_key(key: &str) -> Option<&str> {
    match key {
        "" => None,
        "\t" | "\u{19}" => Some("Tab"),
        "\r" => Some("Return"),
        "\u{f700}" => Some("Up"),
        "\u{f701}" => Some("Down"),
        "\u{f702}" => Some("Left"),
        "\u{f703}" => Some("Right"),
        "\u{f729}" => Some("Home"),
        "\u{f72b}" => Some("End"),
        "\u{f72c}" => Some("Page_Up"),
        "\u{f72d}" => Some("Page_Down"),
        "," => Some("comma"),
        "/" => Some("slash"),
        "+" => Some("plus"),
        "=" => Some("equal"),
        "-" => Some("minus"),
        "[" => Some("bracketleft"),
        "]" => Some("bracketright"),
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => Some(s),
        _ => None,
    }
}

/// Format the Linux GTK accelerator hint matching `input::shortcut`.
fn linux_accel(key: &str, flags: usize, has_palette: bool, browser: bool) -> String {
    let Some(name) = accel_key(key) else {
        return String::new();
    };
    let held = flags & (CONTROL | OPTION | SHIFT | COMMAND);
    if held == 0 {
        return String::new();
    }
    let linux = if held == COMMAND {
        match key {
            "p" if has_palette => COMMAND,
            "m" if browser => COMMAND,
            _ => CONTROL | SHIFT,
        }
    } else if held == COMMAND | OPTION {
        CONTROL | OPTION | SHIFT
    } else if held == COMMAND | SHIFT && matches!(key, "p" | "b" | "m") {
        CONTROL | SHIFT
    } else {
        held
    };
    let mut out = String::new();
    if linux & CONTROL != 0 {
        out.push_str("<Control>");
    }
    if linux & OPTION != 0 {
        out.push_str("<Alt>");
    }
    if linux & COMMAND != 0 {
        out.push_str("<Super>");
    }
    if linux & SHIFT != 0 {
        out.push_str("<Shift>");
    }
    out.push_str(name);
    out
}

/// Use the very same accelerators in the command palette as the GTK menu.
pub fn shortcut_label(key: &str, flags: usize) -> String {
    let hint = linux_accel(key, flags, true, super::browser::available());
    let (prefix, key) = hint.rsplit_once('>').unwrap_or(("", ""));
    if key.is_empty() {
        return String::new();
    }
    let prefix = prefix.replace("<Control", "Ctrl").replace('<', "").replace('>', "+");
    let symbol = match key {
        "comma" => ",",
        "plus" => "+",
        "minus" => "-",
        "bracketleft" => "[",
        "bracketright" => "]",
        "slash" => "/",
        "equal" => "=",
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        key => key,
    };
    let suffix = if symbol.len() == 1 {
        symbol.to_ascii_uppercase()
    } else {
        symbol.into()
    };
    format!("{prefix}+{suffix}")
}

fn has_command_tag(s: &State, tag: isize) -> bool {
    s.menus.borrow().iter().any(|(_, items)| {
        items
            .iter()
            .any(|item| matches!(item, MenuItem::Command(_, t, ..) if *t == tag))
    })
}

fn menu_visible(s: &State) -> bool {
    let main = s.main_popover.get();
    let fallback = s.fallback_popover.get();
    unsafe {
        (!main.is_null() && gtk_widget_get_visible(main) != 0)
            || (!fallback.is_null() && gtk_widget_get_visible(fallback) != 0)
    }
}

fn rebuild_gtk_menu(s: &State) {
    if menu_visible(s) {
        s.menu_dirty.set(true);
        return;
    }
    s.menu_dirty.set(false);
    let menus = s.menus.borrow().clone();
    if menus.is_empty() {
        return;
    }
    let browser = super::browser::available();
    let has_palette = menus.iter().any(|(_, items)| {
        items
            .iter()
            .any(|item| matches!(item, MenuItem::Command(_, _, "p", f) if *f == COMMAND | SHIFT))
    });
    let titles = s.titles.borrow();
    let checked = s.checked.borrow();
    let full = s.fullscreen.get();

    // SAFETY: GTK/GIO objects are created and owned on the main thread.
    // Signal user_data carries integer command tags or small static action IDs.
    unsafe {
        let group = g_simple_action_group_new();
        let mut added_actions = HashSet::new();
        let root = g_menu_new();

        for (group_title, items) in &menus {
            let sub = g_menu_new();
            let mut section = g_menu_new();
            let mut section_count = 0usize;
            let mut sub_count = 0usize;

            for item in *items {
                match *item {
                    MenuItem::Separator => {
                        if section_count > 0 {
                            g_menu_append_section(sub, ptr::null(), section);
                            sub_count += 1;
                            g_object_unref(section);
                            section = g_menu_new();
                            section_count = 0;
                        }
                    }
                    MenuItem::Services | MenuItem::Hidden(..) => {}
                    MenuItem::Command(default_title, tag, key, flags) => {
                        if !is_linux_command(default_title, browser) {
                            continue;
                        }
                        let act_name = command_action_name(tag);
                        if added_actions.insert(act_name.clone()) {
                            let cname = name(&act_name);
                            let action = if checked.contains(&tag) {
                                g_simple_action_new_stateful(cname.as_ptr(), ptr::null_mut(), g_variant_new_boolean(1))
                            } else {
                                g_simple_action_new(cname.as_ptr(), ptr::null_mut())
                            };
                            g_signal_connect_data(
                                action,
                                c"activate".as_ptr(),
                                menu_command_activated as *const (),
                                tag as Ptr,
                                ptr::null_mut(),
                                0,
                            );
                            g_action_map_add_action(group, action);
                            g_object_unref(action);
                        }
                        let title = titles.get(&tag).map(String::as_str).unwrap_or(default_title);
                        let label = name(&escape_label(title));
                        let detailed = name(&format!("win.{act_name}"));
                        let gitem = g_menu_item_new(label.as_ptr(), detailed.as_ptr());
                        let accel = linux_accel(key, flags, has_palette, browser);
                        if !accel.is_empty() {
                            let caccel = name(&accel);
                            g_menu_item_set_attribute_value(
                                gitem,
                                c"accel".as_ptr(),
                                g_variant_new_string(caccel.as_ptr()),
                            );
                        }
                        g_menu_append_item(section, gitem);
                        g_object_unref(gitem);
                        section_count += 1;
                    }
                    MenuItem::Action(title, action_sel, key, flags) => {
                        let Some((act_id, act_name)) = action_spec(action_sel.to_bytes()) else {
                            continue;
                        };
                        if added_actions.insert(act_name.to_owned()) {
                            let cname = name(act_name);
                            let action = g_simple_action_new(cname.as_ptr(), ptr::null_mut());
                            g_signal_connect_data(
                                action,
                                c"activate".as_ptr(),
                                menu_action_activated as *const (),
                                act_id as Ptr,
                                ptr::null_mut(),
                                0,
                            );
                            g_action_map_add_action(group, action);
                            g_object_unref(action);
                        }
                        let shown = if act_id == ACT_FULLSCREEN && full {
                            "Exit Full Screen"
                        } else {
                            title
                        };
                        let label = name(&escape_label(shown));
                        let detailed = name(&format!("win.{act_name}"));
                        let gitem = g_menu_item_new(label.as_ptr(), detailed.as_ptr());
                        let accel = linux_accel(key, flags, has_palette, browser);
                        if !accel.is_empty() {
                            let caccel = name(&accel);
                            g_menu_item_set_attribute_value(
                                gitem,
                                c"accel".as_ptr(),
                                g_variant_new_string(caccel.as_ptr()),
                            );
                        }
                        g_menu_append_item(section, gitem);
                        g_object_unref(gitem);
                        section_count += 1;
                    }
                }
            }
            if section_count > 0 {
                g_menu_append_section(sub, ptr::null(), section);
                sub_count += 1;
            }
            g_object_unref(section);
            if sub_count > 0 {
                let glabel = name(&escape_label(group_title));
                g_menu_append_submenu(root, glabel.as_ptr(), sub);
            }
            g_object_unref(sub);
        }

        gtk_widget_insert_action_group(s.native, c"win".as_ptr(), group);
        let old_group = s.action_group.replace(group);
        if !old_group.is_null() {
            g_object_unref(old_group);
        }

        let main = s.main_popover.get();
        if main.is_null() {
            let pop = gtk_popover_menu_new_from_model_full(root, GTK_POPOVER_MENU_NESTED);
            connect(pop, c"closed", main_popover_closed as *const ());
            gtk_menu_button_set_popover(s.menu_button, pop);
            s.main_popover.set(pop);
        } else {
            gtk_popover_menu_set_menu_model(main, root);
        }
        let fallback = s.fallback_popover.get();
        if !fallback.is_null() {
            gtk_popover_menu_set_menu_model(fallback, root);
        }
        let old_model = s.menu_model.replace(root);
        if !old_model.is_null() {
            g_object_unref(old_model);
        }
    }
}

pub(super) fn sync_fullscreen() {
    if let Some(s) = current() {
        rebuild_gtk_menu(&s);
    }
}

pub(super) fn open_main_menu() {
    let Some(s) = current() else { return };
    if s.menu_model.get().is_null() {
        return;
    }
    unsafe {
        if gtk_widget_get_mapped(s.menu_button) != 0 {
            let pop = s.main_popover.get();
            if !pop.is_null() && gtk_widget_get_visible(pop) != 0 {
                gtk_menu_button_popdown(s.menu_button);
            } else {
                gtk_menu_button_popup(s.menu_button);
            }
            return;
        }
        let mut fallback = s.fallback_popover.get();
        if fallback.is_null() {
            fallback = gtk_popover_menu_new_from_model_full(s.menu_model.get(), GTK_POPOVER_MENU_NESTED);
            gtk_popover_set_has_arrow(fallback, 0);
            gtk_widget_set_halign(fallback, GTK_ALIGN_START);
            connect(fallback, c"closed", main_popover_closed as *const ());
            gtk_widget_set_parent(fallback, s.overlay);
            s.fallback_popover.set(fallback);
        }
        if gtk_widget_get_visible(fallback) != 0 {
            gtk_popover_popdown(fallback);
        } else {
            gtk_popover_set_pointing_to(fallback, &[8, 8, 1, 1]);
            gtk_popover_popup(fallback);
        }
    }
}

pub(super) unsafe fn uninstall(s: &State) {
    unsafe {
        let popup = s.popover.replace(ptr::null_mut());
        if !popup.is_null() {
            gtk_widget_unparent(popup);
        }
        let fallback = s.fallback_popover.replace(ptr::null_mut());
        if !fallback.is_null() {
            gtk_widget_unparent(fallback);
        }
        let model = s.menu_model.replace(ptr::null_mut());
        if !model.is_null() {
            g_object_unref(model);
        }
        let group = s.action_group.replace(ptr::null_mut());
        if !group.is_null() {
            g_object_unref(group);
        }
    }
}

extern "C" fn main_popover_closed(_: Ptr, _: Ptr) {
    if let Some(s) = current() {
        if s.menu_dirty.get() {
            rebuild_gtk_menu(&s);
        }
        unsafe {
            gtk_widget_grab_focus(s.area);
        }
    }
}

extern "C" fn context_popover_closed(_: Ptr, _: Ptr) {
    if let Some(s) = current() {
        unsafe {
            gtk_widget_grab_focus(s.area);
        }
    }
}

extern "C" fn menu_command_activated(_: Ptr, _: Ptr, tag: Ptr) {
    emit(Event::Command(tag as isize));
}

extern "C" fn menu_action_activated(_: Ptr, _: Ptr, id: Ptr) {
    if let Some(bytes) = action_bytes(id as usize) {
        execute_action(bytes);
    }
}

impl View {
    pub fn set_menus(self, menus: &[Menu]) -> Result<(), String> {
        let s = state();
        s.menus.borrow_mut().clear();
        s.titles.borrow_mut().clear();
        s.checked.borrow_mut().clear();
        for menu in menus {
            s.menus.borrow_mut().push((menu.title, menu.items));
            for item in menu.items {
                if let MenuItem::Command(title, tag, ..) = item {
                    s.titles.borrow_mut().insert(*tag, (*title).to_owned());
                }
            }
        }
        rebuild_gtk_menu(&s);
        Ok(())
    }
    pub fn menus(self) -> Result<String, String> {
        use std::fmt::Write;
        let mut text = String::new();
        for &(group, items) in state().menus.borrow().iter() {
            let _ = writeln!(text, "menu {group}");
            for item in items {
                let (title, action, key, held, tag, visibility) = match *item {
                    MenuItem::Command(_, tag, key, held) => (
                        self.menu_title(tag).unwrap_or_default(),
                        "command:",
                        key,
                        held,
                        tag,
                        "visible\tnot-when-hidden",
                    ),
                    MenuItem::Hidden(tag, key, held) => {
                        (String::new(), "command:", key, held, tag, "hidden\twhen-hidden")
                    }
                    MenuItem::Action(title, action, key, held) => (
                        title.into(),
                        action.to_str().unwrap_or_default(),
                        key,
                        held,
                        0,
                        "visible\tnot-when-hidden",
                    ),
                    MenuItem::Separator => {
                        text.push_str("separator\n");
                        continue;
                    }
                    MenuItem::Services => continue,
                };
                let mut label = String::new();
                for c in key.chars() {
                    if c.is_control() || ('\u{f700}'..='\u{f7ff}').contains(&c) {
                        let _ = write!(label, "\\u{{{:x}}}", c as u32);
                    } else {
                        label.push(c);
                    }
                }
                let _ = writeln!(text, "item {title}\t{action}\t{label}\t{held:x}\t{tag}\t{visibility}");
            }
        }
        Ok(text)
    }
    pub fn serve(self, dock: &'static [MenuItem], _: bool) -> Result<(), String> {
        state().dock.set(dock);
        Ok(())
    }
    pub fn retitle(self, tag: isize, title: &str) -> Result<(), String> {
        let s = state();
        if !has_command_tag(&s, tag) {
            return Err("no such menu item".into());
        }
        s.titles.borrow_mut().insert(tag, title.into());
        rebuild_gtk_menu(&s);
        Ok(())
    }
    pub fn menu_title(self, tag: isize) -> Option<String> {
        state().titles.borrow().get(&tag).cloned()
    }
    pub fn check(self, tag: isize, on: bool) -> Result<(), String> {
        let s = state();
        if !has_command_tag(&s, tag) {
            return Err("no such menu item".into());
        }
        if on {
            s.checked.borrow_mut().insert(tag);
        } else {
            s.checked.borrow_mut().remove(&tag);
        }
        let group = s.action_group.get();
        if !group.is_null() {
            let act_name = name(&command_action_name(tag));
            let exists = unsafe { !g_action_map_lookup_action(group, act_name.as_ptr()).is_null() };
            if exists {
                rebuild_gtk_menu(&s);
            }
        }
        Ok(())
    }
    pub fn checked(self, tag: isize) -> bool {
        state().checked.borrow().contains(&tag)
    }
    pub fn pop_up_menu(self, items: Vec<MenuItem>) {
        let s = state();
        let (x, y) = s.pointer.get();
        let scale = self.size().2;
        // SAFETY: GTK owns the popover through its parent (`s.overlay`), and
        // the popover owns its "ctx" action group. Signal user_data holds
        // integer command tags or small static action IDs.
        unsafe {
            let old = s.popover.replace(ptr::null_mut());
            if !old.is_null() {
                gtk_widget_unparent(old);
            }
            let group = g_simple_action_group_new();
            let menu = g_menu_new();
            let mut section = g_menu_new();
            let mut section_count = 0usize;
            let mut total_count = 0usize;
            let mut added_actions = HashSet::new();

            for item in items {
                match item {
                    MenuItem::Separator => {
                        if section_count > 0 {
                            g_menu_append_section(menu, ptr::null(), section);
                            g_object_unref(section);
                            section = g_menu_new();
                            section_count = 0;
                        }
                    }
                    MenuItem::Command(title, tag, ..) => {
                        let act_name = command_action_name(tag);
                        if added_actions.insert(act_name.clone()) {
                            let cname = name(&act_name);
                            let action = g_simple_action_new(cname.as_ptr(), ptr::null_mut());
                            g_signal_connect_data(
                                action,
                                c"activate".as_ptr(),
                                menu_command_activated as *const (),
                                tag as Ptr,
                                ptr::null_mut(),
                                0,
                            );
                            g_action_map_add_action(group, action);
                            g_object_unref(action);
                        }
                        let label = name(&escape_label(title));
                        let detailed = name(&format!("ctx.{act_name}"));
                        let gitem = g_menu_item_new(label.as_ptr(), detailed.as_ptr());
                        g_menu_append_item(section, gitem);
                        g_object_unref(gitem);
                        section_count += 1;
                        total_count += 1;
                    }
                    MenuItem::Action(title, action_sel, ..) => {
                        let Some((act_id, act_name)) = action_spec(action_sel.to_bytes()) else {
                            continue;
                        };
                        if added_actions.insert(act_name.to_owned()) {
                            let cname = name(act_name);
                            let action = g_simple_action_new(cname.as_ptr(), ptr::null_mut());
                            g_signal_connect_data(
                                action,
                                c"activate".as_ptr(),
                                menu_action_activated as *const (),
                                act_id as Ptr,
                                ptr::null_mut(),
                                0,
                            );
                            g_action_map_add_action(group, action);
                            g_object_unref(action);
                        }
                        let label = name(&escape_label(title));
                        let detailed = name(&format!("ctx.{act_name}"));
                        let gitem = g_menu_item_new(label.as_ptr(), detailed.as_ptr());
                        g_menu_append_item(section, gitem);
                        g_object_unref(gitem);
                        section_count += 1;
                        total_count += 1;
                    }
                    MenuItem::Hidden(..) | MenuItem::Services => {}
                }
            }
            if section_count > 0 {
                g_menu_append_section(menu, ptr::null(), section);
            }
            g_object_unref(section);

            if total_count == 0 {
                g_object_unref(menu);
                g_object_unref(group);
                return;
            }

            let popup = gtk_popover_menu_new_from_model_full(menu, GTK_POPOVER_MENU_NESTED);
            g_object_unref(menu);
            gtk_widget_insert_action_group(popup, c"ctx".as_ptr(), group);
            g_object_unref(group);
            gtk_popover_set_has_arrow(popup, 0);
            gtk_widget_set_halign(popup, GTK_ALIGN_START);
            connect(popup, c"closed", context_popover_closed as *const ());
            gtk_widget_set_parent(popup, s.overlay);
            s.popover.set(popup);
            gtk_popover_set_pointing_to(popup, &[(x / scale) as i32, (y / scale) as i32, 1, 1]);
            gtk_popover_popup(popup);
        }
    }
}

pub fn dock_titles() -> Vec<String> {
    state()
        .dock
        .get()
        .iter()
        .filter_map(|item| match item {
            MenuItem::Command(title, ..) => Some((*title).to_string()),
            _ => None,
        })
        .collect()
}

pub fn choose_in_dock(title: &str) -> Result<(), String> {
    for item in state().dock.get() {
        if let MenuItem::Command(label, tag, ..) = item
            && *label == title
        {
            emit(Event::Command(*tag));
            return Ok(());
        }
    }
    Err("unknown command".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_accel_matches_linux_shortcuts() {
        assert_eq!(linux_accel("t", COMMAND, true, false), "<Control><Shift>t");
        assert_eq!(linux_accel("c", COMMAND, true, false), "<Control><Shift>c");
        assert_eq!(linux_accel("v", COMMAND, true, false), "<Control><Shift>v");
        assert_eq!(linux_accel(",", COMMAND, true, false), "<Control><Shift>comma");
        assert_eq!(linux_accel("/", COMMAND, true, false), "<Control><Shift>slash");
        assert_eq!(linux_accel("p", COMMAND | SHIFT, true, false), "<Control><Shift>p");
        assert_eq!(linux_accel("p", COMMAND, true, false), "<Super>p");
        assert_eq!(linux_accel("m", COMMAND, true, false), "<Control><Shift>m");
        assert_eq!(linux_accel("m", COMMAND, true, true), "<Super>m");
        assert_eq!(
            linux_accel("t", COMMAND | OPTION, true, false),
            "<Control><Alt><Shift>t"
        );
        assert_eq!(linux_accel("\t", CONTROL, true, false), "<Control>Tab");
        assert_eq!(
            linux_accel("\u{19}", CONTROL | SHIFT, true, false),
            "<Control><Shift>Tab"
        );
        assert_eq!(linux_accel("f", CONTROL | COMMAND, true, false), "<Control><Super>f");
        assert_eq!(linux_accel("\u{f729}", COMMAND, true, false), "<Control><Shift>Home");
        assert_eq!(linux_accel("\r", COMMAND | SHIFT, true, false), "<Super><Shift>Return");
    }

    #[test]
    fn macos_only_items_excluded_from_linux_menu() {
        assert!(!is_linux_command("Secure Keyboard Entry", false));
        assert!(is_linux_command("Check for Updates…", false));
        assert!(is_linux_command("Settings…", false));
        assert!(is_linux_command("New Terminal", false));
        assert!(is_linux_action(b"copy:"));
        assert!(is_linux_action(b"paste:"));
        assert!(is_linux_action(b"toggleFullScreen:"));
        assert!(is_linux_action(b"performMiniaturize:"));
        assert!(is_linux_action(b"performZoom:"));
        assert!(is_linux_action(b"arrangeInFront:"));
        assert!(!is_linux_action(b"orderFrontStandardAboutPanel:"));
        assert!(!is_linux_action(b"hide:"));
        assert!(!is_linux_action(b"undo:"));
    }

    #[test]
    fn menu_labels_escape_underscores() {
        assert_eq!(escape_label("a_b_c"), "a__b__c");
        assert_eq!(escape_label("Settings…"), "Settings…");
    }
}
