//! The row of buttons at the list's foot: Computers, Issues and Scheduled
//! Tasks where their pages exist, the bell with what is unread, Settings.
//! The bar at the window's bottom has the same row where it stands.
use super::super::card::{Paint, tint};
use super::super::glyphs::Style;
use super::super::icons::Icon;
use super::super::menus::Command;
use super::super::renderer::Align;
use super::Rect;
use super::super::theme::Theme;

/// The command of the Issues page: its button stands at the list's foot
/// while it has one. It opens the page, or closes it where it is open.
pub fn issues_command() -> Option<Command> {
    Some(Command::Issues)
}

/// The command of the Scheduled Tasks page, as the Issues page's.
pub fn tasks_command() -> Option<Command> {
    Some(Command::ScheduledTasks)
}

/// The pages whose buttons stand: Issues, Scheduled Tasks.
pub fn pages() -> (bool, bool) {
    (issues_command().is_some(), tasks_command().is_some())
}

/// A button of the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Computers,
    Issues,
    Tasks,
    Bell,
    Settings,
}

impl Button {
    pub fn icon(self) -> Icon {
        match self {
            Button::Computers => Icon::Computers,
            Button::Issues => Icon::Issue,
            Button::Tasks => Icon::Clock,
            Button::Bell => Icon::Bell,
            Button::Settings => Icon::Settings,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Button::Computers => "computers",
            Button::Issues => "issues",
            Button::Tasks => "tasks",
            Button::Bell => "bell",
            Button::Settings => "settings",
        }
    }

    /// What its tooltip says.
    pub fn tip(self, unread: u32) -> String {
        let key = |mac: &str, linux: &str| if cfg!(target_os = "linux") { linux.to_owned() } else { mac.to_owned() };
        match self {
            Button::Computers => "Connect computers and phones".into(),
            // With the key a person gave each, where they gave one.
            Button::Issues => super::super::shortcuts::hint("Issues", Command::Issues),
            Button::Tasks => super::super::shortcuts::hint("Scheduled Tasks", Command::ScheduledTasks),
            Button::Bell if unread == 1 => format!("Notifications · 1 unread ({})", key("⌘⇧I", "Ctrl+Alt+Shift+I")),
            Button::Bell if unread > 0 => format!("Notifications · {unread} unread ({})", key("⌘⇧I", "Ctrl+Alt+Shift+I")),
            Button::Bell => format!("Notifications ({})", key("⌘⇧I", "Ctrl+Alt+Shift+I")),
            Button::Settings => format!("Settings ({})", key("⌘,", "Ctrl+,")),
        }
    }
}

/// The buttons of the row, each a square from `first` on, `gap` apart;
/// Settings at `settings` where given, else after the others.
pub fn lay_out(first: Rect, gap: i32, settings: Option<Rect>) -> Vec<(Rect, Button)> {
    let (issues, tasks) = pages();
    let mut row = Vec::new();
    let mut r = first;
    let mut next = |button| {
        row.push((r, button));
        r = Rect { x: r.x + r.width + gap, ..r };
    };
    next(Button::Computers);
    if issues {
        next(Button::Issues);
    }
    if tasks {
        next(Button::Tasks);
    }
    next(Button::Bell);
    match settings {
        Some(at) => row.push((at, Button::Settings)),
        None => next(Button::Settings),
    }
    row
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
