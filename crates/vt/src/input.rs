//! What the user does, written as the bytes the program asked for: a key,
//! a paste, a change of focus, the mouse.

use crate::{Modes, MouseFormat, MouseTracking};

/// Modifier keys held, numbered as the kitty keyboard protocol numbers
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers(pub u8);

impl Modifiers {
    pub const NONE: Modifiers = Modifiers(0);
    pub const SHIFT: Modifiers = Modifiers(1);
    pub const ALT: Modifiers = Modifiers(2);
    pub const CONTROL: Modifiers = Modifiers(4);
    pub const SUPER: Modifiers = Modifiers(8);
    pub const HYPER: Modifiers = Modifiers(16);
    pub const META: Modifiers = Modifiers(32);
    pub const CAPS_LOCK: Modifiers = Modifiers(64);
    pub const NUM_LOCK: Modifiers = Modifiers(128);

    pub fn contains(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }
}

impl Modifiers {
    /// Shift, Alt, Control and Command: the modifiers but for the locks.
    fn held(self) -> u8 {
        self.0 & !(Self::CAPS_LOCK.0 | Self::NUM_LOCK.0)
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Modifiers;

    fn bitor(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 | other.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wheel {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEvent {
    Press(MouseButton),
    Release(MouseButton),
    /// The pointer moved to another cell (another pixel, when the program
    /// takes pixels), a button held or none.
    Motion { held: Option<MouseButton> },
    /// A step of the wheel.
    Wheel(Wheel),
}

/// What the mouse did, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mouse {
    pub event: MouseEvent,
    /// The cell, counted from 0.
    pub col: u16,
    pub row: u16,
    /// The pixel in the screen, counted from 0, for a program that takes
    /// pixels.
    pub x: u32,
    pub y: u32,
    pub modifiers: Modifiers,
}

impl Modes {
    /// Pasted text, as the program is sent it. Control characters are
    /// dropped but for tabs and line ends: they would act rather than show,
    /// and a pasted escape could end a bracketed paste early and have the
    /// rest typed as commands. A program that has not asked for bracketed
    /// pastes cannot tell them from typing, so lines end as the return key
    /// ends them.
    pub fn paste(&self, text: &str) -> Vec<u8> {
        let kept: String = text.chars().filter(|&c| matches!(c, '\t' | '\n' | '\r') || !c.is_control()).collect();
        if self.bracketed_paste {
            return [b"\x1b[200~", kept.as_bytes(), b"\x1b[201~"].concat();
        }
        kept.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }

    /// What a change of focus sends, if the program asked (mode 1004).
    pub fn focus(&self, focused: bool) -> Option<&'static [u8]> {
        self.focus_events.then_some(if focused { b"\x1b[I" } else { b"\x1b[O" })
    }

    /// What the mouse sends, if the program asked for it: in the encoding
    /// it chose, as xterm writes it. Positions an encoding cannot hold are
    /// not sent. A program that does not track the mouse is sent arrow keys
    /// for the wheel on the alternate screen (mode 1007).
    pub fn mouse(&self, mouse: Mouse) -> Option<Vec<u8>> {
        use MouseEvent::{Motion, Press, Release};
        use MouseTracking::{Drag, Motion as All};
        let sgr = matches!(self.mouse_format, MouseFormat::Sgr | MouseFormat::SgrPixels);
        let code = match (mouse.event, self.mouse) {
            (MouseEvent::Wheel(wheel), MouseTracking::None) => return self.wheel_keys(wheel),
            (_, MouseTracking::None) => return None,
            // X10 compatibility: presses of the first three buttons, without
            // modifiers.
            (Press(button @ (MouseButton::Left | MouseButton::Middle | MouseButton::Right)), MouseTracking::Press) => button_code(button),
            (_, MouseTracking::Press) => return None,
            (event, tracking) => {
                let code = match (event, tracking) {
                    (Press(button), _) => button_code(button),
                    // Only SGR says which button was released.
                    (Release(button), _) => if sgr { button_code(button) } else { 3 },
                    (MouseEvent::Wheel(wheel), _) => 64 + wheel as u32,
                    (Motion { held: Some(button) }, Drag | All) => 32 + button_code(button),
                    (Motion { held: None }, All) => 32 + 3,
                    (Motion { .. }, _) => return None,
                };
                code | modifier_bits(mouse.modifiers)
            }
        };
        let (x, y) = match self.mouse_format {
            MouseFormat::SgrPixels => (mouse.x + 1, mouse.y + 1),
            _ => (u32::from(mouse.col) + 1, u32::from(mouse.row) + 1),
        };
        let release = matches!(mouse.event, Release(_));
        match self.mouse_format {
            MouseFormat::Default => {
                let byte = |n: u32| u8::try_from(32 + n).ok();
                Some(vec![0x1b, b'[', b'M', byte(code)?, byte(x)?, byte(y)?])
            }
            // Each number as a character, up to two bytes of UTF-8.
            MouseFormat::Utf8 => {
                let mut out = b"\x1b[M".to_vec();
                for n in [code, x, y] {
                    let c = char::from_u32(32 + n).filter(|&c| c < '\u{800}')?;
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                Some(out)
            }
            MouseFormat::Sgr | MouseFormat::SgrPixels => Some(format!("\x1b[<{code};{x};{y}{}", if release { 'm' } else { 'M' }).into_bytes()),
            MouseFormat::Urxvt => Some(format!("\x1b[{};{x};{y}M", 32 + code).into_bytes()),
        }
    }

    /// The arrow key a step of the wheel sends to a program on the
    /// alternate screen that does not track the mouse.
    fn wheel_keys(&self, wheel: Wheel) -> Option<Vec<u8>> {
        if !(self.alt_screen && self.alternate_scroll) {
            return None;
        }
        let key = match wheel {
            Wheel::Up => b'A',
            Wheel::Down => b'B',
            Wheel::Left | Wheel::Right => return None,
        };
        Some(if self.app_cursor_keys { vec![0x1b, b'O', key] } else { vec![0x1b, b'[', key] })
    }
}

/// xterm's number for a button.
fn button_code(button: MouseButton) -> u32 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::Back => 128,
        MouseButton::Forward => 129,
    }
}

/// The modifiers xterm reports with the mouse: shift, meta (alt) and
/// control.
fn modifier_bits(m: Modifiers) -> u32 {
    u32::from(m.contains(Modifiers::SHIFT)) * 4 + u32::from(m.contains(Modifiers::ALT)) * 8 + u32::from(m.contains(Modifiers::CONTROL)) * 16
}

/// A key, as the kitty keyboard protocol names it: those a Mac keyboard has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A key that types text, by what it types with no modifier on the
    /// layout in use (a letter in lowercase).
    Char(char),
    Escape,
    Enter,
    Tab,
    Backspace,
    Insert,
    Delete,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    CapsLock,
    /// Clear on a Mac keypad.
    NumLock,
    Menu,
    /// F1 to F35.
    F(u8),
    Keypad(Keypad),
    LeftShift,
    LeftControl,
    LeftAlt,
    LeftSuper,
    RightShift,
    RightControl,
    RightAlt,
    RightSuper,
}

