//! The card that asks before a Terminal is closed: when closing it would
//! end the work of a program in it, or leave Helpers it opened behind.

use std::borrow::Cow;

use super::card;
use super::glyphs::Style;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;

/// Sizes, in points.
mod size {
    pub const WIDTH: f64 = 360.0;
    pub const PAD: f64 = 20.0;
    /// The title's band, and its baseline.
    pub const TITLE: f64 = 44.0;
    pub const TITLE_BASE: f64 = 28.0;
    /// A line of text, and its baseline.
    pub const LINE: f64 = 22.0;
    pub const LINE_BASE: f64 = 15.0;
    /// The Helpers' box, its corners, and the gap after it.
    pub const BOX: f64 = 16.0;
    pub const BOX_RADIUS: f64 = 4.0;
    pub const BOX_GAP: f64 = 8.0;
    /// The buttons: the gap above them, their size, corners and text's
    /// baseline, and the gap between them.
    pub const BUTTONS_GAP: f64 = 16.0;
    pub const BUTTON: (f64, f64) = (88.0, 28.0);
    pub const BUTTON_RADIUS: f64 = 7.0;
    pub const BUTTON_BASE: f64 = 18.5;
    pub const BUTTON_GAP: f64 = 10.0;
}

/// What a control on the card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseControl {
    Cancel,
    Close,
    /// Whether the Helpers close too.
    Helpers,
}

/// The card, asking whether to close a Terminal, or all those of a tab.
pub struct CloseCard {
    pub ids: Vec<u32>,
    title: String,
    /// What it says of the programs whose work closing ends, if any.
    running: Option<String>,
    /// Which Helpers the user saw counted, and whether they close too.
    pub helpers: Vec<u32>,
    pub with_helpers: bool,
    browser: bool,
    helper_browser: bool,
    pub unsent: Option<&'static str>,
    scale: f64,
    card: Rect,
    controls: Vec<(CloseControl, Rect)>,
}

