//! The line above a chat's field: what goes on now, each a chip with its
//! words, there only while it is true ("To-dos 2 of 5", "1 sub-agent
//! working", or that the agent waits for them, and since when, "2 commands
//! in the background"), and at its right while the
//! conversation is still read, that it is. When nothing goes on there is
//! no line. The agent's panels are in the head's "…", under Agent. It has
//! its own height in the chat: it never lies over an answer.

use super::super::reading::{Read, Work};
use super::super::view::{Frame, Talk, Want};
use super::{AGENTS, ALL, CONTEXT, MCP, MEMORY, REVIEW, RULES, STATUS, TODOS, offered};
use crate::app::card::Paint;
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;

/// How high a chip or a button is, in points, in the line's row.
const HIGH: f64 = 26.;
/// The gap between chips.
const CHIP_GAP: f64 = 6.;
/// Where a chip's words begin, after its sign, and the room after them.
const CHIP_WORDS: f64 = 31.;
const CHIP_SIDE: f64 = 10.;
/// The room between a chip's words and its time.
const TIME: f64 = 8.;
/// The least room between the chips and the words at the right.
const APART: f64 = 16.;
/// What the line says while the conversation is still read.
const READING: &str = "Reading the conversation…";
/// How far over the field's edge the line stands.
pub const OVER_FIELD: f64 = 8.;
/// What the line adds over the field, in the dock (0.30): it belongs to
/// the field, a panel opens over it, and it never moves when one does.
pub const ROOM: f64 = HIGH + OVER_FIELD;
/// The strip's height while the line is there: with the dock's own room
/// over its top, 20 points between the feed and the line or a panel's
/// top: 16 and more of air under the last answer's words.
const AIR: f64 = 6.;

/// What a part of the line is.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// The to-dos of the turn under way: their list opens.
    Todos,
    /// Sub-agents at work, or commands in the background: their list opens.
    Work,
}

/// Each panel's one name: in its head and in the menus.
pub fn name(of: &str) -> &'static str {
    match of {
        STATUS => "Status",
        CONTEXT => "Context",
        MCP => "MCP Servers",
        MEMORY => "Instructions",
        RULES => "Allowed Commands",
        AGENTS => "Sub-agents",
        TODOS => "To-dos",
        REVIEW => "Review",
        _ => "",
    }
}

/// What each panel is, in one line: in its head, where it has no state of
/// its own to say.
pub fn about(of: &str) -> &'static str {
    match of {
        STATUS => "The agent's version, account and model, and what is left of the plan",
        CONTEXT => "What fills the conversation, and how full it is",
        MCP => "The servers whose tools the agent reaches, and signing in to them",
        MEMORY => "The files the agent reads at every start",
        RULES => "What the agent may run without asking",
        AGENTS => "The ones at work, and the types the agent may start",
        TODOS => "What the agent does in this turn, step by step",
        REVIEW => "Codex reviews your changes, a branch or a commit",
        _ => "",
    }
}

/// Where the line's parts are, with their words, and where it says that
/// the conversation is still read.
pub struct Laid {
    /// The last is since when, where it says that.
    pub parts: Vec<(Part, Rect, String, Option<String>)>,
    pub reading: Option<Rect>,
}

/// "1 sub-agent working", "2 commands in the background": what goes on by
/// itself, by its kind, each with its own words. In a pane too narrow for
/// them, `narrow` 1, "1 sub-agent" and "2 commands"; in one too narrow for
/// these, 2, "3 at work".
pub fn work_words(works: &[Work], narrow: u8) -> Vec<String> {
    let agents = works.iter().filter(|w| w.agent).count();
    if narrow > 1 && (1..works.len()).contains(&agents) {
        return vec![format!("{} at work", works.len())];
    }
    let said = |count: usize, what: &str, how: &str| (count > 0).then(|| format!("{count} {what}{}{}", if count == 1 { "" } else { "s" }, if narrow > 0 { "" } else { how }));
    [said(agents, "sub-agent", " working"), said(works.len() - agents, "command", " in the background")].into_iter().flatten().collect()
}

