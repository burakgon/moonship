//! The card that asks, once, whether to add Moonship's hook to Claude
//! Code's settings: showing the file it would change and the command it
//! would add there, as `moonship hooks install` writes them.

use std::borrow::Cow;

use super::card;
use super::glyphs::Style;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;

/// Sizes, in points.
mod size {
    pub const WIDTH: f64 = 440.0;
    pub const PAD: f64 = 20.0;
    /// The title's band, and its baseline.
    pub const TITLE: f64 = 44.0;
    pub const TITLE_BASE: f64 = 28.0;
    /// A line of text, and its baseline.
    pub const LINE: f64 = 20.0;
    pub const LINE_BASE: f64 = 14.0;
    /// The box that shows the file and the command: the gap around it, the
    /// room inside it, its corners, and its lines and their baseline.
    pub const BOX_GAP: f64 = 10.0;
    pub const BOX_PAD: f64 = 8.0;
    pub const BOX_RADIUS: f64 = 6.0;
    pub const CODE: f64 = 18.0;
    pub const CODE_BASE: f64 = 13.0;
    /// The buttons: the gap above them, their size, corners and text's
    /// baseline, and the gap between them.
    pub const BUTTONS_GAP: f64 = 16.0;
    pub const BUTTON: (f64, f64) = (96.0, 28.0);
    pub const BUTTON_RADIUS: f64 = 7.0;
    pub const BUTTON_BASE: f64 = 18.5;
    pub const BUTTON_GAP: f64 = 10.0;
}

/// What a button on the card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookControl {
    Add,
    Decline,
    /// Puts the card away once it told why the hook could not be added.
    Done,
}

/// What the card says before the box, and after it; or, once the hook
/// could not be added, before the box, and why after it.
const ASKED: [&str; 2] = ["Moonship can add a hook to Claude Code's settings, so that", "each claude tells it how to resume its conversation:"];
const UNDO: &str = "To take it away later: moonship hooks remove";
const FAILED: [&str; 1] = ["Claude Code's settings are left as they were:"];

/// The card, asking whether to add the hook.
pub struct HookCard {
    /// Claude Code's settings file, and the command, as the card shows them.
    file: String,
    command: &'static str,
    /// Why the hook could not be added, once the user asked and it could
    /// not be.
    pub failed: Option<String>,
    scale: f64,
    card: Rect,
    controls: Vec<(HookControl, Rect)>,
}

impl HookCard {
    pub fn new(file: String, command: &'static str) -> HookCard {
        HookCard { file, command, failed: None, scale: 1.0, card: Rect::default(), controls: Vec::new() }
    }

    /// What the box shows, a line each: the file, then the command, broken
    /// before its redirections; only the file once the hook could not be
    /// added.
    fn code(&self) -> Vec<&str> {
        match self.command.find(" 2>") {
            _ if self.failed.is_some() => vec![&self.file],
            Some(at) => vec![&self.file, &self.command[..at], &self.command[at + 1..]],
            None => vec![&self.file, self.command],
        }
    }

