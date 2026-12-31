//! Shortcuts a person can change. Every command of the menus has the keys
//! `menus.rs` gives it, unless the settings file says otherwise, in lines a
//! person can write by hand as well, as Ghostty's own:
//! `keybind = super+shift+k=new_split:right`, `keybind = super+d=unbind`.
//! A key belongs to one command: the last line that gives it wins, and it
//! is the one the menu shows. With `ghostty-keys = on`, the lines of
//! Ghostty's own file for the commands the two share come first, under the
//! person's. A command a part of the App adds to the menus is here as it
//! comes: nothing is listed twice.

use super::menus::{self, Command};
use desktop::window::{
    Key, Menu, MenuItem,
    modifiers::{COMMAND, CONTROL, OPTION, SHIFT},
};
use std::cell::RefCell;
use std::rc::Rc;

/// The modifiers a shortcut is told by.
pub const HELD: usize = SHIFT | CONTROL | OPTION | COMMAND;

/// A key and the modifiers held with it. The key is as a menu item names
/// it: a character as the keyboard types it alone, in small letters, or
/// AppKit's character for a key that types none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub key: String,
    pub held: usize,
}

/// A key that types no character, or one a line cannot hold as it is: the
/// names a line gives it, the first the one written; the character a menu
/// names it by; how a Mac shows it and how Linux says it; and its key code.
struct Named {
    names: &'static [&'static str],
    key: &'static str,
    mac: &'static str,
    linux: &'static str,
    code: u16,
}

const NAMED: [Named; 14] = [
    Named { names: &["arrow_up", "up"], key: "\u{f700}", mac: "↑", linux: "Up", code: 0x7e },
    Named { names: &["arrow_down", "down"], key: "\u{f701}", mac: "↓", linux: "Down", code: 0x7d },
    Named { names: &["arrow_left", "left"], key: "\u{f702}", mac: "←", linux: "Left", code: 0x7b },
    Named { names: &["arrow_right", "right"], key: "\u{f703}", mac: "→", linux: "Right", code: 0x7c },
    Named { names: &["enter", "return"], key: "\r", mac: "↩", linux: "Enter", code: 0x24 },
    Named { names: &["tab"], key: "\t", mac: "⇥", linux: "Tab", code: 0x30 },
    Named { names: &["space"], key: " ", mac: "Space", linux: "Space", code: 0x31 },
    Named { names: &["backspace"], key: "\u{7f}", mac: "⌫", linux: "Backspace", code: 0x33 },
    Named { names: &["delete"], key: "\u{f728}", mac: "⌦", linux: "Delete", code: 0x75 },
    Named { names: &["escape", "esc"], key: "\u{1b}", mac: "⎋", linux: "Esc", code: 0x35 },
    Named { names: &["home"], key: "\u{f729}", mac: "↖", linux: "Home", code: 0x73 },
    Named { names: &["end"], key: "\u{f72b}", mac: "↘", linux: "End", code: 0x77 },
    Named { names: &["page_up"], key: "\u{f72c}", mac: "⇞", linux: "PgUp", code: 0x74 },
    Named { names: &["page_down"], key: "\u{f72d}", mac: "⇟", linux: "PgDn", code: 0x79 },
];

/// The key codes of F1 to F20, whose characters are AppKit's from U+F704.
const F: [u16; 20] = [0x7a, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6d, 0x67, 0x6f, 0x69, 0x6b, 0x71, 0x6a, 0x40, 0x4f, 0x50, 0x5a];

/// The characters a line names, as Ghostty does, where `=` and `+` would be
/// read as its own.
const PUNCTUATION: [(&str, &str); 15] = [
    ("equal", "="),
    ("plus", "+"),
    ("number_sign", "#"),
    ("minus", "-"),
    ("comma", ","),
    ("period", "."),
    ("slash", "/"),
    ("backslash", "\\"),
    ("semicolon", ";"),
    ("quote", "'"),
    ("apostrophe", "'"),
    ("backquote", "`"),
    ("grave_accent", "`"),
    ("bracket_left", "["),
    ("bracket_right", "]"),
];

const DIGITS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];

/// GDK's numbers for the keys of `NAMED`, in their order.
#[cfg(target_os = "linux")]
const GDK: [u32; NAMED.len()] = [0xff52, 0xff54, 0xff51, 0xff53, 0xff0d, 0xff09, 0x20, 0xff08, 0xffff, 0xff1b, 0xff50, 0xff57, 0xff55, 0xff56];

/// The number of an F key, from its character.
fn function(key: &str) -> Option<usize> {
    let mut chars = key.chars();
    let c = chars.next()?;
    let n = (c as u32).checked_sub(0xf704)? as usize;
    (chars.next().is_none() && n < F.len()).then_some(n + 1)
}

fn function_key(n: usize) -> String {
    char::from_u32(0xf703 + n as u32).map(String::from).unwrap_or_default()
}

impl Chord {
    /// A chord as a menu of `menus.rs` gives it: Shift and Tab are the back
    /// tab there.
    fn of_menu(key: &str, held: usize) -> Chord {
        let key = if key == "\u{19}" { "\t" } else { key };
        Chord { key: key.to_lowercase(), held: held & HELD }
    }

    /// What a menu item is given for it.
    fn menu_key(&self) -> String {
        match self.key.as_str() {
            "\t" if self.held & SHIFT != 0 => "\u{19}".into(),
            // AppKit's character for the key that deletes backward.
            "\u{7f}" if cfg!(target_os = "macos") => "\u{8}".into(),
            key => key.into(),
        }
    }

    fn named(&self) -> Option<&'static Named> {
        NAMED.iter().find(|named| named.key == self.key)
    }

    /// The code of its key, where that types no character.
    pub fn code(&self) -> Option<u16> {
        self.named().map(|named| named.code).or_else(|| F.get(function(&self.key)? - 1).copied())
    }

    /// The keys pressed for it on this computer: on a Mac as it says; on
    /// Linux as its menus give the keys a Mac's menus name, Command there
    /// being Ctrl and Shift.
    pub fn pressed_as(&self) -> Chord {
        #[cfg(target_os = "linux")]
        {
            if self.gtk_names() {
                return desktop::window::linux_keys(&self.menu_key(), self.held).map_or(Chord { key: String::new(), held: 0 }, |(key, held)| Chord::of_menu(&key, held));
            }
            if self.held & COMMAND != 0 {
                return Chord { key: self.key.clone(), held: (self.held & !COMMAND) | CONTROL | SHIFT };
            }
        }
        self.clone()
    }

    /// Whether Linux's menus can name the key, and so match it themselves.
    #[cfg(target_os = "linux")]
    fn gtk_names(&self) -> bool {
        self.named().is_some() && !matches!(self.key.as_str(), " " | "\u{7f}" | "\u{f728}" | "\u{1b}")
            || matches!(function(&self.key), Some(6 | 11))
            || self.key.len() == 1 && self.key.as_bytes()[0].is_ascii_alphanumeric()
            || [",", ".", "/", "+", "=", "-", "[", "]"].contains(&self.key.as_str())
    }

    /// Whether the two are pressed the same on this computer.
    pub fn same(&self, other: &Chord) -> bool {
        self == other || {
            let mine = self.pressed_as();
            !mine.key.is_empty() && mine == other.pressed_as()
        }
    }

    /// Whether a key pressed is this one, as the keyboard types it. Linux's
    /// menus match the keys they name themselves, and leave a field the
    /// keys that edit text: those here only as a Mac's menus name them.
    fn is(&self, key: &Key) -> bool {
        #[cfg(target_os = "linux")]
        if !self.gtk_names() {
            let this = self.pressed_as();
            return !this.key.is_empty() && this.is_as_pressed(key);
        }
        self.is_as_pressed(key)
    }

    fn is_as_pressed(&self, key: &Key) -> bool {
        if key.modifiers & HELD != self.held {
            return false;
        }
        if let Some(named) = self.named() {
            return key.code == named.code || named.code == 0x24 && key.code == 0x4c;
        }
        if let Some(n) = function(&self.key) {
            return F.get(n - 1) == Some(&key.code);
        }
        !key.base.is_empty() && key.base.to_lowercase() == self.key
    }

    /// The keys as a line of the settings file says them.
    pub fn written(&self) -> String {
        let mut text = String::new();
        for (flag, word) in [(COMMAND, "super"), (CONTROL, "ctrl"), (OPTION, "alt"), (SHIFT, "shift")] {
            if self.held & flag != 0 {
                text.push_str(word);
                text.push('+');
            }
        }
        if let Some(named) = self.named() {
            text.push_str(named.names[0]);
        } else if let Some(n) = function(&self.key) {
            text.push_str(&format!("f{n}"));
        } else if let Some((name, _)) = PUNCTUATION.iter().take(3).find(|(_, key)| *key == self.key) {
            text.push_str(name);
        } else {
            text.push_str(&self.key);
        }
        text
    }

    /// The keys as the person's keyboard names them, each a cap of its own:
    /// ⌃ ⌥ ⇧ ⌘ and the key on a Mac, Ctrl, Alt, Shift and the key on Linux.
    pub fn caps(&self) -> Vec<String> {
        let key = self.caps_key();
        if cfg!(target_os = "linux") {
            // The keys Linux gives a command a Mac holds Command for.
            let this = self.pressed_as();
            if this.key.is_empty() {
                return Vec::new();
            }
            let held = [(CONTROL, "Ctrl"), (OPTION, "Alt"), (SHIFT, "Shift"), (COMMAND, "Super")];
            let key = if this.key == self.key { key } else { this.caps_key() };
            return held.into_iter().filter(|(flag, _)| this.held & flag != 0).map(|(_, word)| word.to_owned()).chain([key]).collect();
        }
        let held = [(CONTROL, "⌃"), (OPTION, "⌥"), (SHIFT, "⇧"), (COMMAND, "⌘")];
        held.into_iter().filter(|(flag, _)| self.held & flag != 0).map(|(_, word)| word.to_owned()).chain([key]).collect()
    }

    fn caps_key(&self) -> String {
        if let Some(named) = self.named() {
            if cfg!(target_os = "linux") { named.linux } else { named.mac }.to_owned()
        } else if let Some(n) = function(&self.key) {
            format!("F{n}")
        } else if self.key == super::place_keys::CLICK {
            "Click".to_owned()
        } else {
            self.key.to_uppercase()
        }
    }

    /// The words it is found by: as it is shown and written, and its
    /// modifiers by every name they go by (as T3 Code's settings find keys:
    /// apps/web/src/components/settings/KeybindingsSettings.logic.ts).
    pub fn words(&self) -> String {
        let mut words = vec![self.label(), self.written(), self.caps().join(" ")];
        for (flag, names) in [(COMMAND, "cmd command super ⌘"), (CONTROL, "ctrl control ⌃"), (OPTION, "alt opt option ⌥"), (SHIFT, "shift ⇧")] {
            if self.pressed_as().held & flag != 0 || self.held & flag != 0 {
                words.push(names.into());
            }
        }
        if let Some(named) = self.named() {
            words.extend(named.names.iter().map(|name| name.replace('_', " ")));
        }
        words.join(" ").to_lowercase()
    }

    /// As one word, as a menu shows it: ⇧⌘K, Ctrl+Shift+K.
    pub fn label(&self) -> String {
        self.caps().join(if cfg!(target_os = "linux") { "+" } else { "" })
    }

    /// The keys of a place, held as they are pressed on this computer, as
    /// `place_keys` gives them (Command not made Ctrl and Shift there).
    pub fn caps_as_held(&self) -> Vec<String> {
        let held = if cfg!(target_os = "linux") {
            [(CONTROL, "Ctrl"), (OPTION, "Alt"), (SHIFT, "Shift"), (COMMAND, "Super")]
        } else {
            [(CONTROL, "⌃"), (OPTION, "⌥"), (SHIFT, "⇧"), (COMMAND, "⌘")]
        };
        // Escape as its key says it: a menu's ⎋ reads as no key there.
        let key = if self.key == "\u{1b}" { "Esc".to_owned() } else { self.caps_key() };
        held.into_iter().filter(|(flag, _)| self.held & flag != 0).map(|(_, word)| word.to_owned()).chain([key]).collect()
    }

    /// Those as one word: ⌥⌘C, Ctrl+Alt+C.
    pub fn label_as_held(&self) -> String {
        self.caps_as_held().join(if cfg!(target_os = "linux") { "+" } else { "" })
    }

    /// The words a place's keys are found by, as `words` for a command's.
    pub fn words_as_held(&self) -> String {
        let mut words = vec![self.label_as_held(), self.written(), self.caps_as_held().join(" ")];
        for (flag, names) in [(COMMAND, "cmd command super ⌘"), (CONTROL, "ctrl control ⌃"), (OPTION, "alt opt option ⌥"), (SHIFT, "shift ⇧")] {
            if self.held & flag != 0 {
                words.push(names.into());
            }
        }
        if let Some(named) = self.named() {
            words.extend(named.names.iter().map(|name| name.replace('_', " ")));
        }
        words.join(" ").to_lowercase()
    }

    /// Whether a key pressed is this one, held as it says: a place's key.
    pub fn is_pressed(&self, key: &Key) -> bool {
        self.is_as_pressed(key)
    }

    /// Whether a program in a Terminal has these keys unless Moonship takes
    /// them: on a Mac those without Command, on Linux those without both
    /// Control and Shift, as Linux terminals keep them.
    pub fn programs(&self) -> bool {
        if cfg!(target_os = "linux") {
            self.held & COMMAND == 0 && self.held & (CONTROL | SHIFT) != CONTROL | SHIFT
        } else {
            self.held & COMMAND == 0
        }
    }
}