impl Talk {
    /// Whether the chat has the line: while its conversation is still
    /// read or something goes on, and no question stands over the field.
    pub(in crate::app::talk) fn line_shown(&self) -> bool {
        !self.line_dropped.get() && !self.question_shown() && (!self.conv.ready || !self.reading.works.is_empty() || self.reading.plan.is_some())
    }

    /// How high the line is, in points, with the gap under it.
    pub fn line_height(&self) -> f64 {
        if self.line_shown() { AIR } else { 0. }
    }

    /// The tip of a part of the line.
    pub(in crate::app::talk) fn line_tip(&self, part: &Part) -> String {
        match part {
            Part::Todos => "To-dos: what the agent does in this turn. Press for the list".to_owned(),
            Part::Work => "What goes on by itself now. Press for the list, with Stop".to_owned(),
        }
    }

    /// The line's parts, each with its words and since when, where it says
    /// that; `narrow` as in `work_words`.
    fn chips(&self, narrow: u8) -> Vec<(Part, String, Option<String>)> {
        let mut chips = vec![];
        if let Some(plan) = &self.reading.plan {
            let done = plan.steps.iter().filter(|s| s.1 == "done").count();
            chips.push((Part::Todos, format!("To-dos {done} of {}", plan.steps.len()), None));
        }
        // The first is that of the sub-agents, where there are any.
        let mut waits = self.conv.waits().filter(|_| self.reading.works.iter().any(|work| work.agent));
        for words in work_words(&self.reading.works, narrow) {
            let (words, time) = waits.take().map_or((words, None), |(words, time)| (words.to_owned(), time));
            chips.push((Part::Work, words, time));
        }
        chips
    }

    /// Where the line's parts go, in the strip's place: never past its end.
    pub(in crate::app::talk) fn lay_line(&self, frame: &Frame) -> Laid {
        let mut laid = Laid { parts: vec![], reading: None };
        // Where the dock put it last, over the field.
        let Some(row) = self.reading.line_row else { return laid };
        let px = |v: f64| frame.px(v);
        let (mut x, end) = (row.x, row.x + row.width);
        let wide = |(_, words, time): &(Part, String, Option<String>)| px(CHIP_WORDS + Style::Entry.wide(words) + time.as_ref().map_or(0., |time| TIME + Style::Figure.wide(time)) + CHIP_SIDE);
        let fit = |chips: &Vec<_>| chips.iter().map(|chip| wide(chip) + px(CHIP_GAP)).sum::<i32>() - px(CHIP_GAP) <= row.width;
        for chip in (0..2).map(|narrow| self.chips(narrow)).find(fit).unwrap_or_else(|| self.chips(2)) {
            let width = wide(&chip).min(end - x);
            // Without room for a word it is left out: the list has it, too.
            if width < px(2. * CHIP_WORDS) {
                break;
            }
            let (part, words, time) = chip;
            laid.parts.push((part, Rect { x, width, ..row }, words, time));
            x += width + px(CHIP_GAP);
        }
        // At the right, while the conversation is still read.
        if !self.conv.ready {
            let left = if x > row.x { x - px(CHIP_GAP) + px(APART) } else { row.x };
            let right = row.x + row.width;
            let width = px(Style::Note.wide(READING) + 4.);
            laid.reading = Some(Rect { x: (right - width).max(left), width: width.min(right - left).max(0), ..row });
        }
        laid
    }

    /// Puts the line over the field whose top is `field`, in pixels, and
    /// draws it: where it was put; none where the chat has no line.
    pub(in crate::app::talk) fn paint_line_over(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, field: i32) -> Option<i32> {
        if !self.line_shown() {
            self.reading.line_row = None;
            return None;
        }
        let row = Rect { x: frame.column.x, y: field - frame.px(OVER_FIELD + HIGH), width: frame.column.width, height: frame.px(HIGH) };
        self.reading.line_row = Some(row);
        let hover = match &self.reading.hover {
            Some(super::super::reading::Spot::Line(part)) => Some(part.clone()),
            _ => None,
        };
        self.paint_above(frame, p, t, self.spin, hover.as_ref());
        Some(row.y)
    }

