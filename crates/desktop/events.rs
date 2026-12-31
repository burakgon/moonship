//! Input, menu and display events shared by the two window adapters.
use std::ffi::CStr;

#[path = "heard.rs"]
pub mod heard;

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
    /// What the menus do with a key [`for_text`] alone, where no text has
    /// the keyboard.
    pub menu: Option<isize>,
}

/// Whether text answers a key that its view does not get by itself. AppKit
/// keeps Command with an arrow for its own text, and on Linux the menus
/// have Control and Shift with one. The window is told of the key as of any
/// other, and is to do what the menus would, or nothing, where no text has
/// the keyboard.
pub fn for_text(key: &Key) -> bool {
    use modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
    const HOME: u16 = 0x73;
    const END: u16 = 0x77;
    const LEFT: u16 = 0x7b;
    const UP: u16 = 0x7e;
    let held = key.modifiers & (SHIFT | CONTROL | OPTION | COMMAND);
    let arrow = (LEFT..=UP).contains(&key.code);
    // Command with Left or Right alone is a Terminal's as well.
    held == COMMAND && matches!(key.code, 0x7d | UP)
        || held == COMMAND | SHIFT && arrow
        || cfg!(target_os = "linux") && held == CONTROL | SHIFT && (arrow || matches!(key.code, HOME | END))
}

/// What Option does to the keys pressed with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionKey {
    /// It types what the keyboard layout gives it, as in other apps.
    Types,
    /// It is Alt: its keys go to the handler with no text, never through
    /// an input method.
    Alt,
    /// Alt on the U.S. layouts (U.S., ABC and U.S. International), whose
    /// Option characters few type; it types on the others, which need it
    /// for characters such as the @ of a Turkish keyboard.
    #[default]
    AltOnUsLayouts,
    /// The left one is Alt, the right one types; or the other way round.
    LeftAlt,
    RightAlt,
}

/// What the view tells its handler.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// What the native browser tells of a page, by its number.
    Browser {
        id: u32,
        action: u32,
    },
    /// What a page that is drawn in the view itself tells, by its number.
    Web {
        page: u32,
        tells: Web,
    },
    Key(Key),
    /// Text an input method commits outside a key press, as when a
    /// candidate is clicked, or the emoji picker's.
    Text(String),
    /// Text an input method is composing, shown where the text cursor is
    /// until it is committed or cancelled; empty when there is none.
    /// `selected` is where the input method's own cursor is in it, in chars.
    Marked {
        text: String,
        selected: usize,
    },
    /// The display is ready for the frame [`View::request_frame`] asked for.
    Frame,
    /// The view's size changed: in pixels, and pixels to a point.
    Resized {
        width: usize,
        height: usize,
        scale: f64,
    },
    /// A [`Waker`] woke the main thread.
    Wake,
    /// The window is asked to close, as by its button.
    Close,
    /// The application is asked to quit from outside its windows and menus,
    /// as by the Dock or as the user logs out.
    Quit,
    /// The application was opened while it runs, as by a press on its icon
    /// in the Dock. The system brings the windows there are forward.
    Reopen,
    /// A mouse button went down or came up, or the pointer moved.
    Mouse(Mouse),
    /// The pointer left the view, as off the window's edge.
    Left,
    /// The wheel or the trackpad scrolled.
    Scroll(Scroll),
    /// Two fingers on the trackpad went apart or together, or tapped twice.
    Pinch(Pinch),
    /// The window became the key window, or stopped being it.
    Focus(bool),
    /// Some of the window came to show on a screen, or none of it shows
    /// any more: hidden, minimized, or covered whole by other windows.
    Visible(bool),
    /// Paste was chosen: the text on the pasteboard.
    Paste(String),
    /// What [`View::ask_pasteboard`] asked for, by the number it gave: the
    /// text on the pasteboard, none if there is no text.
    Pasteboard {
        asked: usize,
        text: Option<String>,
    },
    /// Paste was chosen with a picture on the pasteboard and no text: the
    /// PNG file it was written to, in a folder of the application's own.
    Picture(String),
    /// Files or text were dropped on the view, at a pixel of it: each file
    /// by its path, each piece of text as it is, in the order dragged.
    Drop {
        items: Vec<Dropped>,
        x: f64,
        y: f64,
    },
    /// Copy was chosen.
    Copy,
    /// The view's appearance changed: its window's, the application's or
    /// the system's, whichever it follows.
    Appearance,
    /// One of the application's commands was chosen, from a menu or by its
    /// key.
    Command(isize),
    /// A folder, or a file in one, was given to the application from
    /// outside its window: dropped on its Dock icon, opened with it from
    /// Finder, or sent by Finder's service.
    Open(String),
    /// What [`View::choose_folder`] asked for, by its path: none if the user
    /// thought better of it.
    Folder(Option<String>),
    /// What [`View::choose_files`] asked for: the files chosen, none if the
    /// user thought better of it.
    Files(Vec<String>),
    /// What [`View::choose_place`] asked for: where to keep a file, by its
    /// path, none if the user thought better of it.
    Place(Option<String>),
    /// The window entered or left native full screen, where its title bar
    /// and traffic lights hide.
    FullScreen(bool),
    /// A screen reader presses what the window told of by this key
    /// ([`heard::Heard::key`]).
    Heard(String),
}