/// A command of the menus, as the Shortcuts page lists it.
#[derive(Debug)]
pub struct Row {
    pub command: Command,
    /// As its menu item says it, without the dots of one that asks more.
    pub title: String,
    /// The menu it is in, where the page groups it.
    pub menu: &'static str,
    /// What a line of the settings file calls it.
    pub name: String,
    /// The keys `menus.rs` gives it, the one its menu item shows first.
    pub defaults: Vec<Chord>,
}

/// The names of Ghostty's actions for the commands the two share, which a
/// line can use too; the first of a command is the one written, but where
/// the two mean another thing.
const GHOSTTY: [(&str, Command, bool); 47] = [
    ("new_tab", Command::NewTerminal, true),
    ("close_surface", Command::CloseTerminal, true),
    ("close_tab", Command::CloseTerminal, false),
    ("close_window", Command::CloseWindow, true),
    ("next_tab", Command::NextTerminal, true),
    ("previous_tab", Command::PreviousTerminal, true),
    ("goto_tab:1", Command::Terminal1, true),
    ("goto_tab:2", Command::Terminal2, true),
    ("goto_tab:3", Command::Terminal3, true),
    ("goto_tab:4", Command::Terminal4, true),
    ("goto_tab:5", Command::Terminal5, true),
    ("goto_tab:6", Command::Terminal6, true),
    ("goto_tab:7", Command::Terminal7, true),
    ("goto_tab:8", Command::Terminal8, true),
    ("last_tab", Command::LastTerminal, true),
    ("new_split:right", Command::NewPaneRight, true),
    ("new_split:down", Command::NewPaneBelow, true),
    ("goto_split:next", Command::NextPane, true),
    ("goto_split:previous", Command::PreviousPane, true),
    ("goto_split:left", Command::PaneLeft, true),
    ("goto_split:right", Command::PaneRight, true),
    ("goto_split:up", Command::PaneUp, true),
    ("goto_split:top", Command::PaneUp, false),
    ("goto_split:down", Command::PaneDown, true),
    ("goto_split:bottom", Command::PaneDown, false),
    ("toggle_split_zoom", Command::ZoomPane, true),
    ("resize_split:left,10", Command::DividerLeft, true),
    ("resize_split:right,10", Command::DividerRight, true),
    ("resize_split:up,10", Command::DividerUp, true),
    ("resize_split:down,10", Command::DividerDown, true),
    ("equalize_splits", Command::BalanceSplit, true),
    ("increase_font_size:1", Command::Bigger, true),
    ("decrease_font_size:1", Command::Smaller, true),
    ("reset_font_size", Command::ActualSize, true),
    ("clear_screen", Command::ClearScrollback, true),
    ("scroll_to_top", Command::ScrollToTop, true),
    ("scroll_to_bottom", Command::ScrollToBottom, true),
    ("scroll_page_up", Command::PageUp, true),
    ("scroll_page_down", Command::PageDown, true),
    ("select_all", Command::SelectAll, true),
    ("open_config", Command::Settings, false),
    ("quit", Command::Quit, true),
    ("start_search", Command::Find, true),
    ("navigate_search:next", Command::FindNext, true),
    ("navigate_search:previous", Command::FindPrevious, true),
    ("search_selection", Command::UseSelectionForFind, true),
    ("toggle_secure_input", Command::SecureKeyboardEntry, true),
];

/// Those Ghostty has under other names than Moonship's, read as these.
const GHOSTTY_TOO: [(&str, Command); 3] =
    [("prompt_surface_title", Command::RenameTerminal), ("check_for_updates", Command::CheckForUpdates), ("toggle_command_palette", Command::Commands)];

/// What commands were called before, for the keys a person gave them then.
/// New Work does what Add Project did.
const BEFORE: [(&str, Command); 3] = [("new_temp_project", Command::NewHomeTerminal), ("new_terminal_in_home_folder", Command::NewHomeTerminal), ("add_project", Command::NewWorkspace)];

/// An action's name made plain for looking up: its amounts, which Moonship
/// does not take, left out.
fn plain_action(action: &str) -> String {
    let action = action.trim().to_lowercase();
    if let Some((name, _)) = action.split_once(',') {
        return format!("{name},10");
    }
    for sized in ["increase_font_size", "decrease_font_size"] {
        if action.starts_with(sized) {
            return format!("{sized}:1");
        }
    }
    action
}

/// A title as a line's word: small letters, and `_` for what is not a
/// letter or a digit.
fn snake(title: &str) -> String {
    let mut name = String::new();
    for c in title.chars().filter(|c| !matches!(c, '’' | '\'' | '…')) {
        if c.is_alphanumeric() {
            name.extend(c.to_lowercase());
        } else if !name.is_empty() && !name.ends_with('_') {
            name.push('_');
        }
    }
    name.trim_end_matches('_').to_owned()
}

/// A command's name in the code, as words: `NewTabCard` is `new_tab_card`.
fn coded(command: Command) -> String {
    let mut name = String::new();
    for c in format!("{command:?}").chars() {
        if c.is_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.extend(c.to_lowercase());
    }
    name
}

/// What the page calls a command its menus do not show.
fn hidden_title(command: Command) -> String {
    match command {
        Command::LastTerminal => "Last Tab".into(),
        _ if let Some(n) = [Command::Terminal1, Command::Terminal2, Command::Terminal3, Command::Terminal4, Command::Terminal5, Command::Terminal6, Command::Terminal7, Command::Terminal8]
            .iter()
            .position(|&tab| tab == command) =>
        {
            format!("Tab {}", n + 1)
        }
        _ => {
            let mut words = String::new();
            for c in format!("{command:?}").chars() {
                if c.is_uppercase() && !words.is_empty() {
                    words.push(' ');
                }
                words.push(c);
            }
            words
        }
    }
}