/// A key of the numeric keypad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keypad {
    /// 0 to 9.
    Digit(u8),
    Decimal,
    Divide,
    Multiply,
    Subtract,
    Add,
    Enter,
    Equal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Press,
    Repeat,
    Release,
}

/// A key pressed, held or let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent<'a> {
    pub key: Key,
    pub action: KeyAction,
    /// The modifiers held once the event is over, a modifier key's own
    /// included while it is down, and Option though it composed the text.
    pub modifiers: Modifiers,
    /// What the key types with Shift, given when Shift is held.
    pub shifted: Option<char>,
    /// The key in the same place on a US keyboard.
    pub base: Option<char>,
    /// What the key types: nothing when it types nothing, as with Control
    /// or Command held. A release keeps what its press had but the text.
    pub text: &'a str,
}

/// How a key is written once it leaves the legacy encodings: `CSI number u`,
/// `CSI number ~`, or `CSI 1 letter`.
enum Form {
    U(u32),
    Tilde(u32),
    Letter(u8),
}

impl Key {
    /// Keys that only modify others, and the locks: sent only to a program
    /// that asked for every key.
    fn modifies(self) -> bool {
        use Key::*;
        matches!(self, CapsLock | NumLock | LeftShift | LeftControl | LeftAlt | LeftSuper | RightShift | RightControl | RightAlt | RightSuper)
    }