/// What closing ends: the programs by their names, each named once.
fn ends(running: &[String]) -> Option<String> {
    let mut names = Vec::<&str>::new();
    for name in running {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    let (last, rest) = names.split_last()?;
    let process = if running.len() == 1 { "process" } else { "processes" };
    Some(if names.contains(&"") {
        format!("Closing ends the {process} running there.")
    } else if rest.is_empty() {
        format!("Closing ends the running {last} {process}.")
    } else {
        format!("Closing ends the running {} and {last} {process}.", rest.join(", "))
    })
}

impl CloseCard {
    /// Asks about Terminals, called `title`, with the names of the programs
    /// that run there; one nobody knows has none. As decided, their Helpers
    /// close with them unless the user says otherwise.
    pub fn new(ids: Vec<u32>, title: String, running: &[String], helpers: Vec<u32>, browser: bool, helper_browser: bool) -> CloseCard {
        CloseCard { ids, title, running: ends(running), browser, helper_browser, unsent: None, with_helpers: !helpers.is_empty(), helpers, scale: 1.0, card: Rect::default(), controls: Vec::new() }
    }

    /// Lays the card out in the middle of a window `size` pixels, `scale`
    /// to a point.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64) {
        let px = |points: f64| (points * scale).round() as i32;
        self.scale = scale;
        let (width, height) = (size.0 as i32, size.1 as i32);
        let card_width = px(size::WIDTH).min(width - 2 * px(size::PAD)).max(0);
        let messages = i32::from(self.running.is_some()) + i32::from(self.browser || self.helper_browser) + i32::from(self.unsent.is_some());
        let lines = messages + i32::from(!self.helpers.is_empty());
        let card_height = px(size::TITLE) + px(size::LINE) * lines + px(size::BUTTONS_GAP) + px(size::BUTTON.1) + px(size::PAD);
        self.card = Rect { x: (width - card_width) / 2, y: ((height - card_height) / 2).max(0), width: card_width, height: card_height };
        let left = self.card.x + px(size::PAD);
        let mut y = self.card.y + px(size::TITLE) + px(size::LINE) * messages;
        self.controls.clear();
        if !self.helpers.is_empty() {
            self.controls.push((CloseControl::Helpers, Rect { x: left, y, width: card_width - 2 * px(size::PAD), height: px(size::LINE) }));
            y += px(size::LINE);
        }
        y += px(size::BUTTONS_GAP);
        let gap = px(size::BUTTON_GAP);
        let button = px(size::BUTTON.0).min(((card_width - 2 * px(size::PAD) - gap) / 2).max(0));
        let right = self.card.x + card_width - px(size::PAD);
        self.controls.push((CloseControl::Close, Rect { x: right - button, y, width: button, height: px(size::BUTTON.1) }));
        self.controls.push((CloseControl::Cancel, Rect { x: right - 2 * button - gap, y, width: button, height: px(size::BUTTON.1) }));
    }

    /// The control at a pixel of the window, if there is one.
    pub fn control_at(&self, x: f64, y: f64) -> Option<CloseControl> {
        self.controls.iter().find(|(_, place)| place.contains(x, y)).map(|&(control, _)| control)
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.card.contains(x, y)
    }

    /// Where the card is, a line each: the card, then its controls, the
    /// Helpers' box saying whether they close too.
    pub fn describe(&self) -> String {
        let mut text = format!("close card {}\n", self.card);
        if self.unsent.is_some() {
            text += &format!("close unsent {}\n", self.card);
        }
        for (control, place) in &self.controls {
            let name = match control {
                CloseControl::Cancel => "cancel",
                CloseControl::Close => "confirm",
                CloseControl::Helpers if self.with_helpers => "helpers-on",
                CloseControl::Helpers => "helpers-off",
            };
            text += &format!("close {name} {place}\n");
        }
        text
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
        marks.push(label(Cow::Owned(format!("Close “{}”?", self.title)), Style::Heading, left, self.card.y + px(size::TITLE_BASE), width, Align::Start, chrome.label));
        if let Some(running) = &self.running {
            let y = self.card.y + px(size::TITLE) + px(size::LINE_BASE);
            marks.push(label(Cow::Borrowed(running), Style::Entry, left, y, width, Align::Start, chrome.secondary));
        }
        if self.browser || self.helper_browser {
            let message = if self.browser {
                "Its browser tabs will close, even if moved."
            } else {
                "Closing Helpers also closes their browser tabs."
            };
            let y = self.card.y + px(size::TITLE) + px(size::LINE) * i32::from(self.running.is_some()) + px(size::LINE_BASE);
            marks.push(label(Cow::Borrowed(message), Style::Entry, left, y, width, Align::Start, chrome.secondary));
        }
        if let Some(message) = self.unsent {
            let prior = i32::from(self.running.is_some()) + i32::from(self.browser || self.helper_browser);
            let y = self.card.y + px(size::TITLE) + prior * px(size::LINE) + px(size::LINE_BASE);
            let message = if width < px(240.) { "Unsent reply at risk" } else { message };
            marks.push(label(Cow::Borrowed(message), Style::Entry, left, y, width, Align::Start, theme.status_label("error")));
        }
        for &(control, place) in &self.controls {
            match control {
                CloseControl::Helpers => {
                    let side = px(size::BOX);
                    let shape = Rect { x: place.x, y: place.y + (place.height - side) / 2, width: side, height: side };
                    if self.with_helpers {
                        marks.push(card::filled(shape, size::BOX_RADIUS, scale, blue));
                        marks.push(label(Cow::Borrowed("✓"), Style::Entry, shape.x, place.y + px(size::LINE_BASE), side, Align::Center, white));
                    } else {
                        marks.push(card::filled(shape, size::BOX_RADIUS, scale, chrome.rule));
                    }
                    let text = if self.helpers.len() == 1 { Cow::Borrowed("Close its Helper too") } else { Cow::Owned(format!("Close its {} Helpers too", self.helpers.len())) };
                    let x = place.x + side + px(size::BOX_GAP);
                    marks.push(label(text, Style::Entry, x, place.y + px(size::LINE_BASE), place.x + place.width - x, Align::Start, chrome.label));
                }
                CloseControl::Close => {
                    marks.push(card::filled(place, size::BUTTON_RADIUS, scale, blue));
                    marks.push(label(Cow::Borrowed("Close"), Style::Entry, place.x, place.y + px(size::BUTTON_BASE), place.width, Align::Center, white));
                }
                CloseControl::Cancel => {
                    marks.push(card::filled(place, size::BUTTON_RADIUS, scale, chrome.rule));
                    marks.push(label(Cow::Borrowed("Cancel"), Style::Entry, place.x, place.y + px(size::BUTTON_BASE), place.width, Align::Center, chrome.label));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_tells_what_it_ends_naming_each_program_once() {
        let says = |names: &[&str]| ends(&names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>());
        assert_eq!(says(&[]), None);
        for (names, told) in [
            (&["cat"][..], "Closing ends the running cat process."),
            (&["cat", "cat"], "Closing ends the running cat processes."),
            (&["cat", "vim"], "Closing ends the running cat and vim processes."),
            (&["cat", "vim", "cat", "zsh"], "Closing ends the running cat, vim and zsh processes."),
            (&[""], "Closing ends the process running there."),
            (&["cat", ""], "Closing ends the processes running there."),
        ] {
            assert_eq!(says(names).as_deref(), Some(told));
        }
    }
}