/// The keys of the menus: their commands' as `map` gives them, and their
/// actions' (Undo, Copy and the like), as this computer presses them or as
/// a Mac names them. Each with what the clash test calls it (a command by
/// its name in the code, an action by its title) and its title.
pub fn menu_keys(map: &Keymap, mac: bool) -> Vec<(Chord, String, String)> {
    let here = |chord: Chord| if mac { chord } else { chord.pressed_as() };
    let mut keys: Vec<(Chord, String, String)> = Vec::new();
    for row in table() {
        keys.extend(map.keys(row.command).iter().map(|chord| (here(chord.clone()), format!("{:?}", row.command), row.title.trim_end_matches('…').to_owned())));
    }
    // Linux's menus carry these of the Mac's actions alone.
    let shown = |action: &std::ffi::CStr| mac || !cfg!(target_os = "linux") || [c"copy:", c"paste:", c"toggleFullScreen:", c"performMiniaturize:", c"performZoom:", c"arrangeInFront:"].contains(&action);
    for item in menus::APP.iter().flat_map(|menu| menu.items.iter()) {
        if let MenuItem::Action(title, action, key, held) = *item
            && !key.is_empty()
            && shown(action)
            && !keys.iter().any(|(_, name, _)| name == title)
        {
            keys.push((here(Chord::of_menu(key, held)), title.to_owned(), title.to_owned()));
        }
    }
    keys.retain(|(chord, ..)| !chord.key.is_empty());
    keys
}

/// Every command of the menus once, in their order, and those of no menu
/// after them.
pub fn table() -> &'static [Row] {
    static TABLE: std::sync::OnceLock<Vec<Row>> = std::sync::OnceLock::new();
    TABLE.get_or_init(build)
}

fn build() -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for menu in menus::APP.iter() {
        for item in menu.items {
            let (tag, title, key, held) = match *item {
                MenuItem::Command(title, tag, key, held) => (tag, Some(title), key, held),
                MenuItem::Hidden(tag, key, held) => (tag, None, key, held),
                _ => continue,
            };
            let Some(command) = Command::numbered(tag) else { continue };
            let at = match rows.iter().position(|row| row.command == command) {
                Some(at) => at,
                None => {
                    rows.push(Row { command, title: String::new(), menu: menu.title, name: String::new(), defaults: Vec::new() });
                    rows.len() - 1
                }
            };
            let row = &mut rows[at];
            if let Some(title) = title
                && row.title.is_empty()
            {
                row.title = match command {
                    Command::ToggleSidebar => "Toggle Sidebar".into(),
                    _ => title.to_owned(),
                };
            }
            let chord = Chord::of_menu(key, held);
            if !key.is_empty() && !row.defaults.contains(&chord) {
                row.defaults.push(chord);
            }
        }
    }
    for &command in Command::all() {
        if !rows.iter().any(|row| row.command == command) {
            rows.push(Row { command, title: String::new(), menu: "More", name: String::new(), defaults: Vec::new() });
        }
    }
    // Ghostty's names first: another command's title can sound the same.
    for row in &mut rows {
        if row.title.is_empty() {
            row.title = hidden_title(row.command);
        }
        if let Some((name, ..)) = GHOSTTY.iter().find(|(_, command, written)| *command == row.command && *written) {
            row.name = (*name).to_owned();
        }
    }
    for at in 0..rows.len() {
        if !rows[at].name.is_empty() {
            continue;
        }
        let mut name = snake(&rows[at].title);
        if name.is_empty() || rows.iter().any(|row| row.name == name) {
            name = coded(rows[at].command);
        }
        rows[at].name = name;
    }
    rows
}

fn row_of(command: Command) -> Option<usize> {
    table().iter().position(|row| row.command == command)
}

/// The keys `menus.rs` gives a command, the one its menu item shows first.
pub fn given(command: Command) -> &'static [Chord] {
    row_of(command).and_then(|at| table().get(at)).map_or(&[], |row| row.defaults.as_slice())
}

/// The command a line names: by its name, its name in the code, the one it
/// had before, or Ghostty's.
pub fn named(name: &str) -> Option<Command> {
    let plain = plain_action(name);
    let rows = table();
    rows.iter()
        .find(|row| row.name == plain)
        .map(|row| row.command)
        .or_else(|| rows.iter().find(|row| coded(row.command) == plain).map(|row| row.command))
        .or_else(|| BEFORE.iter().find(|(name, _)| *name == plain).map(|(_, command)| *command))
        .or_else(|| ghostty_named(&plain))
}

fn ghostty_named(plain: &str) -> Option<Command> {
    let plain = plain_action(plain);
    GHOSTTY.iter().find(|(name, ..)| *name == plain).map(|(_, command, _)| *command).or_else(|| GHOSTTY_TOO.iter().find(|(name, _)| *name == plain).map(|(_, command)| *command))
}

/// What a line does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    Bind(Command),
    /// The keys go to no command.
    Unbind,
    /// `keybind = clear`: every command has no keys, its own included, until
    /// a later line gives it some (Ghostty's own word).
    Clear,
    /// The keys were given to a command of a page that went. The line says
    /// nothing now, and nobody is told of it.
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub chord: Chord,
    pub does: Does,
}

/// The keys of a line: modifiers and a key, joined by `+`.
fn trigger(text: &str) -> Result<Chord, String> {
    let text = text.trim();
    let mut text = text;
    for prefix in ["all:", "unconsumed:", "performable:"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest;
        }
    }
    if text.starts_with("global:") {
        return Err("a key of the whole computer is not Moonship's to give: write it without global:".into());
    }
    if text.trim_end_matches('>').contains('>') {
        return Err(format!("{text} is keys pressed one after another; Moonship takes keys pressed together"));
    }
    // Modifiers and the key, in any order, as Ghostty takes them; `++`
    // ends with the plus key.
    let (words, plus) = match text.strip_suffix("++") {
        Some(rest) => (rest, true),
        None if text == "+" => ("", true),
        None => (text, false),
    };
    let mut flags = 0;
    let mut key: Option<String> = plus.then(|| "+".to_owned());
    for word in words.split('+').map(str::trim).filter(|word| !word.is_empty()) {
        let flag = match word.to_lowercase().as_str() {
            "super" | "cmd" | "command" => COMMAND,
            "ctrl" | "control" => CONTROL,
            "alt" | "opt" | "option" => OPTION,
            "shift" => SHIFT,
            _ => 0,
        };
        if flag != 0 {
            flags |= flag;
            continue;
        }
        if key.is_some() {
            return Err(format!("{text} has two keys that are not held with others: a line takes one, with super, ctrl, alt and shift"));
        }
        key = Some(key_named(word).ok_or_else(|| match word.len() {
            // A word is a modifier wished for, or a key's name.
            2.. if !words.ends_with(word) => format!("{word:?} is no key held with others: they are super, ctrl, alt and shift"),
            _ => format!("there is no key called {word:?}"),
        })?);
    }
    let key = key.ok_or_else(|| format!("{text} names no key"))?;
    Ok(Chord { key, held: flags })
}

/// The key a line names: one of `NAMED`, an F key, a digit or a character
/// of `PUNCTUATION` by its name, or a character as it is.
fn key_named(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let lower = name.to_lowercase();
    let lower = lower.strip_prefix("physical:").unwrap_or(&lower);
    // Ghostty takes the W3C names of keys too, as written there
    // (`BracketLeft`, `KeyA`) or in its own snake case (`bracket_left`,
    // `key_a`): src/config/Config.zig, the comment on `keybind`.
    let word = lower.replace('_', "");
    let same = |name: &str| name.replace('_', "") == word;
    if let Some(named) = NAMED.iter().find(|named| named.names.iter().any(|name| same(name))) {
        return Some(named.key.into());
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=F.len()).contains(n)) {
        return Some(function_key(n));
    }
    if let Some((_, key)) = PUNCTUATION.iter().find(|(name, _)| same(name)) {
        return Some((*key).into());
    }
    if let Some(n) = DIGITS.iter().position(|name| same(name)) {
        return Some(n.to_string());
    }
    if let Some(rest) = word.strip_prefix("digit").or_else(|| word.strip_prefix("key")) && rest.chars().count() == 1 {
        return Some(rest.into());
    }
    let mut chars = lower.chars();
    let c = chars.next()?;
    (chars.next().is_none() && !c.is_control() && !c.is_whitespace()).then(|| c.to_string())
}

/// Splits `keys=action` where the keys end: `=` can be a key itself.
fn split(value: &str) -> Option<(Chord, &str)> {
    value.match_indices('=').find_map(|(at, _)| {
        let (keys, action) = (value.get(..at)?, value.get(at + 1..)?);
        Some((trigger(keys).ok()?, action))
    })
}

/// What a `keybind` line of the settings says, or why it says nothing.
pub fn parse(value: &str) -> Result<Line, String> {
    let value = value.trim();
    if value == "clear" {
        return Ok(Line { chord: Chord { key: String::new(), held: 0 }, does: Does::Clear });
    }
    let Some((chord, action)) = split(value) else {
        let keys = value.split('=').next().unwrap_or(value);
        return Err(match trigger(keys) {
            Err(why) if value.contains('=') => why,
            _ => "a keybind is keys, =, and a command, such as super+shift+k=new_tab".into(),
        });
    };
    let action = action.trim();
    if matches!(action, "unbind" | "ignore") {
        return Ok(Line { chord, does: Does::Unbind });
    }
    // The Issues page and its form for a new one.
    if matches!(plain_action(action).as_str(), "issues" | "new_issue") {
        return Ok(Line { chord, does: Does::Nothing });
    }
    let command = named(action).ok_or_else(|| format!("there is no command called {action:?}"))?;
    Ok(Line { chord, does: Does::Bind(command) })
}

/// What a line of Ghostty's own file gives a command the two share; none
/// for any other, nor for a key it takes from its own defaults.
pub fn parse_ghostty(value: &str) -> Option<Line> {
    let (chord, action) = split(value.trim())?;
    let command = ghostty_named(action)?;
    Some(Line { chord, does: Does::Bind(command) })
}

/// The `keybind` values of Ghostty's own file, in the order it reads them:
/// its folder in the configuration folder, then the one macOS keeps.
pub fn ghostty_lines() -> Vec<String> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|home| home.is_absolute());
    let config = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).filter(|path| path.is_absolute()).or_else(|| home.as_ref().map(|home| home.join(".config")));
    let mut folders = Vec::new();
    folders.extend(config.map(|config| config.join("ghostty")));
    if cfg!(target_os = "macos") {
        folders.extend(home.map(|home| home.join("Library/Application Support/com.mitchellh.ghostty")));
    }
    let mut lines = Vec::new();
    for folder in folders {
        for file in ["config", "config.ghostty"] {
            let Some(text) = ghostty_file(&folder.join(file)) else { continue };
            for line in String::from_utf8_lossy(&text).lines() {
                if let Some((name, value)) = line.split_once('=')
                    && name.trim() == "keybind"
                {
                    lines.push(value.trim().to_owned());
                }
            }
        }
    }
    lines
}