    /// The key a keypad key stands for when the program asked for nothing.
    fn folded(self) -> Key {
        match self {
            Key::Keypad(Keypad::Digit(d)) => Key::Char(char::from(b'0' + d)),
            Key::Keypad(Keypad::Decimal) => Key::Char('.'),
            Key::Keypad(Keypad::Divide) => Key::Char('/'),
            Key::Keypad(Keypad::Multiply) => Key::Char('*'),
            Key::Keypad(Keypad::Subtract) => Key::Char('-'),
            Key::Keypad(Keypad::Add) => Key::Char('+'),
            Key::Keypad(Keypad::Enter) => Key::Enter,
            Key::Keypad(Keypad::Equal) => Key::Char('='),
            key => key,
        }
    }

    fn form(self) -> Form {
        use Form::*;
        match self {
            Key::Char(c) => U(u32::from(c)),
            Key::Escape => U(27),
            Key::Enter => U(13),
            Key::Tab => U(9),
            Key::Backspace => U(127),
            Key::Insert => Tilde(2),
            Key::Delete => Tilde(3),
            Key::PageUp => Tilde(5),
            Key::PageDown => Tilde(6),
            Key::Up => Letter(b'A'),
            Key::Down => Letter(b'B'),
            Key::Right => Letter(b'C'),
            Key::Left => Letter(b'D'),
            Key::Home => Letter(b'H'),
            Key::End => Letter(b'F'),
            Key::CapsLock => U(57358),
            Key::NumLock => U(57360),
            Key::Menu => U(57363),
            Key::F(1) => Letter(b'P'),
            Key::F(2) => Letter(b'Q'),
            // CSI R is the cursor position report's.
            Key::F(3) => Tilde(13),
            Key::F(4) => Letter(b'S'),
            Key::F(n @ 5..=12) => Tilde([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)]),
            Key::F(n) => U(57376 + u32::from(n.saturating_sub(13))),
            Key::Keypad(Keypad::Digit(d)) => U(57399 + u32::from(d)),
            Key::Keypad(Keypad::Decimal) => U(57409),
            Key::Keypad(Keypad::Divide) => U(57410),
            Key::Keypad(Keypad::Multiply) => U(57411),
            Key::Keypad(Keypad::Subtract) => U(57412),
            Key::Keypad(Keypad::Add) => U(57413),
            Key::Keypad(Keypad::Enter) => U(57414),
            Key::Keypad(Keypad::Equal) => U(57415),
            Key::LeftShift => U(57441),
            Key::LeftControl => U(57442),
            Key::LeftAlt => U(57443),
            Key::LeftSuper => U(57444),
            Key::RightShift => U(57447),
            Key::RightControl => U(57448),
            Key::RightAlt => U(57449),
            Key::RightSuper => U(57450),
        }
    }
}

/// What Control makes of a key that types this, as the kitty protocol's
/// table has it; keys not in the table are left as they are.
fn control(c: char) -> char {
    let code = match c {
        ' ' | '2' | '@' => 0,
        'a'..='z' => c as u8 - b'a' + 1,
        '3' | '[' => 27,
        '4' | '\\' => 28,
        '5' | ']' => 29,
        '6' | '^' | '~' => 30,
        '7' | '/' | '_' => 31,
        '8' | '?' => 127,
        _ => return c,
    };
    char::from(code)
}

/// Whether the legacy encodings have room for this key with Alt or Control:
/// space and the printable ASCII characters but the capital letters.
fn legacy(c: char) -> bool {
    c == ' ' || c.is_ascii_graphic() && !c.is_ascii_uppercase()
}