    /// Draws the line, `hover` the part under the pointer.
    fn paint_above(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, spin: u8, hover: Option<&Part>) {
        let c = &t.chrome;
        let laid = self.lay_line(frame);
        for (part, r, words, time) in &laid.parts {
            let lit = hover == Some(part);
            let shown = match part {
                Part::Todos => self.reading.planned,
                Part::Work => self.reading.listed,
            };
            // An outline on the conversation's ground; filled while its
            // list is open or the pointer is over it.
            if lit || shown {
                p.fill(*r, 8., c.hover);
            }
            p.marks.push(Mark::Edge { x: r.x, y: r.y, width: r.width as u16, height: r.height as u16, radius: p.px(8.) as u16, line: p.px(1.).max(1) as u16, color: c.edge });
            let icon = Rect { x: r.x + p.px(9.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
            let done = matches!(part, Part::Todos) && self.reading.plan.as_ref().is_some_and(|plan| plan.steps.iter().all(|s| s.1 == "done"));
            if done {
                p.sized(icon, Icon::Complete, 14., c.tertiary);
            } else if matches!(part, Part::Todos) {
                p.sized(icon, Icon::Check, 13., t.accent());
            } else {
                p.sized(icon, Icon::Spinner(spin), 14., t.accent());
            }
            p.text(Rect { x: r.x + p.px(CHIP_WORDS), width: r.width - p.px(CHIP_WORDS), ..*r }, words, Style::Entry, Align::Start, c.label);
            if let Some(time) = time {
                p.text(Rect { width: r.width - p.px(CHIP_SIDE), ..*r }, time, Style::Figure, Align::End, c.tertiary);
            }
        }
        if let Some(r) = laid.reading {
            p.text(r, READING, Style::Note, Align::End, c.tertiary);
        }
    }

    /// Lines for the control channel's `describe`.
    pub(in crate::app::talk) fn describe_line(&self, frame: &Frame, out: &mut String) {
        use std::fmt::Write as _;
        let id = self.terminal;
        let laid = self.lay_line(frame);
        for (part, r, words, time) in &laid.parts {
            let time = time.as_ref().map(|time| format!(" {time}")).unwrap_or_default();
            let (name, state) = match part {
                Part::Todos => ("talk-line-todos", if self.reading.planned { " open" } else { "" }),
                Part::Work => ("talk-line-work", if self.reading.listed { " open" } else { "" }),
            };
            let _ = writeln!(out, "{name} {id} {} {} {} {} {words}{time}{state}", r.x, r.y, r.width, r.height);
        }
        if let Some(r) = laid.reading {
            let _ = writeln!(out, "talk-line-reading {id} {} {} {} {} {READING}", r.x, r.y, r.width, r.height);
        }
    }

    /// The agent's panels in a menu under `under`: from the name of the
    /// one open.
    pub(in crate::app::talk) fn offer_panels(&mut self, under: Rect) {
        let panels = self.agent_panels();
        self.wants.push(Want::Reading(Read::Panels(self.terminal, under, panels)));
    }

    /// The agent's panels this chat has, in the menus' order: each with
    /// its words in a menu, the open one ticked.
    pub fn agent_panels(&self) -> Vec<(&'static str, String, bool)> {
        let facts = self.facts();
        let open = self.panel.as_ref().map(|o| o.of);
        ALL.into_iter().filter(|of| offered(&facts, of)).map(|of| (of, menu_words(of), open == Some(of))).collect()
    }
}

/// A panel's words in a menu: its name, and an ellipsis where it asks
/// something more before it does anything.
fn menu_words(of: &'static str) -> String {
    match of {
        REVIEW => "Review…".to_owned(),
        _ => name(of).to_owned(),
    }
}