/// The most of Ghostty's file read: far more than any has.
const GHOSTTY_BYTES: u64 = 1 << 20;

/// A file of Ghostty's settings, read only where it is a file of its own
/// (a link to one counts) and not over `GHOSTTY_BYTES`: the window reads
/// it, and a pipe or a huge file there must not hold it.
fn ghostty_file(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > GHOSTTY_BYTES {
        return None;
    }
    let mut text = Vec::new();
    std::fs::File::open(path).ok()?.take(GHOSTTY_BYTES).read_to_end(&mut text).ok()?;
    Some(text)
}

/// Every command's keys now.
#[derive(Clone, Debug, PartialEq)]
pub struct Keymap {
    /// By each row's place in `table()`.
    keys: Vec<Vec<Chord>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap { keys: table().iter().map(|row| row.defaults.clone()).collect() }
    }
}

impl Keymap {
    /// The keys `menus.rs` gives, Ghostty's for the commands the two share
    /// where they are wanted, and the person's own lines over them.
    pub fn of(lines: &[String], ghostty: &[String]) -> Keymap {
        let mut map = Keymap::default();
        for line in ghostty.iter().filter_map(|value| parse_ghostty(value)) {
            map.apply(&line);
        }
        for line in lines.iter().filter_map(|value| parse(value).ok()) {
            map.apply(&line);
        }
        map
    }

    fn apply(&mut self, line: &Line) {
        if line.does == Does::Nothing {
            return;
        }
        if line.does == Does::Clear {
            self.keys.iter_mut().for_each(Vec::clear);
            return;
        }
        for keys in &mut self.keys {
            keys.retain(|chord| !chord.same(&line.chord));
        }
        if let Does::Bind(command) = line.does
            && let Some(keys) = row_of(command).and_then(|at| self.keys.get_mut(at))
        {
            keys.insert(0, line.chord.clone());
        }
    }

    /// A command's keys, the one its menu item shows first.
    pub fn keys(&self, command: Command) -> &[Chord] {
        row_of(command).and_then(|at| self.keys.get(at)).map_or(&[], Vec::as_slice)
    }

    /// The command that has these keys.
    pub fn command(&self, chord: &Chord) -> Option<Command> {
        let at = self.keys.iter().position(|keys| keys.iter().any(|held| held.same(chord)))?;
        table().get(at).map(|row| row.command)
    }

    /// The keys a command has, as its menu shows them: none where it has
    /// none.
    pub fn label(&self, command: Command) -> String {
        self.keys(command).first().map(Chord::label).unwrap_or_default()
    }

    /// Whether a command has the keys `menus.rs` gives it, and no others.
    pub fn as_given(&self, command: Command) -> bool {
        row_of(command).is_some_and(|at| self.keys.get(at) == table().get(at).map(|row| &row.defaults))
    }

    /// The menus of a window, with these keys. What the menus are made of
    /// is kept as long as the App runs: each window that opens and each
    /// change makes others, of some ten kilobytes.
    pub fn menus(&self, which: &[Menu]) -> Vec<Menu> {
        let shown: Vec<isize> = which.iter().flat_map(|menu| menu.items.iter()).filter_map(|item| if let MenuItem::Command(_, tag, ..) = *item { Some(tag) } else { None }).collect();
        let mut given: Vec<isize> = Vec::new();
        let mut menus = Vec::new();
        for menu in which {
            let mut items = Vec::new();
            for item in menu.items {
                match *item {
                    MenuItem::Action(title, action, key, held) => {
                        // Keys a person gave a command are no longer the action's.
                        let taken = !key.is_empty() && self.command(&Chord::of_menu(key, held)).is_some();
                        items.push(if taken { MenuItem::Action(title, action, "", 0) } else { MenuItem::Action(title, action, key, held) });
                    }
                    MenuItem::Command(title, tag, ..) => {
                        if let Some(heading) = super::menus::heading_over(tag) {
                            items.push(MenuItem::Heading(heading.to_owned()));
                        }
                        let keys = Command::numbered(tag).map(|command| self.keys(command)).unwrap_or_default();
                        let (key, held) = keys.first().map_or(("", 0), |chord| (intern(&chord.menu_key()), chord.held));
                        items.push(MenuItem::Command(title, tag, key, held));
                        if !given.contains(&tag) {
                            given.push(tag);
                            items.extend(keys.iter().skip(1).map(|chord| MenuItem::Hidden(tag, intern(&chord.menu_key()), chord.held)));
                        }
                    }
                    MenuItem::Hidden(tag, ..) => {
                        if shown.contains(&tag) || given.contains(&tag) {
                            continue;
                        }
                        given.push(tag);
                        let keys = Command::numbered(tag).map(|command| self.keys(command)).unwrap_or_default();
                        items.extend(keys.iter().map(|chord| MenuItem::Hidden(tag, intern(&chord.menu_key()), chord.held)));
                    }
                    MenuItem::Separator => items.push(MenuItem::Separator),
                    MenuItem::Services => items.push(MenuItem::Services),
                    MenuItem::Choice(..) | MenuItem::Chosen(..) | MenuItem::Heading(_) => {}
                }
            }
            menus.push(Menu { title: menu.title, items: Box::leak(items.into_boxed_slice()) });
        }
        menus
    }

    /// The command of a key pressed that the menus did not take: one the
    /// person gave keys AppKit cannot match on their keyboard, or keys of
    /// `menus.rs` that are told by where they are on the keyboard, as a
    /// Turkish one types the brackets with Option.
    pub fn pressed(&self, key: &Key) -> Option<Command> {
        let held = key.modifiers & HELD;
        if held == 0 && function_of(key.code).is_none() {
            return None;
        }
        if let Some(at) = self.keys.iter().position(|keys| keys.iter().any(|chord| chord.is(key))) {
            return table().get(at).map(|row| row.command);
        }
        let (command, chord) = by_place(key)?;
        self.keys(command).contains(&chord).then_some(command)
    }
}

fn function_of(code: u16) -> Option<usize> {
    F.iter().position(|&f| f == code).map(|n| n + 1)
}

/// The keys of `menus.rs` a key is by where it is on a U.S. keyboard, for
/// keyboards whose own characters there are others: the digits, the
/// brackets, the arrows, Return and `=`. Each is the command's only while
/// the command has those keys.
fn by_place(key: &Key) -> Option<(Command, Chord)> {
    const DIGIT_KEYS: [u16; 9] = [0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1a, 0x1c, 0x19];
    const TERMINALS: [Command; 9] = [
        Command::Terminal1, Command::Terminal2, Command::Terminal3,
        Command::Terminal4, Command::Terminal5, Command::Terminal6,
        Command::Terminal7, Command::Terminal8, Command::LastTerminal,
    ];
    let chord = |key: &str, held: usize| Chord { key: key.into(), held };
    let held = key.modifiers & HELD;
    Some(match (held, key.code) {
        (COMMAND, code) if let Some(place) = DIGIT_KEYS.iter().position(|&digit| digit == code) => (TERMINALS[place], chord(&(place + 1).to_string(), COMMAND)),
        (COMMAND, 0x1f) => (Command::OpenFolder, chord("o", COMMAND)),
        (held, 0x05) if held == COMMAND | OPTION => (Command::Review, chord("g", held)),
        (held, 0x11) if held == COMMAND | OPTION => (Command::SwitchForm, chord("t", held)),
        (CONTROL, 0x30) => (Command::NextTerminal, chord("\t", CONTROL)),
        (held, 0x30) if held == CONTROL | SHIFT => (Command::PreviousTerminal, chord("\t", held)),
        (held, 0x1e) if held == COMMAND | SHIFT => (Command::NextTerminal, chord("]", held)),
        (held, 0x21) if held == COMMAND | SHIFT => (Command::PreviousTerminal, chord("[", held)),
        (COMMAND, 0x1e) => (Command::NextPane, chord("]", COMMAND)),
        (COMMAND, 0x21) => (Command::PreviousPane, chord("[", COMMAND)),
        (held, 0x7b) if held == COMMAND | OPTION => (Command::PaneLeft, chord("\u{f702}", held)),
        (held, 0x7c) if held == COMMAND | OPTION => (Command::PaneRight, chord("\u{f703}", held)),
        (held, 0x7e) if held == COMMAND | OPTION => (Command::PaneUp, chord("\u{f700}", held)),
        (held, 0x7d) if held == COMMAND | OPTION => (Command::PaneDown, chord("\u{f701}", held)),
        (held, 0x24 | 0x4c) if held == COMMAND | SHIFT => (Command::ZoomPane, chord("\r", held)),
        (held, 0x21) if held == COMMAND | OPTION => (Command::NavigateBack, chord("[", held)),
        (held, 0x1e) if held == COMMAND | OPTION => (Command::NavigateForward, chord("]", held)),
        (held, 0x7b) if held == CONTROL | COMMAND => (Command::DividerLeft, chord("\u{f702}", held)),
        (held, 0x7c) if held == CONTROL | COMMAND => (Command::DividerRight, chord("\u{f703}", held)),
        (held, 0x7e) if held == CONTROL | COMMAND => (Command::DividerUp, chord("\u{f700}", held)),
        (held, 0x7e) if held == CONTROL | OPTION => (Command::PreviousMessage, chord("\u{f700}", held)),
        (held, 0x7d) if held == CONTROL | OPTION => (Command::NextMessage, chord("\u{f701}", held)),
        (held, 0x7d) if held == CONTROL | COMMAND => (Command::DividerDown, chord("\u{f701}", held)),
        (held, 0x18) if held == CONTROL | COMMAND => (Command::BalanceSplit, chord("=", held)),
        _ => return None,
    })
}

/// A menu's key as text that lives as long as the App: each one once.
fn intern(key: &str) -> &'static str {
    static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = kept.iter().find(|kept| **kept == key) {
        return found;
    }
    let leaked: &'static str = Box::leak(key.to_owned().into_boxed_str());
    kept.push(leaked);
    leaked
}