    /// The lines before the box.
    fn before(&self) -> &'static [&'static str] {
        if self.failed.is_some() { &FAILED } else { &ASKED }
    }

    /// Lays the card out in the middle of a window `size` pixels, `scale`
    /// to a point.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64) {
        let px = |points: f64| (points * scale).round() as i32;
        self.scale = scale;
        let (width, height) = (size.0 as i32, size.1 as i32);
        let card_width = px(size::WIDTH).min(width - 2 * px(size::PAD)).max(0);
        let lines = self.before().len() as i32 + 1;
        let code = self.code().len() as i32;
        let body = px(size::LINE) * lines + 2 * px(size::BOX_GAP) + 2 * px(size::BOX_PAD) + px(size::CODE) * code;
        let card_height = px(size::TITLE) + body + px(size::BUTTONS_GAP) + px(size::BUTTON.1) + px(size::PAD);
        self.card = Rect { x: (width - card_width) / 2, y: ((height - card_height) / 2).max(0), width: card_width, height: card_height };
        let y = self.card.y + px(size::TITLE) + body + px(size::BUTTONS_GAP);
        let (button, gap) = (px(size::BUTTON.0), px(size::BUTTON_GAP));
        let right = self.card.x + card_width - px(size::PAD);
        let at = |n: i32| Rect { x: right - n * button - (n - 1) * gap, y, width: button, height: px(size::BUTTON.1) };
        self.controls = if self.failed.is_some() { vec![(HookControl::Done, at(1))] } else { vec![(HookControl::Add, at(1)), (HookControl::Decline, at(2))] };
    }

    /// The control at a pixel of the window, if there is one.
    pub fn control_at(&self, x: f64, y: f64) -> Option<HookControl> {
        self.controls.iter().find(|(_, place)| place.contains(x, y)).map(|&(control, _)| control)
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.card.contains(x, y)
    }

    /// Where the card is, a line each: the card, then its buttons.
    pub fn describe(&self) -> String {
        let mut text = format!("hook card {}\n", self.card);
        for (control, place) in &self.controls {
            let name = match control {
                HookControl::Add => "add",
                HookControl::Decline => "decline",
                HookControl::Done => "done",
            };
            text += &format!("hook {name} {place}\n");
        }
        text
    }

    /// What the card tells: the file, the command, and why the hook could
    /// not be added, if it could not be.
    pub fn told(&self) -> String {
        let failed = self.failed.as_ref().map(|why| format!("\nfailed {why}")).unwrap_or_default();
        format!("settings {}\ncommand {}{failed}", self.file, self.command)
    }

    /// What the card draws.
    pub fn marks<'a>(&'a self, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let scale = self.scale;
        let px = |points: f64| (points * scale).round() as i32;
        let chrome = &theme.chrome;
        let [r, g, b] = chrome.status[1];
        let (blue, white) = ([r, g, b, 0xff], [0xff; 3]);
        let label = |text: Cow<'a, str>, style: Style, x: i32, y: i32, width: i32, align: Align, color| Mark::Label { text, style, x, y, width: width.max(0) as u16, align, color };
        card::frame(self.card, scale, theme, marks);
        let (left, width) = (self.card.x + px(size::PAD), self.card.width - 2 * px(size::PAD));
        let title = if self.failed.is_some() { "The hook was not added" } else { "Bring Claude back after a restart?" };
        marks.push(label(Cow::Borrowed(title), Style::Heading, left, self.card.y + px(size::TITLE_BASE), width, Align::Start, chrome.label));
        let mut y = self.card.y + px(size::TITLE);
        for &line in self.before() {
            marks.push(label(Cow::Borrowed(line), Style::Entry, left, y + px(size::LINE_BASE), width, Align::Start, chrome.secondary));
            y += px(size::LINE);
        }
        y += px(size::BOX_GAP);
        let code = self.code();
        let shape = Rect { x: left, y, width, height: 2 * px(size::BOX_PAD) + px(size::CODE) * code.len() as i32 };
        marks.push(card::filled(shape, size::BOX_RADIUS, scale, chrome.rule));
        let inner = (left + px(size::BOX_PAD), width - 2 * px(size::BOX_PAD));
        for (i, line) in code.into_iter().enumerate() {
            let color = if i == 0 { chrome.secondary } else { chrome.label };
            let base = y + px(size::BOX_PAD) + px(size::CODE) * i as i32 + px(size::CODE_BASE);
            marks.push(label(Cow::Borrowed(line), Style::Code, inner.0, base, inner.1, Align::Start, color));
        }
        y += shape.height + px(size::BOX_GAP);
        // Why, as the settings screen tells a problem, from a capital.
        let (after, color) = match &self.failed {
            Some(why) => (Cow::Owned(why.chars().take(1).flat_map(char::to_uppercase).chain(why.chars().skip(1)).collect()), chrome.status[4]),
            None => (Cow::Borrowed(UNDO), chrome.secondary),
        };
        marks.push(label(after, Style::Note, left, y + px(size::LINE_BASE), width, Align::Start, color));
        for &(control, place) in &self.controls {
            let (text, fill, color) = match control {
                HookControl::Add => ("Add", blue, white),
                HookControl::Done => ("OK", blue, white),
                HookControl::Decline => ("Don't Add", chrome.rule, chrome.label),
            };
            marks.push(card::filled(place, size::BUTTON_RADIUS, scale, fill));
            marks.push(label(Cow::Borrowed(text), Style::Entry, place.x, place.y + px(size::BUTTON_BASE), place.width, Align::Center, color));
        }
    }
}
