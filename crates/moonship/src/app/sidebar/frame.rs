//! Where Moonship's strip is the window's top (Linux, 0.31): the primary
//! menu's button at the window's top left, where the Mac has its traffic
//! lights, and the window's own buttons at the end of the strip, or in the
//! right panel's head while the panel is open; on the side, in the order and
//! as many as the desktop asks (GTK's `gtk-decoration-layout`).
use super::*;

/// One of the window's own buttons. Only Linux makes them: the Mac's are
/// its own.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Minimize,
    Maximize,
    Close,
}

/// The window's own buttons as the desktop asks for them, and whether the
/// window is maximized, which turns maximize into restore.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frame {
    pub start: Vec<Control>,
    pub end: Vec<Control>,
    pub maximized: bool,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
impl Frame {
    /// From GTK's layout: the buttons before the colon at the left, those
    /// after it at the right; with no colon, all of them at the left, as
    /// GTK reads it. Words it does not know (menu, icon, appmenu, spacer)
    /// and a button named twice are left out.
    pub fn from_layout(layout: &str, maximized: bool) -> Frame {
        let (start, end) = layout.split_once(':').unwrap_or((layout, ""));
        let mut seen = Vec::new();
        let mut side = |words: &str| {
            let mut found = Vec::new();
            for word in words.split(',') {
                let control = match word.trim() {
                    "minimize" => Control::Minimize,
                    "maximize" => Control::Maximize,
                    "close" => Control::Close,
                    _ => continue,
                };
                if !seen.contains(&control) {
                    seen.push(control);
                    found.push(control);
                }
            }
            found
        };
        let start = side(start);
        let end = side(end);
        Frame { start, end, maximized }
    }
}

/// A window button's size, its corner and the room between two, in points;
/// the primary menu's button; the icon's box.
const WIDE: f64 = 32.0;
const TALL: f64 = 26.0;
const CORNER: f64 = 7.0;
const BETWEEN: f64 = 2.0;
const MENU: f64 = 28.0;
const ICON: f64 = 11.0;
/// From the window's left to the menu's button, and after it.
const LEFT: f64 = 8.0;
const AFTER: f64 = 6.0;
/// From the window's right edge to the last button.
const RIGHT: f64 = 6.0;
/// Close under the pointer.
const RED: [u8; 3] = [0xe5, 0x48, 0x4d];

impl Bar {
    /// The room the window's own parts take at its left, in points: the
    /// menu's button and the buttons the desktop puts there.
    pub(super) fn frame_lights(&self) -> Option<f64> {
        let frame = self.frame.as_ref()?;
        let shown = if self.full_screen { 0 } else { frame.start.len() };
        let buttons = if shown == 0 { 0. } else { shown as f64 * (WIDE + BETWEEN) + AFTER - BETWEEN };
        Some(LEFT + buttons + MENU + AFTER)
    }

    /// The room the buttons at the window's right take off the strip, in
    /// pixels: none while the panel's head holds them.
    pub(super) fn frame_end_room(&self) -> i32 {
        match &self.frame {
            Some(frame) if !self.full_screen && !frame.end.is_empty() && self.panel().is_none() => {
                let n = frame.end.len() as f64;
                self.px(n * WIDE + (n - 1.) * BETWEEN + RIGHT - 2.)
            }
            _ => 0,
        }
    }

    /// The menu's button and the window's own, where each is.
    pub(super) fn frame_buttons(&self) -> Vec<(Button, Rect)> {
        let Some(frame) = &self.frame else { return Vec::new() };
        let (wide, tall) = (self.px(WIDE), self.px(TALL));
        let y = self.px(size::LINE) - tall / 2;
        let mut buttons = Vec::new();
        // The buttons the desktop puts at the left come first, at the
        // window's corner, as its own title bars have them; the menu's
        // button after them.
        let mut x = self.px(LEFT);
        if !self.full_screen {
            for &control in &frame.start {
                buttons.push((Button::Window(control), Rect { x, y, width: wide, height: tall }));
                x += wide + self.px(BETWEEN);
            }
            if !frame.start.is_empty() {
                x += self.px(AFTER - BETWEEN);
            }
        }
        buttons.push((Button::MainMenu, Rect { x, y, width: self.px(MENU), height: tall }));
        if self.full_screen {
            return buttons;
        }
        let mut x = self.size.0 as i32 - self.px(RIGHT);
        for &control in frame.end.iter().rev() {
            x -= wide;
            buttons.push((Button::Window(control), Rect { x, y, width: wide, height: tall }));
            x -= self.px(BETWEEN);
        }
        buttons
    }

    /// Whether the pointer was last over one of them.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn pointing_at_frame(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| self.frame_button_at(x, y).is_some())
    }

    pub(super) fn frame_button_at(&self, x: f64, y: f64) -> Option<Button> {
        self.frame_buttons().into_iter().find(|(_, r)| r.contains(x, y)).map(|(button, _)| button)
    }

    /// The icon a window button shows: maximize turns restore while the
    /// window is maximized.
    fn control_icon(&self, control: Control) -> Icon {
        match control {
            Control::Minimize => Icon::Minimize,
            Control::Maximize if self.frame.as_ref().is_some_and(|frame| frame.maximized) => Icon::Restore,
            Control::Maximize => Icon::Maximize,
            Control::Close => Icon::Shut,
        }
    }

    /// At rest no ground; under the pointer the ground the strip's buttons
    /// have and the icon lit, close red with a white icon; pressed, a shade
    /// darker.
    pub(super) fn frame_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let dark = theme.is_dark();
        for (button, r) in self.frame_buttons() {
            let over = self.lit.get() == Some(button) || self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            let pressed = over && self.pressed.get() == Some(button);
            let mut p = Paint { marks, scale: self.scale };
            let close = button == Button::Window(Control::Close);
            if over {
                let ground = if close { tint(RED, 0xff) } else { c.tab };
                p.fill(r, CORNER, ground);
                if pressed {
                    p.fill(r, CORNER, if dark || close { [0, 0, 0, 0x2e] } else { [0, 0, 0, 0x12] });
                }
            }
            let ink = match (over, close) {
                (true, true) => [0xff; 3],
                (true, false) => c.label,
                _ => c.secondary,
            };
            let icon = match button {
                Button::Window(control) => self.control_icon(control),
                _ => Icon::Menu,
            };
            p.sized(r, icon, ICON, ink);
        }
    }

    pub(super) fn describe_frame(&self, out: &mut String) {
        use std::fmt::Write as _;
        for (button, rect) in self.frame_buttons() {
            let _ = writeln!(out, "button {} {rect}", button.name());
        }
    }
}