/// Why keys pressed for a command are not taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Escape alone: nothing is changed.
    Stop,
    /// Delete alone: the command is to have none.
    Clear,
    /// Said on the row, in a sentence.
    Why(String),
}

/// The keys pressed, as the keyboard names them, whatever they do: none
/// for a key that only begins a character.
pub fn pressed(key: &Key) -> Option<Chord> {
    let held = key.modifiers & HELD;
    if let Some(named) = NAMED.iter().find(|named| named.code == key.code || named.code == 0x24 && key.code == 0x4c) {
        return Some(Chord { key: named.key.into(), held });
    }
    if let Some(n) = function_of(key.code) {
        return Some(Chord { key: function_key(n), held });
    }
    let base = key.base.to_lowercase();
    let mut chars = base.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_control() && !c.is_whitespace() => Some(Chord { key: base, held }),
        _ => None,
    }
}

/// The keys pressed for a command on the Shortcuts page, as the keyboard
/// names them, or why they cannot be one: a shortcut never takes a
/// character the person types.
pub fn recorded(key: &Key) -> Result<Chord, Refused> {
    let held = key.modifiers & HELD;
    let named = NAMED.iter().find(|named| named.code == key.code || named.code == 0x24 && key.code == 0x4c);
    let Some(chord) = pressed(key) else {
        return Err(Refused::Why("That key begins a character on this keyboard. Choose another.".into()));
    };
    let alone = held & !SHIFT == 0;
    if alone && named.is_some_and(|named| named.code == 0x35) {
        return Err(Refused::Stop);
    }
    if held == 0 && named.is_some_and(|named| matches!(named.code, 0x33 | 0x75)) {
        return Err(Refused::Clear);
    }
    let primary = held & (COMMAND | CONTROL) != 0;
    if function(&chord.key).is_some() || primary {
        if let Some(why) = kept(&chord) {
            return Err(Refused::Why(why));
        }
        return Ok(chord);
    }
    let hold = if cfg!(target_os = "linux") { "Hold Ctrl with it." } else { "Hold ⌘ or ⌃ with it." };
    if named.is_some() {
        // A key that types nothing, with Option or Alt: it moves in a line.
        if held & OPTION != 0 {
            return Ok(chord);
        }
        return Err(Refused::Why(format!("{} alone is the program's. {hold}", chord.label())));
    }
    let typed: String = key.characters.chars().filter(|c| !c.is_control()).collect();
    Err(Refused::Why(match typed.is_empty() {
        false => format!("{} types “{typed}” on this keyboard. {hold}", chord.label()),
        true => format!("{} types a character. {hold}", chord.label()),
    }))
}

/// Why keys the App or the system keep cannot be given: Copy, Paste, Undo
/// and the like, which are no command of Moonship's, and switching apps.
fn kept(chord: &Chord) -> Option<String> {
    if chord.key == "\t" && chord.held & COMMAND != 0 {
        return Some(format!("{} switches between apps.", chord.label()));
    }
    if cfg!(target_os = "macos")
        && let Some((.., what)) = MACOS.iter().find(|(key, held, _)| *key == chord.key && *held == chord.held)
    {
        return Some(format!("{} is the system’s, for {what}. Choose another.", chord.label()));
    }
    let action = menus::APP.iter().flat_map(|menu| menu.items.iter()).find_map(|item| match *item {
        MenuItem::Action(title, _, key, held) if !key.is_empty() && Chord::of_menu(key, held) == *chord => Some(title),
        _ => None,
    })?;
    Some(format!("{} is {action}. Choose another.", chord.label()))
}

/// Keys macOS keeps for itself as it comes: the App is never told of them.
/// Orca refuses them for the same reason ("Blocked by Mission Control",
/// src/shared/keybindings/macos-symbolic-hotkeys.ts).
const MACOS: [(&str, usize, &str); 16] = [
    (" ", COMMAND, "Spotlight"),
    (" ", COMMAND | OPTION, "searching in Finder"),
    (" ", CONTROL, "the next input source"),
    (" ", CONTROL | OPTION, "the input source menu"),
    ("3", COMMAND | SHIFT, "a picture of the screen"),
    ("4", COMMAND | SHIFT, "a picture of part of the screen"),
    ("5", COMMAND | SHIFT, "pictures and recordings of the screen"),
    ("3", COMMAND | SHIFT | CONTROL, "a picture of the screen"),
    ("4", COMMAND | SHIFT | CONTROL, "a picture of part of the screen"),
    ("\u{f700}", CONTROL, "Mission Control"),
    ("\u{f701}", CONTROL, "the windows of the app in front"),
    ("\u{f702}", CONTROL, "the Space to the left"),
    ("\u{f703}", CONTROL, "the Space to the right"),
    ("\u{1b}", COMMAND | OPTION, "Force Quit"),
    ("q", COMMAND | CONTROL, "locking the screen"),
    ("d", COMMAND | OPTION, "hiding the Dock"),
];

/// The line that gives a command keys.
pub fn line(chord: &Chord, command: Command) -> String {
    let name = row_of(command).and_then(|at| table().get(at)).map_or_else(|| coded(command), |row| row.name.clone());
    format!("{}={name}", chord.written())
}

/// The line that gives keys to no command.
pub fn unbound(chord: &Chord) -> String {
    format!("{}=unbind", chord.written())
}

/// A change the Shortcuts page makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// These keys for the command, in place of the ones named, or besides
    /// those it has; the command that had them has them no more.
    Give(Command, Chord, Option<Chord>),
    /// The command no longer has these keys.
    Drop(Command, Chord),
    /// The command has the keys it has without the person's lines again:
    /// Moonship's, or Ghostty's where they are used.
    Reset(Command),
    /// Every command has, and every line of keys goes.
    ResetAll,
}

/// The values of the `keybind` lines of the file a change takes out, none
/// for every one, and those it adds at the end: only what the change needs,
/// so that a person's own lines stay as they wrote them.
pub fn change(lines: &[String], ghostty: &[String], change: &Change) -> (Option<Vec<String>>, Vec<String>) {
    let parsed: Vec<(&String, Line)> = lines.iter().filter_map(|value| Some((value, parse(value).ok()?))).collect();
    let gone = |taken: &dyn Fn(&Line) -> bool| -> Vec<String> { parsed.iter().filter(|(_, line)| taken(line)).map(|(value, _)| (*value).clone()).collect() };
    let left = |gone: &[String]| -> Vec<String> { lines.iter().filter(|value| !gone.contains(value)).cloned().collect() };
    match change {
        Change::ResetAll => (None, Vec::new()),
        Change::Reset(command) => {
            let given = Keymap::of(&[], ghostty).keys(*command).to_vec();
            let gone = gone(&|line: &Line| line.does == Does::Bind(*command) || given.iter().any(|chord| chord.same(&line.chord)));
            let map = Keymap::of(&left(&gone), ghostty);
            (Some(gone), wanted(&map, *command, &given))
        }
        Change::Drop(command, chord) => {
            let gone = gone(&|line: &Line| line.does == Does::Bind(*command) && line.chord.same(chord));
            let map = Keymap::of(&left(&gone), ghostty);
            let still = map.keys(*command).iter().any(|has| has.same(chord));
            (Some(gone), if still { vec![unbound(chord)] } else { Vec::new() })
        }
        Change::Give(command, chord, instead) => {
            let mut want = Keymap::of(lines, ghostty).keys(*command).to_vec();
            match instead.as_ref().and_then(|old| want.iter().position(|has| has.same(old))) {
                Some(at) => want[at] = chord.clone(),
                None => want.push(chord.clone()),
            }
            let mut kept: Vec<Chord> = Vec::new();
            for chord in want {
                if !kept.iter().any(|has| has.same(&chord)) {
                    kept.push(chord);
                }
            }
            let gone = gone(&|line: &Line| line.chord.same(chord) || line.does == Does::Bind(*command) && !kept.iter().any(|want| want.same(&line.chord)));
            let map = Keymap::of(&left(&gone), ghostty);
            (Some(gone), wanted(&map, *command, &kept))
        }
    }
}

/// The lines that leave a command with these keys, the first of them the
/// one its menu shows, where it has others now.
fn wanted(map: &Keymap, command: Command, want: &[Chord]) -> Vec<String> {
    let has = map.keys(command);
    let mut added: Vec<String> = has.iter().filter(|chord| !want.iter().any(|want| want.same(chord))).map(unbound).collect();
    // A later line comes first, as Ghostty's do.
    added.extend(want.iter().rev().filter(|want| !has.iter().any(|chord| chord.same(want))).map(|chord| line(chord, command)));
    added
}

/// The keys the settings give every command: with Ghostty's, if they say
/// so, read from its file now.
pub fn of_settings(settings: &crate::settings::Settings) -> Keymap {
    let ghostty = if settings.ghostty_keys { ghostty_lines() } else { Vec::new() };
    let map = Keymap::of(&settings.keybinds, &ghostty);
    READ_GHOSTTY.with(|read| *read.borrow_mut() = ghostty);
    map
}

/// The lines of Ghostty's file the keys now were made with.
pub fn ghostty_now() -> Vec<String> {
    READ_GHOSTTY.with(|read| read.borrow().clone())
}

/// How many of Ghostty's lines give a command of Moonship's keys.
pub fn ghostty_shared(lines: &[String]) -> usize {
    lines.iter().filter(|value| parse_ghostty(value).is_some()).count()
}

/// The lines of keys in a settings file's text that are not understood:
/// their numbers, and why.
pub fn problems(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.split_once('#').map_or(line, |(line, _)| line);
        if let Some((name, value)) = line.split_once('=')
            && name.trim() == "keybind"
            && let Err(why) = parse(value)
        {
            found.push((number + 1, why));
        }
    }
    found
}