impl Modes {
    /// The bytes a key sends: as the kitty keyboard protocol's flags ask,
    /// or as xterm sends it when no flag is set.
    pub fn key(&self, event: &KeyEvent) -> Vec<u8> {
        let flags = self.keyboard;
        let (disambiguate, events, alternates, all, embed) =
            (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0, flags & 8 != 0, flags & 16 != 0);
        let release = event.action == KeyAction::Release;
        if release && !events || event.key.modifies() && !all {
            return Vec::new();
        }
        // Text that is a control character is the key's, not text.
        let text = if release || event.text.starts_with(char::is_control) { "" } else { event.text };
        if !all && !release && !text.is_empty() {
            return text.as_bytes().to_vec();
        }
        let key = if disambiguate || all { event.key } else { event.key.folded() };
        let held = event.modifiers.held();
        let c0 = match key {
            Key::Enter => Some(b'\r'),
            Key::Tab => Some(b'\t'),
            Key::Backspace => Some(0x7f),
            _ => None,
        };
        // Enter, Tab and Backspace alone stay what they always were, so that
        // `reset` can be typed after a program left a flag set; they are let
        // go of silently.
        if let Some(byte) = c0.filter(|_| !all) {
            if release {
                return Vec::new();
            }
            if held == 0 {
                return vec![byte];
            }
        }
        let action = match event.action {
            KeyAction::Repeat if events => 2,
            KeyAction::Release => 3,
            _ => 1,
        };
        if let Key::Char(c) = key {
            let shifted = event.shifted.filter(|&s| alternates && held & Modifiers::SHIFT.0 != 0 && s != c && s >= ' ');
            let base = event.base.filter(|&b| alternates && b != c);
            // A press with nothing more to report goes out as xterm sends it,
            // with modifyOtherKeys if the program asked for it.
            if !disambiguate && !all && action == 1 && shifted.is_none() && base.is_none() {
                let typed = if held & Modifiers::SHIFT.0 != 0 { event.shifted.unwrap_or(c) } else { c };
                return self.modified(typed, held).unwrap_or_else(|| legacy_text(c, event));
            }
            if held == 0 && action == 1 && shifted.is_none() && base.is_none() && !(all && embed && !text.is_empty()) {
                return if all { format!("\x1b[{}u", u32::from(c)).into_bytes() } else { c.to_string().into_bytes() };
            }
            // Locks are reported with a key that types text only to a
            // program that asked for every key.
            let modifiers = if all { event.modifiers.0 } else { held };
            return csi(Form::U(u32::from(c)), (shifted, base), modifiers, action, if all && embed { text } else { "" });
        }
        if !disambiguate && !events && !all {
            let code = match key {
                Key::Enter => Some('\r'),
                Key::Tab => Some('\t'),
                Key::Escape => Some('\x1b'),
                // Control and Backspace stays a backspace, as in xterm.
                Key::Backspace if held != Modifiers::CONTROL.0 => Some('\x7f'),
                _ => None,
            };
            return code.and_then(|code| self.modified(code, held)).unwrap_or_else(|| self.legacy_function(key, held));
        }
        csi(key.form(), (None, None), event.modifiers.0, action, if all && embed { text } else { "" })
    }

    /// A key with modifiers as modifyOtherKeys at 2 writes it, as xterm and
    /// Ghostty do: `CSI 27 ; modifiers ; code ~`, for what it types or for
    /// Enter, Tab, Escape and Backspace; none at any other level, for a key
    /// alone, for one Shift alone leaves as it is, and for Command, whose
    /// keys are the App's.
    fn modified(&self, code: char, held: u8) -> Option<Vec<u8>> {
        let (shift, other) = (held & Modifiers::SHIFT.0 != 0, held & !Modifiers::SHIFT.0);
        if self.modify_other_keys != 2 || held == 0 || held & Modifiers::SUPER.0 != 0 {
            return None;
        }
        let modify = ('\u{40}'..='\u{7f}').contains(&code) || other != 0 || shift && code == ' ' || code < ' ';
        modify.then(|| format!("\x1b[27;{};{}~", held + 1, u32::from(code)).into_bytes())
    }

    /// A key that types nothing, as xterm writes it: modifiers as a
    /// parameter, but Alt as a prefix to the keys that were control
    /// characters already.
    fn legacy_function(&self, key: Key, held: u8) -> Vec<u8> {
        let alt = held & Modifiers::ALT.0 != 0;
        let prefixed = |bytes: &[u8]| [if alt { &b"\x1b"[..] } else { b"" }, bytes].concat();
        let (shift, ctrl) = (held & Modifiers::SHIFT.0 != 0, held & Modifiers::CONTROL.0 != 0);
        if held & !(Modifiers::SHIFT.0 | Modifiers::ALT.0 | Modifiers::CONTROL.0) != 0 && matches!(key, Key::Enter | Key::Tab | Key::Backspace | Key::Escape) {
            // Command keys are the App's.
            return Vec::new();
        }
        match key {
            Key::Enter => return prefixed(b"\r"),
            Key::Escape => return prefixed(b"\x1b"),
            Key::Backspace => return prefixed(if ctrl { b"\x08" } else { b"\x7f" }),
            Key::Tab => return prefixed(if shift { b"\x1b[Z" } else { b"\t" }),
            _ => {}
        }
        let m = held & (Modifiers::SHIFT.0 | Modifiers::ALT.0 | Modifiers::CONTROL.0 | Modifiers::SUPER.0);
        match key.form() {
            Form::Letter(letter) if m == 0 => {
                let ss3 = matches!(key, Key::F(_)) || self.app_cursor_keys;
                vec![0x1b, if ss3 { b'O' } else { b'[' }, letter]
            }
            Form::Letter(letter) => format!("\x1b[1;{}{}", m + 1, char::from(letter)).into_bytes(),
            Form::Tilde(13) if m == 0 => b"\x1bOR".to_vec(),
            Form::Tilde(n) if m == 0 => format!("\x1b[{n}~").into_bytes(),
            Form::Tilde(n) => format!("\x1b[{n};{}~", m + 1).into_bytes(),
            Form::U(57363) if m == 0 => b"\x1b[29~".to_vec(),
            Form::U(57363) => format!("\x1b[29;{}~", m + 1).into_bytes(),
            form => csi(form, (None, None), m, 1, ""),
        }
    }
}

