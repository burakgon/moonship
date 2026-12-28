//! What one chose of the parts of a text, each by where it was written, and
//! what a press on one does: the lines of a block of code wrapped or whole,
//! Markdown given as code as it reads, a command put at the prompt of a new
//! Terminal. It counts as long as the chat stands in the window.

use super::code;
use super::drawing::{self, button};
use super::text::{Deco, Laid};
use super::view::{Talk, Want};
use crate::app::{card::Paint, icons::Icon, sidebar::Rect, theme::Theme};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How the parts of a text are seen, by where each was written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parts {
    /// The diagrams and formulas that show as their text.
    pub texts: HashSet<usize>,
    /// The blocks of code whose lines wrap, or do not, whatever is usual;
    /// and whether they stay whole where nothing was chosen.
    pub wraps: HashMap<usize, bool>,
    pub whole: bool,
    /// Markdown given as code that shows as it reads.
    pub reads: HashSet<usize>,
}

impl Parts {
    /// Whether anything in it was chosen.
    pub fn any(&self) -> bool {
        !self.texts.is_empty() || !self.wraps.is_empty() || !self.reads.is_empty()
    }
}

/// What a press on a part does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    /// Its lines wrap, or stay whole and move sideways.
    Wrap,
    Whole,
    /// It shows as it reads, or as it was written.
    Preview,
    Source,
    /// Its command goes to the prompt of a new Terminal.
    Run,
}

impl Does {
    pub fn word(self) -> &'static str {
        match self {
            Does::Wrap => "Turn Word Wrap On",
            Does::Whole => "Turn Word Wrap Off",
            Does::Preview => "Show Preview",
            Does::Source => "Show Source",
            Does::Run => "Run in Terminal",
        }
    }

    /// What the control channel calls it.
    fn name(self) -> &'static str {
        match self {
            Does::Wrap => "wrap",
            Does::Whole => "whole",
            Does::Preview => "preview",
            Does::Source => "source",
            Does::Run => "run",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Does::Wrap | Does::Whole => Icon::Wrap,
            Does::Preview => Icon::Eye,
            Does::Source => Icon::File,
            Does::Run => Icon::Prompt,
        }
    }
}

/// A press on a part: what it does, where that was written, and the words it
/// is about.
#[derive(Debug, Clone, PartialEq)]
pub struct Press {
    pub does: Does,
    pub at: usize,
    pub words: Rc<str>,
    /// It alone, among all of its text that a pointer can be over.
    pub mark: String,
}

impl Press {
    pub fn new(does: Does, at: usize, words: &str) -> Press {
        Press { does, at, words: words.into(), mark: format!("\u{1}{} {at}", does.name()) }
    }

    pub fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect, lit: bool) {
        button(p, r, self.does.icon(), "", if lit { t.chrome.label } else { t.chrome.secondary });
    }
}

impl Talk {
    /// Does what a press on a part of item `id` says. What was pressed stays
    /// under the pointer.
    pub(super) fn part_pressed(&mut self, id: &str, press: &Press) {
        if press.does == Does::Run {
            return self.wants.push(Want::Run(self.terminal, press.words.to_string()));
        }
        self.hold_block(id);
        let Some(item) = self.conv.get(id) else { return };
        let parts = self.opened.parts_mut(item);
        match press.does {
            Does::Wrap | Does::Whole => {
                let wraps = press.does == Does::Wrap;
                parts.wraps.insert(press.at, wraps);
                // So are the lines of code that come from now on.
                code::keep_whole(!wraps);
            }
            Does::Preview => _ = parts.reads.insert(press.at),
            Does::Source => _ = parts.reads.remove(&press.at),
            Does::Run => {}
        }
        self.opened.rev += 1;
        drawing::turn();
    }

    /// Whether lines of code that come from now on wrap is as it was chosen
    /// last, in this chat or in another.
    pub(super) fn code_comes(&mut self) {
        let (whole, chosen) = (code::stays_whole(), &mut self.opened.code_whole);
        if chosen.last().is_none_or(|(_, last)| *last != whole) {
            // What is there already stays as it is.
            let from = self.conv.items.last().filter(|_| !chosen.is_empty()).map_or(f64::NEG_INFINITY, |item| item.at);
            chosen.push((from, whole));
        }
    }
}

/// What the control channel tells of the parts of item `id`: where each
/// press is, the text being at (`x`, `y`) in a feed that begins at `top`.
pub fn describe(laid: &Laid, id: &str, (x, y): (i32, i32), top: i32, scale: f64, out: &mut String) {
    use std::fmt::Write as _;
    let px = |v: f64| (v * scale).round() as i32;
    let over = code::over(laid, f64::from(top - y) / scale);
    for (n, deco) in laid.decos.iter().enumerate() {
        let Deco::Part { x: left, y: at, width, height, press } = deco else { continue };
        let at = over.as_ref().filter(|(head, _)| head.decos.contains(&n)).map_or(*at, |(_, at)| *at);
        let _ = writeln!(out, "talk-code-{} {id} {} {} {} {} {}", press.does.name(), x + px(*left), y + px(at), px(*width), px(*height), press.does.word());
    }
    if let Some((head, at)) = over {
        let _ = writeln!(out, "talk-code-head {id} {} {} {} {}", x + px(head.x), y + px(at), px(head.width), px(code::HEAD));
    }
}