thread_local! {
    static NOW: RefCell<Rc<Keymap>> = RefCell::new(Rc::new(Keymap::default()));
    static READ_GHOSTTY: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The keys every command has now, as the window last applied them.
pub fn now() -> Rc<Keymap> {
    NOW.with(|now| now.borrow().clone())
}

pub fn set(map: impl Into<Rc<Keymap>>) {
    NOW.with(|now| *now.borrow_mut() = map.into());
}

/// The keys of the commands, for the host of pages on Linux, where a site has
/// what is typed in it: what GDK says is held, the key by its character's
/// number or by GDK's for one that types none, and the command, which the host
/// tells the window where a page gives the keys away. After `own` come those
/// of a person's own lines, and a page gives them all away; with a minus where
/// it does the same by itself and has keys of its own for that, which come
/// first. A key the window takes nowhere, as Backspace alone, is not there.
#[cfg(target_os = "linux")]
pub fn for_pages(map: &Keymap) -> String {
    let given = Keymap::of(&[], &ghostty_now());
    let mut words = [String::from("keys"), String::from(" own")];
    for ((row, has), had) in table().iter().zip(&map.keys).zip(&given.keys) {
        for keys in has {
            let own = !had.iter().any(|had| had.same(keys));
            let chord = keys.pressed_as();
            if chord.held == 0 && function(&chord.key).is_none() {
                continue;
            }
            let named = NAMED.iter().position(|named| named.key == chord.key).map(|at| GDK[at]);
            let key = named.or_else(|| Some(0xffbd + function(&chord.key)? as u32)).or_else(|| chord.key.chars().next().map(u32::from));
            let held: u32 = [(SHIFT, 1), (CONTROL, 1 << 2), (OPTION, 1 << 3), (COMMAND, 1 << 26)].iter().filter(|(flag, _)| chord.held & flag != 0).map(|(_, mask)| mask).sum();
            if let Some(key) = key {
                let after = own && a_page_does(row.command);
                words[usize::from(own)].push_str(&format!(" {held}:{key}:{}{}", if after { "-" } else { "" }, row.command as isize));
            }
        }
    }
    words.concat()
}

/// Whether a page does by itself what a command does, by keys of its own.
#[cfg(target_os = "linux")]
fn a_page_does(command: Command) -> bool {
    use Command::*;
    matches!(command, Find | FindNext | FindPrevious | Bigger | Smaller | ActualSize | NewTerminal | CloseTerminal | NavigateBack | NavigateForward)
}

/// The keys a command has now, as its menu shows them.
pub fn label(command: Command) -> String {
    now().label(command)
}

/// A hint with the keys of a command now, in brackets: none where it has
/// none.
pub fn hint(words: &str, command: Command) -> String {
    match label(command) {
        keys if keys.is_empty() => words.to_owned(),
        keys => format!("{words} ({keys})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::place_keys;

    fn key(code: u16, held: usize, base: &str, characters: &str) -> Key {
        Key { kind: Some(desktop::window::KeyKind::Down), code, modifiers: held, base: base.into(), characters: characters.into(), ..Key::default() }
    }

    #[test]
    fn every_command_has_one_name_a_line_finds_it_by() {
        let rows = table();
        for row in rows {
            assert_eq!(named(&row.name), Some(row.command), "{row:?}");
            assert!(!row.title.is_empty() && !row.name.is_empty(), "{row:?}");
            assert_eq!(rows.iter().filter(|other| other.name == row.name).count(), 1, "{row:?}");
        }
        assert!(rows.iter().any(|row| row.command == Command::Terminal3 && row.title == "Tab 3"));
        assert_eq!(named("new_split:right"), Some(Command::NewPaneRight));
        assert_eq!(named("resize_split:up,25"), Some(Command::DividerUp));
        assert_eq!(named("increase_font_size:2"), Some(Command::Bigger));
        assert_eq!(named("new_tab_card"), Some(Command::NewTabCard));
        assert_eq!(named("new_home_terminal"), Some(Command::NewHomeTerminal));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_page_gives_the_window_the_keys_a_person_chose_and_no_others() {
        fn said(lines: &[&str]) -> (Vec<String>, Vec<String>) {
            let said = for_pages(&Keymap::of(&lines.iter().map(|line| line.to_string()).collect::<Vec<_>>(), &[]));
            let (menus, own) = said.strip_prefix("keys ").unwrap().split_once(" own").unwrap();
            let words = |text: &str| -> Vec<String> { let mut all: Vec<String> = text.split_whitespace().map(String::from).collect(); all.sort_unstable(); all };
            (words(menus), words(own))
        }
        let look = Command::SwitchPageLook as isize;
        let (menus, own) = said(&[]);
        assert!(own.is_empty(), "{own:?}");
        // What a page gives away of the menus' keys: Ctrl and Tab, and
        // Ctrl+Shift with some letters.
        let of = |keys: &str| menus.iter().filter_map(|word| word.strip_prefix(keys)?.strip_prefix(':')?.parse().ok()).filter_map(Command::numbered).next();
        let letters = [("o", Command::GoToTerminal), ("p", Command::Commands), ("t", Command::NewTerminal), ("n", Command::NewWorkspace), ("j", Command::ShowWaitingAgent)];
        for (letter, command) in letters {
            assert_eq!(of(&format!("5:{}", u32::from(letter.chars().next().unwrap()))), Some(command), "{letter} in {menus:?}");
        }
        assert_eq!((of("4:65289"), of("5:65289")), (Some(Command::NextTerminal), Some(Command::PreviousTerminal)), "{menus:?}");
        // A person's own are told apart, a function key alone among them. No
        // key that types or moves by itself is there, whatever a line says.
        let lines = ["ctrl+alt+k=switch_page_look", "super+shift+ş=switch_page_look", "f7=switch_page_look", "ctrl+alt+arrow_up=switch_page_look", "super+alt+enter=switch_page_look", "backspace=switch_page_look", "ctrl+f=find"];
        let (_, own) = said(&lines);
        let mut want: Vec<String> = ["12:107", "5:351", "0:65476", "12:65362", "13:65293"].iter().map(|keys| format!("{keys}:{look}")).collect();
        want.push(format!("4:102:-{}", Command::Find as isize));
        want.sort_unstable();
        assert_eq!(own, want);
        // Taken from the menus' command, they are nobody's.
        assert_eq!(said(&["super+shift+p=unbind"]).0.iter().filter(|word| word.starts_with("5:112:")).count(), 0);
    }

    #[test]
    fn a_line_says_keys_and_a_command_as_ghosttys_do_and_a_broken_one_why() {
        let read = parse("super+shift+k=new_split:right").unwrap();
        assert_eq!(read, Line { chord: Chord { key: "k".into(), held: COMMAND | SHIFT }, does: Does::Bind(Command::NewPaneRight) });
        assert_eq!(parse("cmd+==increase_font_size:1").unwrap().chord, Chord { key: "=".into(), held: COMMAND });
        assert_eq!(parse("ctrl+alt+arrow_left = goto_split:left").unwrap().chord, Chord { key: "\u{f702}".into(), held: CONTROL | OPTION });
        assert_eq!(parse("super+ş=new_tab").unwrap().chord.key, "ş");
        assert_eq!(parse("super+d=unbind").unwrap().does, Does::Unbind);
        for (value, why) in [
            ("super+shift+k", "keys, =, and a command"),
            ("hyper+k=new_tab", "super, ctrl, alt and shift"),
            ("super+nothing=new_tab", "no key called"),
            ("super+k=make_coffee", "no command called"),
            ("ctrl+a>n=new_tab", "one after another"),
            ("global:super+k=new_tab", "global"),
        ] {
            assert!(parse(value).is_err_and(|said| said.contains(why)), "{value}: {:?}", parse(value));
        }
        // What is written is read back the same.
        for chord in [Chord { key: "=".into(), held: COMMAND }, Chord { key: "\u{f704}".into(), held: 0 }, Chord { key: "[".into(), held: COMMAND | OPTION }, Chord { key: "\t".into(), held: CONTROL | SHIFT }] {
            assert_eq!(parse(&line(&chord, Command::Help)).unwrap().chord, chord);
        }
        // Ghostty's names of keys, W3C's among them.
        for (value, key) in [("cmd+KeyA=new_tab", "a"), ("super+digit_1=new_tab", "1"), ("super+BracketLeft=new_tab", "["), ("ctrl+ArrowUp=new_tab", "\u{f700}"), ("shift+k+super=new_tab", "k"), ("super+PageUp=new_tab", "\u{f72c}")] {
            assert_eq!(parse(value).map(|line| line.chord.key), Ok(key.to_owned()), "{value}");
        }
        assert_eq!(parse("clear").unwrap().does, Does::Clear);
    }

    #[test]
    fn a_key_given_anew_leaves_the_command_it_had_and_the_menus_show_it() {
        let map = Keymap::of(&["super+d=new_tab".into(), "super+shift+d=unbind".into()], &[]);
        assert_eq!(map.command(&Chord { key: "d".into(), held: COMMAND }), Some(Command::NewTerminal));
        assert_eq!(map.keys(Command::NewTerminal)[0], Chord { key: "d".into(), held: COMMAND });
        assert!(map.keys(Command::NewPaneRight).is_empty() && map.keys(Command::NewPaneBelow).is_empty());
        assert!(!map.as_given(Command::NewTerminal) && Keymap::default().as_given(Command::NewTerminal));
        let menus = map.menus(&menus::APP);
        let items: Vec<&MenuItem> = menus.iter().flat_map(|menu| menu.items.iter()).collect();
        let shown = |tag: Command| items.iter().find_map(|item| match **item { MenuItem::Command(_, t, key, held) if t == tag as isize => Some((key, held)), _ => None });
        assert_eq!(shown(Command::NewTerminal), Some(("d", COMMAND)));
        assert_eq!(shown(Command::NewPaneRight), Some(("", 0)));
        // Its old key goes with it, as a hidden one.
        assert!(items.iter().any(|item| matches!(**item, MenuItem::Hidden(t, "t", COMMAND) if t == Command::NewTerminal as isize)));
        // A key given to a command is Undo's no more.
        let map = Keymap::of(&["super+z=new_tab".into()], &[]);
        let menus = map.menus(&menus::APP);
        assert!(menus.iter().flat_map(|menu| menu.items.iter()).any(|item| matches!(*item, MenuItem::Action("Undo", _, "", 0))));
        // Ghostty's lines first, the person's over them.
        let map = Keymap::of(&["super+e=new_split:down".into()], &["super+e=new_split:right".into(), "super+r=new_split:right".into(), "super+x=write_scrollback_file".into()]);
        assert_eq!(map.command(&Chord { key: "e".into(), held: COMMAND }), Some(Command::NewPaneBelow));
        assert_eq!(map.keys(Command::NewPaneRight)[0], Chord { key: "r".into(), held: COMMAND });
        let x = Chord { key: "x".into(), held: COMMAND };
        assert_eq!(map.command(&x), Keymap::default().command(&x));
    }

    /// ⇧⌘F was the key of Find in Files, which there is no more. Nobody has
    /// it, nor what Linux showed for it, until a person gives it to a command.
    /// A line that names the one that went is told with its number and passed
    /// over, and those after it do what they say.
    #[test]
    fn the_keys_of_a_command_that_went_are_free_and_a_line_that_names_it_is_passed_over() {
        use crate::settings::{Settings, Steps};
        let with = |key: &str| Chord { key: key.into(), held: COMMAND | SHIFT };
        assert_eq!(Keymap::default().command(&with("f")), None);
        assert_eq!(Command::numbered(231), None);
        assert!(!menus::APP.iter().flat_map(|menu| menu.items.iter()).any(|item| matches!(item, MenuItem::Command(_, 231, ..) | MenuItem::Hidden(231, ..))));
        let text = "keybind = super+shift+j=find_in_files\nkeybind = super+shift+k=find_in_project\nkeybind = super+shift+f=new_tab\nchat-steps = messages-only\n";
        let (settings, told) = Settings::parse(text, &Settings::default());
        assert!(told.len() == 2 && told.iter().zip(1..).all(|((line, why), at)| *line == at && why.contains("no command called")), "{told:?}");
        assert_eq!(problems(text), told);
        assert_eq!(settings.steps, Steps::Messages);
        let map = Keymap::of(&settings.keybinds, &[]);
        assert_eq!([map.command(&with("f")), map.command(&with("j")), map.command(&with("k"))], [Some(Command::NewTerminal), None, None]);
    }

    /// A person's keys for the Issues page do nothing now, and nothing is
    /// said of them: what else has the keys keeps them, and a command they
    /// are given to takes the line's place.
    #[test]
    fn a_line_for_the_page_of_issues_is_passed_over_without_a_word() {
        use crate::settings::Settings;
        let with = |key: &str, held: usize| Chord { key: key.into(), held };
        assert_eq!([Command::numbered(402), Command::numbered(403)], [None, None]);
        assert_eq!(Keymap::default().command(&with("e", COMMAND | OPTION)), None);
        let text = "keybind = super+t=issues\nkeybind = super+shift+j=new_issue\n";
        let (settings, told) = Settings::parse(text, &Settings::default());
        assert_eq!((told, problems(text)), (vec![], vec![]));
        let map = Keymap::of(&settings.keybinds, &[]);
        assert_eq!([map.command(&with("t", COMMAND)), map.command(&with("j", COMMAND | SHIFT))], [Some(Command::NewTerminal), None]);
        let (gone, added) = change(&settings.keybinds, &[], &Change::Give(Command::Help, with("j", COMMAND | SHIFT), None));
        assert_eq!(gone, Some(vec!["super+shift+j=new_issue".to_owned()]));
        assert_eq!(added.last().map(String::as_str), Some("super+shift+j=moonship_help"));
    }

    /// New Work was called New Workspace, and does what Add Project did; a
    /// shell in the home folder was a temp project: the keys a person gave
    /// them then are still their own, and a change on the page takes that
    /// line out.
    #[test]
    fn the_keys_given_to_a_command_under_its_name_of_before_are_still_its_own() {
        let k = Chord { key: "k".into(), held: COMMAND | SHIFT };
        for (command, names) in [(Command::NewWorkspace, ["new_work", "new_workspace", "add_project"]), (Command::NewHomeTerminal, ["new_tab_without_a_project", "new_terminal_in_home_folder", "new_temp_project"])] {
            for name in names {
                assert_eq!(named(name), Some(command), "{name}");
                let lines = vec![format!("super+shift+k={name}")];
                assert_eq!(Keymap::of(&lines, &[]).command(&k), Some(command));
                assert_eq!(change(&lines, &[], &Change::Reset(command)), (Some(lines.clone()), vec![]));
            }
        }
        assert_eq!(Command::numbered(340), None);
    }

    #[test]
    fn a_change_on_the_page_writes_only_the_lines_it_needs_and_takes_back_its_own() {
        let k = Chord { key: "k".into(), held: COMMAND | SHIFT };
        let t = Chord { key: "t".into(), held: COMMAND };
        // New keys: the old ones go, and the new ones are New Tab's alone.
        let (gone, added) = change(&[], &[], &Change::Give(Command::NewTerminal, k.clone(), Some(t.clone())));
        assert_eq!((gone, added), (Some(vec![]), vec!["super+t=unbind".to_owned(), "super+shift+k=new_tab".to_owned()]));
        let lines = vec!["super+t=unbind".to_owned(), "super+shift+k=new_tab".to_owned(), "ctrl+alt+x=toggle_split_zoom".to_owned()];
        let map = Keymap::of(&lines, &[]);
        assert_eq!(map.keys(Command::NewTerminal), std::slice::from_ref(&k));
        // Keys another command had go from it, by taking its line.
        let d = Chord { key: "d".into(), held: COMMAND };
        let (gone, added) = change(&lines, &[], &Change::Give(Command::NewPaneRight, k.clone(), Some(d.clone())));
        assert_eq!(gone, Some(vec!["super+shift+k=new_tab".to_owned()]));
        assert_eq!(added, vec!["super+d=unbind".to_owned(), "super+shift+k=new_split:right".to_owned()]);
        // Its own keys again need no line, and take the one that unbinds them.
        let (gone, added) = change(&lines, &[], &Change::Give(Command::NewTerminal, t.clone(), Some(k.clone())));
        assert_eq!((gone, added), (Some(vec!["super+t=unbind".to_owned(), "super+shift+k=new_tab".to_owned()]), vec![]));
        // Reset takes out the lines of the command and of its keys.
        let (gone, added) = change(&lines, &[], &Change::Reset(Command::NewTerminal));
        assert_eq!((gone, added), (Some(vec!["super+t=unbind".to_owned(), "super+shift+k=new_tab".to_owned()]), vec![]));
        let (gone, added) = change(&lines, &[], &Change::Drop(Command::NewTerminal, k.clone()));
        assert_eq!((gone, added), (Some(vec!["super+shift+k=new_tab".to_owned()]), vec![]));
        let enter = Chord { key: "\r".into(), held: COMMAND | SHIFT };
        let (gone, added) = change(&[], &[], &Change::Drop(Command::ZoomPane, enter));
        assert_eq!((gone, added), (Some(vec![]), vec!["super+shift+enter=unbind".to_owned()]));
        assert_eq!(change(&lines, &[], &Change::ResetAll), (None, vec![]));
        // Keys added beside those a command has, and one of them taken away.
        let (gone, added) = change(&[], &[], &Change::Give(Command::NewTerminal, k.clone(), None));
        assert_eq!((gone, added), (Some(vec![]), vec!["super+shift+k=new_tab".to_owned()]));
        let both = vec!["super+shift+k=new_tab".to_owned()];
        assert_eq!(Keymap::of(&both, &[]).keys(Command::NewTerminal), [k.clone(), t.clone()]);
        assert_eq!(change(&both, &[], &Change::Drop(Command::NewTerminal, k.clone())), (Some(both.clone()), vec![]));
        assert_eq!(change(&both, &[], &Change::Drop(Command::NewTerminal, t.clone())), (Some(vec![]), vec!["super+t=unbind".to_owned()]));
        // After a line that clears every key, Reset writes the command's own.
        let cleared = vec!["clear".to_owned()];
        assert!(Keymap::of(&cleared, &[]).keys(Command::NewTerminal).is_empty());
        assert_eq!(change(&cleared, &[], &Change::Reset(Command::NewTerminal)), (Some(vec![]), vec!["super+t=new_tab".to_owned()]));
        // A file's lines of keys that say nothing are told by their number.
        assert_eq!(problems("theme = dark\nkeybind = super+k=new_tab\nkeybind = super+k=nothing # mine\n").len(), 1);
        assert_eq!(problems("keybind = super+k=nothing\n")[0].0, 1);
    }

    #[test]
    fn ghosttys_file_is_read_only_where_it_is_a_file_of_a_sane_size() {
        let dir = std::env::temp_dir().join(format!("ms-ghostty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        std::fs::write(dir.join("config"), "keybind = super+d=new_tab\n").unwrap();
        std::fs::write(dir.join("huge"), vec![b'#'; GHOSTTY_BYTES as usize + 1]).unwrap();
        assert_eq!(ghostty_file(&dir.join("config")).as_deref(), Some(&b"keybind = super+d=new_tab\n"[..]));
        assert_eq!(ghostty_file(&dir.join("folder")), None);
        assert_eq!(ghostty_file(&dir.join("huge")), None);
        assert_eq!(ghostty_file(&dir.join("none")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_are_recorded_as_the_keyboard_names_them_and_never_a_character_typed() {
        // A Turkish Q keyboard: ş is a letter of its own, Option and 8 types [.
        assert_eq!(recorded(&key(0x29, COMMAND, "ş", "ş")), Ok(Chord { key: "ş".into(), held: COMMAND }));
        assert!(matches!(recorded(&key(0x1c, OPTION, "8", "[")), Err(Refused::Why(why)) if why.contains("“[”")));
        assert_eq!(recorded(&key(0x1c, COMMAND | OPTION, "8", "[")), Ok(Chord { key: "8".into(), held: COMMAND | OPTION }));
        // A dead key types nothing alone.
        assert!(matches!(recorded(&key(0x18, COMMAND, "", "")), Err(Refused::Why(_))));
        assert!(matches!(recorded(&key(0x0e, SHIFT, "e", "E")), Err(Refused::Why(_))));
        assert!(matches!(recorded(&key(0x7e, 0, "", "")), Err(Refused::Why(_))));
        assert_eq!(recorded(&key(0x7e, OPTION, "", "")), Ok(Chord { key: "\u{f700}".into(), held: OPTION }));
        assert_eq!(recorded(&key(0x60, 0, "", "")), Ok(Chord { key: function_key(5), held: 0 }));
        assert_eq!(recorded(&key(0x35, 0, "", "")), Err(Refused::Stop));
        assert_eq!(recorded(&key(0x33, 0, "", "")), Err(Refused::Clear));
        assert!(matches!(recorded(&key(0x08, COMMAND, "c", "c")), Err(Refused::Why(why)) if why.contains("Copy")));
        if cfg!(target_os = "macos") {
            assert!(matches!(recorded(&key(0x15, COMMAND | SHIFT, "4", "$")), Err(Refused::Why(why)) if why.contains("the system’s")));
        }
        // What is recorded is matched where the keyboard types it.
        let map = Keymap::of(&["super+alt+8=new_tab".into()], &[]);
        assert_eq!(map.pressed(&key(0x1c, COMMAND | OPTION, "8", "[")), Some(Command::NewTerminal));
        // Keys told by their place are the command's while it has them.
        assert_eq!(Keymap::default().pressed(&key(0x1e, COMMAND | OPTION, "ü", "~")), Some(Command::NavigateForward));
        let map = Keymap::of(&["super+alt+bracket_right=unbind".into()], &[]);
        assert_eq!(map.pressed(&key(0x1e, COMMAND | OPTION, "ü", "~")), None);
    }

    /// The primary menu of Linux names each command by its title: one that
    /// is new or renamed here stands there too, and not at the end of a
    /// page it has nothing to do with.
    #[cfg(target_os = "linux")]
    #[test]
    fn every_command_of_the_menus_has_its_place_in_the_menu_of_linux() {
        assert_eq!(desktop::window::misplaced(&menus::APP), Vec::<String>::new());
    }

    /// Every part gives its commands keys in `menus.rs`: no two commands,
    /// and no command and an action of the menus (Copy, Undo, Hide…), are
    /// pressed with the same keys on this computer, Linux's Ctrl and Shift
    /// for a Mac's Command counted (the joined tree of 0.29). Nor is any of
    /// them a key the chat's field takes for itself (`FIELD`): a command and
    /// the menus have a key before the field does (`Window::shortcut`, and a
    /// Mac's menus before the view), so the field would never have it. A
    /// project's actions have the keys of the commands Action 1 to 9, and
    /// each key runs one action alone: the person's own before a
    /// repository's, never a repository's key they have not seen.
    #[test]
    fn no_two_commands_or_actions_of_the_menus_have_the_same_keys() {
        let mut given: Vec<(Chord, String)> = Vec::new();
        for row in table() {
            given.extend(row.defaults.iter().map(|chord| (chord.clone(), format!("{:?}", row.command))));
        }
        // Linux's menus carry these of the Mac's actions alone.
        let shown = |action: &std::ffi::CStr| !cfg!(target_os = "linux") || [c"copy:", c"paste:", c"toggleFullScreen:", c"performMiniaturize:", c"performZoom:", c"arrangeInFront:"].contains(&action);
        for item in menus::APP.iter().flat_map(|menu| menu.items.iter()) {
            if let MenuItem::Action(title, action, key, held) = *item
                && !key.is_empty()
                && shown(action)
                && !given.iter().any(|(_, by)| by == title)
            {
                given.push((Chord::of_menu(key, held), title.to_owned()));
            }
        }
        let mut both = Vec::new();
        for (at, (chord, by)) in given.iter().enumerate() {
            for (other, by_other) in &given[at + 1..] {
                if by != by_other && chord.same(other) {
                    both.push(format!("{} {by} and {by_other}", chord.label()));
                }
            }
        }
        // The keys of each place, as this computer presses them and as a
        // Mac names them: within a place, no two rows have the same keys
        // unless their conditions differ; and a key a command of the menus
        // has too is that command's own, doing it there, as the page says:
        // a menu has its keys first, so a place never takes another's.
        let default = Keymap::default();
        for (mac, menus) in [(false, menu_keys(&default, false)), (true, menu_keys(&default, true))] {
            for place in &place_keys::PLACES {
                let keys = |row: &place_keys::Row| if mac { row.mac_keys() } else { row.keys() };
                for (at, row) in place.rows.iter().enumerate() {
                    // Two that never stand together share what they like.
                    let together = |other: &&place_keys::Row| {
                        row.with.zip(other.with).is_none_or(|(a, b)| a.iter().any(|way| b.contains(way))) && row.talks.zip(other.talks).is_none_or(|(a, b)| a.iter().any(|way| b.contains(way)))
                    };
                    for other in place.rows[at + 1..].iter().filter(together) {
                        if row.when == other.when && keys(row).iter().any(|key| keys(other).contains(key)) {
                            both.push(format!("{}: {} and {}", place.word, row.does, other.does));
                        }
                    }
                    let shared = place_keys::shared(&keys(row), &menus);
                    let said = place_keys::says(row, &shared, Chord::label_as_held);
                    for ((key, name, title), said) in shared.iter().zip(&said) {
                        let named = matches!(row.over, place_keys::Over::Same(over) if over == *name);
                        if !named || !said.contains(title) {
                            both.push(format!("{} in {} ({}) is {name}'s{}", key.label_as_held(), place.word, row.does, if mac { " on a Mac" } else { "" }));
                        }
                    }
                }
            }
        }
        // The chat's field, as the clash test first read it: its keys are
        // the table's, and Zoom Pane's is not among them.
        let field = place_keys::place("chat-field").map_or(0, |place| place.rows.len());
        assert!(field >= 11, "the chat's field has {field} rows");
        // The key the field leaves to a command, as Ghostty's Zoom Pane.
        let zoom = Chord { key: "\r".into(), held: COMMAND | SHIFT };
        assert!(given.iter().any(|(chord, by)| *by == "ZoomPane" && chord.same(&zoom)), "⇧⌘↩ is Zoom Pane's");
        // A project's actions: the keys of Action 1 to 9 are in the menus
        // above, and each runs one action. Every key is claimed by a
        // repository's action, one it has not yet shown, and the person's
        // own, the repository's first.
        let actions = |sources: &[&str]| {
            let mut list = Vec::new();
            for n in 1..=9 {
                for label in sources {
                    let (source, unseen) = match *label {
                        "own" => ("own", String::new()),
                        "unseen" => ("repository", format!(r#","unseen":"{}""#, "d".repeat(64))),
                        _ => ("repository", String::new()),
                    };
                    list.push(format!(r#"{{"id":"{label}-{n}","name":"A","command":"a","key":{n},"source":"{source}"{unseen}}}"#));
                }
            }
            let body = format!(r#"{{"list":[{}]}}"#, list.join(","));
            crate::app::actions::Actions::read(&body, &crate::json::parse(&body).unwrap()).unwrap()
        };
        for (sources, runs) in [(&["repository", "unseen", "own"][..], Some("own")), (&["unseen", "repository"][..], Some("repository")), (&["unseen"][..], None)] {
            let actions = actions(sources);
            for n in 1..=9 {
                let keyed: Vec<&str> = actions.list.iter().filter(|a| actions.key_of(a) == n).map(|a| a.id.as_str()).collect();
                if keyed.len() > 1 || actions.keyed(n).map(|a| a.id.clone()) != runs.map(|label| format!("{label}-{n}")) {
                    both.push(format!("Action {n} of {sources:?} runs {keyed:?}"));
                }
            }
        }
        for n in 1..=9 {
            let chord = Chord { key: n.to_string(), held: CONTROL | COMMAND };
            let by = Command::numbered(Command::Action1 as isize + n - 1).map(|command| format!("{command:?}"));
            if !given.iter().any(|(given, of)| Some(of) == by.as_ref() && given.same(&chord)) {
                both.push(format!("Action {n} without ⌃⌘{n}"));
            }
        }
        assert!(both.is_empty(), "{both:#?}");
    }

    /// Words that name a key name the one this system has: where they say ⌘,
    /// ⌥, ⌃ or ⇧ before a key, what they say on Linux stands beside them, or
    /// they are made of a command's keys (`hint`).
    #[test]
    fn no_words_of_the_window_name_a_macs_keys_alone() {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, found);
                    continue;
                }
                // The tables of the keys, and the sheet the look is seen on.
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if !name.ends_with(".rs") || ["place_keys.rs", "look_sheet.rs", "tests.rs"].contains(&name.as_str()) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                // What a file's own tests say is theirs.
                let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap_or_default();
                let lines: Vec<&str> = code.lines().map(|line| line.split("// ").next().unwrap_or_default()).collect();
                for (at, line) in lines.iter().enumerate() {
                    let mut chars = line.chars().peekable();
                    let mut named = false;
                    while let Some(c) = chars.next() {
                        named |= "⌘⌥⌃⇧".contains(c) && chars.peek().is_some_and(|next| next.is_ascii_alphanumeric() || "↑↓←→↩⏎⌫⌘⌥⌃⇧".contains(*next));
                    }
                    let both = lines[at.saturating_sub(2)..=at].iter().any(|line| line.contains("target_os"));
                    if named && !both && !line.trim_start().starts_with("//") {
                        found.push(format!("{}:{}: {}", path.display(), at + 1, line.trim()));
                    }
                }
            }
        }
        let mut found = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app"), &mut found);
        assert!(found.is_empty(), "only a Mac's keys:\n{}", found.join("\n"));
        // Nor does the list of the places' keys.
        for place in &place_keys::PLACES {
            for row in place.rows.iter().filter(|row| !matches!(row.linux, place_keys::Linux::None)) {
                assert!(!format!("{} {}", row.does, row.when).contains(['⌘', '⌥', '⌃', '⇧']), "{}: {}", place.word, row.does);
            }
        }
    }
}
