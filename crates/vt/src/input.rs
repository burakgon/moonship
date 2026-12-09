//! What the user does, written as the bytes the program asked for: a
//! paste, a change of focus, the mouse.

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
