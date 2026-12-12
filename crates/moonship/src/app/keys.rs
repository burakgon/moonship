//! Keys from the window, named as the engine names them: which key it is,
//! what it types, and what goes with it.

use desktop::window::{self, KeyKind, modifiers};
use vt::{Key, KeyAction, KeyEvent, Keypad, Modes, Modifiers};

/// The keys whose press was sent: a release is sent only if its press was,
/// and as its press was, though the layout changed while it was down.
#[derive(Default)]
pub struct Keyboard {
    pressed: Vec<Pressed>,
}

#[derive(Clone, Copy)]
struct Pressed {
    code: u16,
    key: Key,
    shifted: Option<char>,
    base: Option<char>,
}

/// What a Mac's own keys for moving in a line send, as Ghostty sends them
/// by default whatever the program asked for: ⌘← and ⌘→ go to the
/// line's start and end (Control-A, Control-E), ⌘⌫ erases it (Control-U),
/// ⌥← and ⌥→ go a word back and on (Escape and B, Escape and F), as shells
/// and readline take them. ⌘⌦ erases the rest of the line (Control-K) and
/// ⌥⌦ the word ahead (Escape and D), as text on a Mac does.
fn in_line(event: &window::Key) -> Option<&'static [u8]> {
    const LEFT: u16 = 0x7b;
    const RIGHT: u16 = 0x7c;
    const DELETE: u16 = 0x33;
    const FORWARD_DELETE: u16 = 0x75;
    let held = event.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
    match (held, event.code) {
        (modifiers::COMMAND, LEFT) => Some(b"\x01"),
        (modifiers::COMMAND, RIGHT) => Some(b"\x05"),
        (modifiers::COMMAND, DELETE) => Some(b"\x15"),
        (modifiers::COMMAND, FORWARD_DELETE) => Some(b"\x0b"),
        (modifiers::OPTION, LEFT) => Some(b"\x1bb"),
        (modifiers::OPTION, RIGHT) => Some(b"\x1bf"),
        (modifiers::OPTION, FORWARD_DELETE) => Some(b"\x1bd"),
        _ => None,
    }
}

impl Keyboard {
    /// The bytes a key from the window sends, as the program asked.
    pub fn bytes(&mut self, event: &window::Key, modes: &Modes) -> Vec<u8> {
        let held = held(event.modifiers);
        match event.kind {
            Some(KeyKind::Down) => {
                // What an input method made of the key goes as text.
                if event.composing {
                    return event.text.as_bytes().to_vec();
                }
                // A Mac's own keys for moving in a line, whatever the program
                // asked for; their release is none.
                if let Some(bytes) = in_line(event) {
                    return bytes.to_vec();
                }
                let Some(pressed) = name(event) else { return Vec::new() };
                // Keys pressed with Control or Command are shortcuts: what
                // they type is not text.
                let shortcut = event.modifiers & (modifiers::CONTROL | modifiers::COMMAND) != 0;
                let text = if shortcut { "" } else { event.text.as_str() };
                let action = if event.repeat { KeyAction::Repeat } else { KeyAction::Press };
                let bytes = modes.key(&KeyEvent { key: pressed.key, action, modifiers: held, shifted: pressed.shifted, base: pressed.base, text });
                self.down(pressed, &bytes);
                bytes
            }
            Some(KeyKind::Up) => match self.up(event.code) {
                Some(p) => modes.key(&KeyEvent { key: p.key, action: KeyAction::Release, modifiers: held, shifted: p.shifted, base: p.base, text: "" }),
                None => Vec::new(),
            },
            Some(KeyKind::Modifiers) => {
                let Some((key, flag, side)) = modifier(event.code) else { return Vec::new() };
                // Down if its flag is, and its own side's, for one of a pair.
                if event.modifiers & flag != 0 && (side == 0 || event.modifiers & side != 0) {
                    let pressed = Pressed { code: event.code, key, shifted: None, base: None };
                    let bytes = modes.key(&KeyEvent { key, action: KeyAction::Press, modifiers: held, shifted: None, base: None, text: "" });
                    self.down(pressed, &bytes);
                    bytes
                } else if self.up(event.code).is_some() {
                    modes.key(&KeyEvent { key, action: KeyAction::Release, modifiers: held, shifted: None, base: None, text: "" })
                } else {
                    Vec::new()
                }
            }
            None => Vec::new(),
        }
    }

    fn down(&mut self, pressed: Pressed, bytes: &[u8]) {
        self.pressed.retain(|p| p.code != pressed.code);
        if !bytes.is_empty() {
            self.pressed.push(pressed);
        }
    }

