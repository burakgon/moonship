//! The bell in the list's head, with what is unread (0.30: the foot's row
//! of icons went; its pages are named rows under the list).
use super::super::card::{Paint, tint};
use super::super::glyphs::Style;
use super::super::icons::Icon;
use super::super::menus::Command;
use super::super::renderer::Align;
use super::Rect;
use super::super::theme::Theme;

/// A button of the head that has a count: the bell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Bell,
}

impl Button {
    pub fn icon(self) -> Icon {
        Icon::Bell
    }

    /// What its tooltip says, with the key the key map gives it.
    pub fn tip(self, unread: u32) -> String {
        let words = match unread {
            0 => "Notifications".to_owned(),
            1 => "Notifications · 1 unread".to_owned(),
            n => format!("Notifications · {n} unread"),
        };
        super::super::shortcuts::hint(&words, Command::Notifications)
    }
}

/// Draws a button: the bell with how many are unread in a dot at its
/// corner.
pub fn draw(p: &mut Paint<'_, '_>, r: Rect, button: Button, over: bool, unread: u32, theme: &Theme) {
    let c = &theme.chrome;
    // The window's hover, as on every icon button.
    if over {
        p.fill(r, super::super::theme::scale::CONTROL, theme.over());
    }
    let ink = if over { c.label } else { c.secondary };
    p.icon(r, button.icon(), ink);
    if button == Button::Bell && unread > 0 {
        let words = if unread > 99 { "99+".to_owned() } else { unread.to_string() };
        let high = p.px(14.);
        let wide = ((Style::Count.wide(&words) * p.scale).ceil() as i32 + p.px(7.)).max(high);
        let dot = Rect { x: r.x + r.width / 2 + p.px(1.), y: r.y + p.px(1.), width: wide, height: high };
        // A ring of the window's ground keeps it apart from the bell.
        let ring = p.px(1.5).max(1);
        p.fill(Rect { x: dot.x - ring, y: dot.y - ring, width: dot.width + 2 * ring, height: dot.height + 2 * ring }, 8.5, tint(c.window, 0xff));
        p.fill(dot, 7., tint(theme.accent(), 0xff));
        p.text(dot, &words, Style::Count, Align::Center, [0xff, 0xff, 0xff]);
    }
}