/// What a page that is drawn in the view itself tells.
#[derive(Clone, Debug, PartialEq)]
pub enum Web {
    /// What the script beside the page says.
    Said(String),
    /// All it is made of is there, or did not come.
    Loaded,
    /// How it looks, as it was asked: none where the system made no picture.
    Picture(Option<WebPicture>),
    /// It got the keys, or gave them away.
    Keys(bool),
    /// The process that drew it ended.
    Ended,
}

/// How a page looks: red, green, blue and alpha, the colors multiplied by
/// alpha, rows top to bottom.
#[derive(Clone, PartialEq)]
pub struct WebPicture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for WebPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WebPicture({} by {})", self.width, self.height)
    }
}

/// What was dropped on the view: a file, by its path, or text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    File(String),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    Down,
    Up,
    /// Moved with a button held.
    Dragged,
    /// Moved with none held.
    Moved,
}

/// What the mouse did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mouse {
    pub kind: MouseKind,
    /// 0 for the left button, 1 the right, 2 the middle, then the others.
    pub button: usize,
    /// Where, in pixels from the view's top left.
    pub x: f64,
    pub y: f64,
    /// [`modifiers`] held.
    pub modifiers: usize,
    /// 1 for a single click, 2 for a double: for presses and releases.
    pub clicks: usize,
}

impl Mouse {
    /// Whether it is of the button that asks for a menu: the right one, or
    /// on macOS the left with Control held.
    pub fn second(&self) -> bool {
        self.button == 1 || cfg!(target_os = "macos") && self.button == 0 && self.modifiers & modifiers::CONTROL != 0
    }
}

/// Where in its gesture a scroll is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Glide {
    /// A wheel's: each turn stands for itself.
    #[default]
    Wheel,
    /// The fingers are on the trackpad; they left it; and it goes on by
    /// itself, as fast as they were.
    Held,
    Left,
    Alone,
}

/// A scroll of the wheel or the trackpad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scroll {
    /// Positive toward the top and the left of what is scrolled: in lines,
    /// or in points when `precise`.
    pub dx: f64,
    pub dy: f64,
    /// A trackpad's (or a precise mouse's) scroll, in points.
    pub precise: bool,
    pub glide: Glide,
    /// Where, in pixels from the view's top left.
    pub x: f64,
    pub y: f64,
    pub modifiers: usize,
}

/// Two fingers that ask to see something closer, or from further away.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pinch {
    /// How many times as large what is under them gets, since the last of
    /// these. None for two fingers that tapped twice: closer, or all of it
    /// again.
    pub by: Option<f64>,
    /// Where, in pixels from the view's top left.
    pub x: f64,
    pub y: f64,
}

/// What the pointer looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Arrow,
    /// Over text that can be selected.
    Text,
    /// Over a divider between things side by side, or one above the other.
    ResizeAcross,
    ResizeDown,
    /// Over a link a click opens.
    Link,
    /// Over what can be moved by dragging it; and while it is.
    Grab,
    Grabbing,
}

/// A menu of the menu bar: its title and its items.
#[derive(Debug)]
pub struct Menu {
    pub title: &'static str,
    pub items: &'static [MenuItem],
}

/// An item of a menu, with its key and the modifier keys held with it.
#[derive(Debug)]
pub enum MenuItem {
    /// One of AppKit's actions, sent to whatever responds to it.
    Action(&'static str, &'static CStr, &'static str, usize),
    /// One of the application's commands, told to the view as
    /// `Event::Command` with its number.
    Command(&'static str, isize, &'static str, usize),
    /// A label discovered while opening a contextual menu.
    Choice(String, isize),
    /// The one of several choices that holds now, with a tick beside it.
    Chosen(String, isize),
    /// What the items under it have in common. It cannot be chosen.
    Heading(String),
    /// Another key for a command, which the menu does not show.
    Hidden(isize, &'static str, usize),
    /// The Services submenu, which macOS fills.
    Services,
    Separator,
}

/// Parts a contextual menu item's title from a dim line under it: what a
/// press on it runs, say. A menu that dims no part of a row shows it after
/// the title, past a middle dot.
pub const MENU_DETAIL: char = '\u{1f}';

/// Where a pasted picture is written.
pub fn picture_path() -> Option<std::path::PathBuf> {
    picture_file("Pasted Picture", "png")
}

/// Where a picture is written that Moonship makes of another: a folder of
/// this process's own, for as long as the computer keeps its temporary
/// files, each picture by its number.
pub fn picture_file(name: &str, extension: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let folder = std::env::temp_dir().join(format!("moonship-pictures-{}", std::process::id()));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
    Some(folder.join(format!("{name} {}.{extension}", NEXT.fetch_add(1, Ordering::Relaxed))))
}