/// A key that types text, with no flag set: Shift picks what it types, Alt
/// is a prefix, Control the key's control character. Keys of other layouts
/// are taken for the key in their place on a US keyboard, so that Control
/// and C still interrupt on a Russian one. What the legacy encodings cannot
/// say goes out as kitty writes it; Command keys are the App's.
fn legacy_text(c: char, event: &KeyEvent) -> Vec<u8> {
    let (shift, alt, ctrl) = (Modifiers::SHIFT.0, Modifiers::ALT.0, Modifiers::CONTROL.0);
    let original = event.modifiers.held();
    if original & !(shift | alt | ctrl) != 0 {
        return Vec::new();
    }
    let as_kitty = || csi(Form::U(u32::from(c)), (None, None), original, 1, "");
    let mut key = c;
    if !legacy(c) && original & (alt | ctrl) != 0 {
        match event.base.filter(|&b| legacy(b) && matches!(original, 2 | 4 | 6)) {
            Some(base) => key = base,
            None => return as_kitty(),
        }
    }
    // Shift picks what the key types; but Control and a letter are kitty's
    // to write, as Control alone makes the same of both cases.
    let mut held = original;
    if let Some(shifted) = event.shifted.filter(|_| held & shift != 0 && !(held & ctrl != 0 && key.is_ascii_lowercase())) {
        (key, held) = (shifted, held & !shift);
    }
    let mut out = String::new();
    match held {
        0 => out.push(key),
        2 => out.extend(['\x1b', key]),
        4 => out.push(control(key)),
        6 => out.extend(['\x1b', control(key)]),
        _ => return as_kitty(),
    }
    out.into_bytes()
}

/// `CSI number[:shifted[:base]][;modifiers[:action]][;text]` and the form's
/// final byte, leaving out what says nothing: the modifiers and the action
/// when they are none and a press, and the 1 of a letter form with nothing
/// after it.
fn csi(form: Form, (shifted, base): (Option<char>, Option<char>), modifiers: u8, action: u8, text: &str) -> Vec<u8> {
    let (number, last) = match form {
        Form::U(n) => (n, 'u'),
        Form::Tilde(n) => (n, '~'),
        Form::Letter(letter) => (1, char::from(letter)),
    };
    let text: Vec<String> = text.chars().filter(|c| !c.is_control()).map(|c| u32::from(c).to_string()).collect();
    let mut out = format!("\x1b[{number}");
    match (shifted, base) {
        (Some(s), Some(b)) => out.push_str(&format!(":{}:{}", u32::from(s), u32::from(b))),
        (Some(s), None) => out.push_str(&format!(":{}", u32::from(s))),
        (None, Some(b)) => out.push_str(&format!("::{}", u32::from(b))),
        (None, None) => {}
    }
    if modifiers != 0 || action != 1 {
        out.push_str(&format!(";{}", u32::from(modifiers) + 1));
        if action != 1 {
            out.push_str(&format!(":{action}"));
        }
    } else if !text.is_empty() {
        out.push(';');
    }
    if !text.is_empty() {
        out.push(';');
        out.push_str(&text.join(":"));
    }
    if last != 'u' && last != '~' && out == "\x1b[1" {
        out.truncate(2);
    }
    out.push(last);
    out.into_bytes()
}