    fn up(&mut self, code: u16) -> Option<Pressed> {
        let at = self.pressed.iter().position(|p| p.code == code)?;
        Some(self.pressed.swap_remove(at))
    }
}

/// The modifiers of an AppKit event, as the engine numbers them.
pub fn held(flags: usize) -> Modifiers {
    let mut held = Modifiers::NONE;
    for (flag, modifier) in [
        (modifiers::SHIFT, Modifiers::SHIFT),
        (modifiers::OPTION, Modifiers::ALT),
        (modifiers::CONTROL, Modifiers::CONTROL),
        (modifiers::COMMAND, Modifiers::SUPER),
        (modifiers::CAPS_LOCK, Modifiers::CAPS_LOCK),
    ] {
        if flags & flag != 0 {
            held = held | modifier;
        }
    }
    held
}

/// The key a key code is, with what it types with Shift and the key in its
/// place on a U.S. keyboard; `None` for keys the engine has no name for.
fn name(event: &window::Key) -> Option<Pressed> {
    let code = event.code;
    if let Some(key) = named(code) {
        return Some(Pressed { code, key, shifted: None, base: None });
    }
    let us = us(code);
    // What it types with no modifier, but a dead key types nothing.
    let typed = text(&event.base).or(us)?;
    let shifted = text(&event.shifted).filter(|&c| c != typed);
    Some(Pressed { code, key: Key::Char(typed), shifted, base: us.filter(|&c| c != typed) })
}

/// What a key types, unless it types nothing or a control character.
fn text(text: &str) -> Option<char> {
    text.chars().next().filter(|c| !c.is_control())
}

/// Keys that type nothing, by their virtual key codes (`kVK_…`).
fn named(code: u16) -> Option<Key> {
    Some(match code {
        0x24 => Key::Enter,
        0x30 => Key::Tab,
        0x33 => Key::Backspace,
        0x75 => Key::Delete,
        0x35 => Key::Escape,
        // Help, where PC keyboards have Insert.
        0x72 => Key::Insert,
        0x73 => Key::Home,
        0x77 => Key::End,
        0x74 => Key::PageUp,
        0x79 => Key::PageDown,
        0x7b => Key::Left,
        0x7c => Key::Right,
        0x7d => Key::Down,
        0x7e => Key::Up,
        0x6e => Key::Menu,
        // Clear, where PC keyboards have Num Lock.
        0x47 => Key::NumLock,
        0x4c => Key::Keypad(Keypad::Enter),
        0x41 => Key::Keypad(Keypad::Decimal),
        0x43 => Key::Keypad(Keypad::Multiply),
        0x45 => Key::Keypad(Keypad::Add),
        0x4b => Key::Keypad(Keypad::Divide),
        0x4e => Key::Keypad(Keypad::Subtract),
        0x51 => Key::Keypad(Keypad::Equal),
        0x52..=0x59 => Key::Keypad(Keypad::Digit((code - 0x52) as u8)),
        0x5b => Key::Keypad(Keypad::Digit(8)),
        0x5c => Key::Keypad(Keypad::Digit(9)),
        _ => {
            let f = [0x7a, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6d, 0x67, 0x6f, 0x69, 0x6b, 0x71, 0x6a, 0x40, 0x4f, 0x50, 0x5a];
            return f.iter().position(|&c| c == code).map(|n| Key::F(n as u8 + 1));
        }
    })
}

/// A modifier key, its flag, and the flag of its side for those that come
/// in pairs.
fn modifier(code: u16) -> Option<(Key, usize, usize)> {
    use modifiers::*;
    Some(match code {
        0x38 => (Key::LeftShift, SHIFT, LEFT_SHIFT),
        0x3c => (Key::RightShift, SHIFT, RIGHT_SHIFT),
        0x3b => (Key::LeftControl, CONTROL, LEFT_CONTROL),
        0x3e => (Key::RightControl, CONTROL, RIGHT_CONTROL),
        0x3a => (Key::LeftAlt, OPTION, LEFT_OPTION),
        0x3d => (Key::RightAlt, OPTION, RIGHT_OPTION),
        0x37 => (Key::LeftSuper, COMMAND, LEFT_COMMAND),
        0x36 => (Key::RightSuper, COMMAND, RIGHT_COMMAND),
        0x39 => (Key::CapsLock, CAPS_LOCK, 0),
        _ => return None,
    })
}

/// What a key types with no modifier on a U.S. keyboard, by its virtual
/// key code (`kVK_ANSI_…`).
fn us(code: u16) -> Option<char> {
    const KEYS: &[u8; 51] = b"asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.\0 `";
    KEYS.get(usize::from(code)).filter(|&&b| b != 0).map(|&b| char::from(b))
}
