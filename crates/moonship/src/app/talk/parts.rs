//! What one chose of the parts of a text, each by where it was written, and
//! what a press on one does: the lines of a block of code wrapped or whole,
//! Markdown given as code as it reads, a command put at the prompt of a new
//! Terminal, a part that folds opened. It counts as long as the chat stands
//! in the window.

use super::code;
use super::drawing::{self, button};
use super::text::{Deco, Laid};
use super::view::{Talk, Want};
use crate::app::{card::{Paint, tint}, glyphs::Style, icons::Icon, renderer::Align, sidebar::Rect, theme::Theme};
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
    /// The parts that fold which one opened, or shut.
    pub folds: HashMap<usize, bool>,
    /// The pages that stand in their places, and how high each is there, in
    /// points (`in_place`): what they are, and nobody's choice.
    pub pages: HashMap<usize, f64>,
}

impl Parts {
    /// Whether anything in it was chosen.
    pub fn any(&self) -> bool {
        !self.texts.is_empty() || !self.wraps.is_empty() || !self.reads.is_empty() || !self.folds.is_empty()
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
    /// What is folded under a title shows, or does not.
    Open,
    Shut,
    /// A link leads to a part of the same text, and the name of a note back
    /// to where that is mentioned.
    Go,
    Back,
}

impl Does {
    pub fn word(self) -> &'static str {
        match self {
            Does::Wrap => "Turn Word Wrap On",
            Does::Whole => "Turn Word Wrap Off",
            Does::Preview => "Show Preview",
            Does::Source => "Show Source",
            Does::Run => "Run in Terminal",
            Does::Open => "Show Details",
            Does::Shut => "Hide Details",
            Does::Go => "Go There",
            Does::Back => "Go Back",
        }
    }

    /// What a rest of the pointer says: nothing where what is pressed says it.
    pub fn tip(self) -> Option<&'static str> {
        (!matches!(self, Does::Open | Does::Shut)).then(|| self.word())
    }

    /// What the control channel calls it.
    fn name(self) -> &'static str {
        match self {
            Does::Wrap => "wrap",
            Does::Whole => "whole",
            Does::Preview => "preview",
            Does::Source => "source",
            Does::Run => "run",
            Does::Open => "open",
            Does::Shut => "shut",
            Does::Go => "go",
            Does::Back => "back",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Does::Wrap | Does::Whole => Icon::Wrap,
            Does::Preview => Icon::Eye,
            Does::Source => Icon::File,
            Does::Run => Icon::Prompt,
            Does::Open | Does::Go => Icon::Right,
            Does::Shut => Icon::Down,
            Does::Back => Icon::Up,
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
        if matches!(self.does, Does::Open | Does::Shut) {
            // The whole line of its title is pressed.
            let px = |v: f64| (v * p.scale).round() as i32;
            let (air, sign) = (px(6.), Rect { width: px(16.), height: px(22.).min(r.height), ..r });
            if lit {
                p.fill(Rect { x: r.x - air, width: r.width + 2 * air, ..r }, 6., tint(t.chrome.label, 0x0d));
            }
            return p.sized(sign, self.does.icon(), 11., t.chrome.secondary);
        }
        if self.does == Does::Back {
            if lit {
                p.fill(Rect { x: r.x - (4. * p.scale) as i32, width: r.width + (8. * p.scale) as i32, ..r }, 5., tint(t.chrome.label, 0x0d));
            }
            return p.text(r, &self.words, Style::Note, Align::Start, t.accent());
        }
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
        if matches!(press.does, Does::Go | Does::Back) {
            return self.go_to_part(id, press);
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
            Does::Open => _ = parts.folds.insert(press.at, true),
            Does::Shut => _ = parts.folds.insert(press.at, false),
            Does::Run | Does::Go | Does::Back => {}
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
        if matches!(press.does, Does::Open | Does::Shut | Does::Back) {
            let _ = writeln!(out, "talk-part-{} {id} {} {} {} {} {}", press.does.name(), x + px(*left), y + px(at), px(*width), px(*height), press.words);
            continue;
        }
        let _ = writeln!(out, "talk-code-{} {id} {} {} {} {} {}", press.does.name(), x + px(*left), y + px(at), px(*width), px(*height), press.does.word());
    }
    for (line, run) in laid.lines.iter().flat_map(|line| line.runs.iter().map(move |run| (line, run))) {
        if let Some(link) = run.link.as_ref().filter(|link| link.len() > 1 && link.starts_with('#')) {
            let _ = writeln!(out, "talk-part-go {id} {} {} {} {} {link}", x + px(line.x + run.x), y + px(line.y), px(run.width), px(line.height));
        }
    }
    if let Some((head, at)) = over {
        let _ = writeln!(out, "talk-code-head {id} {} {} {} {}", x + px(head.x), y + px(at), px(head.width), px(code::HEAD));
    }
}
