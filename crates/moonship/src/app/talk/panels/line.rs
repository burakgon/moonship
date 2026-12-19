//! The line above a chat's field (0.30, part `parity`): at its left what
//! goes on now, each a chip with its words, there only while it is true
//! ("To-dos 2 of 5", "1 sub-agent working", "2 commands in the
//! background"); at its right, quiet, the agent's panels by their names, a
//! press opening one over the field and a second putting it away. Where it
//! is too narrow the panels fold into More, which lists the same names; the
//! chips never fold. Until the chat has said what it can, the line says so
//! in place of the panels. It has its own height in the chat: it never lies
//! over an answer.

use super::super::reading::Work;
use super::super::view::{Frame, Talk, composer_face};
use super::{AGENTS, CONTEXT, MCP, MEMORY, REVIEW, RULES, STATUS, TODOS, offered};
use crate::app::card::{Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;

/// How high a chip or a button is, in points, in the line's row.
const HIGH: f64 = 26.;
/// The gaps between chips, between buttons, and between the two groups.
const CHIP_GAP: f64 = 6.;
const BUTTON_GAP: f64 = 2.;
const GROUPS_GAP: f64 = 16.;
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
    /// A panel of the agent's.
    Panel(&'static str),
    /// The panels, folded: a menu of their names.
    More,
}

/// The panels on the line, in its order.
pub const ON_LINE: [&str; 6] = [STATUS, CONTEXT, MCP, MEMORY, RULES, REVIEW];

/// Each panel's one name: on the line, in its head, in the menus.
pub fn name(of: &str) -> &'static str {
    match of {
        STATUS => "Status",
        CONTEXT => "Context",
        MCP => "MCP servers",
        MEMORY => "Instructions",
        RULES => "Allowed commands",
        AGENTS => "Sub-agents",
        TODOS => "To-dos",
        REVIEW => "Review",
        _ => "",
    }
}

/// What each panel is, in one line: the tip of its button and the line in
/// its head.
pub fn about(of: &str) -> &'static str {
    match of {
        STATUS => "The agent's version, account and model, and what is left of the plan",
        CONTEXT => "What fills the conversation, and how full it is",
        MCP => "The servers whose tools the agent reaches, and signing in to them",
        MEMORY => "The files the agent reads at every start",
        RULES => "What the agent may run without asking",
        AGENTS => "The helpers at work, and the types the agent may start",
        TODOS => "What the agent does in this turn, step by step",
        REVIEW => "Codex reviews your changes, a branch or a commit",
        _ => "",
    }
}

/// Where the line's parts are, with their words; and where it says the
/// conversation is still read, in place of the panels.
pub struct Laid {
    pub parts: Vec<(Part, Rect, String)>,
    pub reading: Option<Rect>,
}

/// "1 sub-agent working", "2 commands in the background": what goes on by
/// itself, by its kind, each with its own words.
pub fn work_words(works: &[Work]) -> Vec<String> {
    let agents = works.iter().filter(|w| w.agent).count();
    let commands = works.len() - agents;
    let mut said = Vec::new();
    if agents > 0 {
        said.push(if agents == 1 { "1 sub-agent working".to_owned() } else { format!("{agents} sub-agents working") });
    }
    if commands > 0 {
        said.push(if commands == 1 { "1 command in the background".to_owned() } else { format!("{commands} commands in the background") });
    }
    said
}

impl Talk {
    /// Whether the chat has the line: a chat that is still read, has a
    /// panel, or has something going on.
    pub(in crate::app::talk) fn line_shown(&self) -> bool {
        !self.line_dropped.get() && (!self.conv.ready || !self.line_panels().is_empty() || !self.reading.works.is_empty() || self.reading.plan.is_some())
    }

    /// How high the line is, in points, with the gap under it.
    pub fn line_height(&self) -> f64 {
        if self.line_shown() { AIR } else { 0. }
    }

    /// The panels this chat's agent has, in the line's order.
    fn line_panels(&self) -> Vec<&'static str> {
        let facts = self.facts();
        ON_LINE.into_iter().filter(|of| offered(&facts, of)).collect()
    }

    /// A panel's words on the line: how full the context is, how many MCP
    /// servers, where the chat knows.
    fn button_words(&self, of: &'static str) -> String {
        match of {
            CONTEXT => {
                let context = self.conv.state.get("context");
                let used = context.and_then(|c| c.num("used")).unwrap_or(0.);
                match context.and_then(|c| c.num("of")).filter(|of| *of > 0.) {
                    Some(of) if used > 0. => format!("Context {:.0}%", (used / of * 100.).clamp(1., 100.)),
                    _ => "Context".to_owned(),
                }
            }
            MCP => self.reading.mcp.map_or("MCP".to_owned(), |n| format!("MCP {n}")),
            REVIEW => "Review…".to_owned(),
            _ => name(of).to_owned(),
        }
    }

    /// The tip of a part of the line.
    pub(in crate::app::talk) fn line_tip(&self, part: &Part) -> String {
        match part {
            Part::Todos => "To-dos: what the agent does in this turn. Press for the list".to_owned(),
            Part::Work => "What goes on by itself now. Press for the list, with Stop".to_owned(),
            Part::Panel(of) => about(of).to_owned(),
            Part::More => {
                let names: Vec<&str> = self.line_panels().iter().map(|of| name(of)).collect();
                format!("The agent's panels: {}", names.join(", "))
            }
        }
    }

    /// Where the line's parts go, in the strip's place.
    pub(in crate::app::talk) fn lay_line(&self, frame: &Frame) -> Laid {
        let mut laid = Laid { parts: vec![], reading: None };
        // Where the dock put it last, over the field.
        let Some(row) = self.reading.line_row else { return laid };
        let px = |v: f64| frame.px(v);
        let mut x = row.x;
        // At the left, what goes on now.
        let mut chips: Vec<(Part, String)> = vec![];
        if let Some(plan) = &self.reading.plan {
            let done = plan.steps.iter().filter(|s| s.1 == "done").count();
            chips.push((Part::Todos, format!("To-dos {done} of {}", plan.steps.len())));
        }
        for words in work_words(&self.reading.works) {
            chips.push((Part::Work, words));
        }
        for (part, words) in chips {
            let width = px(34. + Style::Note.wide(&words));
            laid.parts.push((part, Rect { x, width, ..row }, words));
            x += width + px(CHIP_GAP);
        }
        let left = if x > row.x { x - px(CHIP_GAP) + px(GROUPS_GAP) } else { row.x };
        let right = row.x + row.width;
        if !self.conv.ready {
            let words = "Reading the conversation…";
            let width = px(Style::Note.wide(words) + 4.);
            laid.reading = Some(Rect { x: (right - width).max(left), width: width.min(right - left).max(0), ..row });
            return laid;
        }
        // At the right, the panels; folded into More where they do not fit.
        let buttons: Vec<(Part, String)> = self.line_panels().into_iter().map(|of| (Part::Panel(of), self.button_words(of))).collect();
        if buttons.is_empty() {
            return laid;
        }
        let wide = |words: &str| px(Style::Note.wide(words) + 20.);
        let whole: i32 = buttons.iter().map(|(_, w)| wide(w) + px(BUTTON_GAP)).sum::<i32>() - px(BUTTON_GAP);
        if left + whole <= right {
            let mut x = right - whole;
            for (part, words) in buttons {
                let width = wide(&words);
                laid.parts.push((part, Rect { x, width, ..row }, words));
                x += width + px(BUTTON_GAP);
            }
        } else {
            let words = "More".to_owned();
            let width = wide(&words) + px(14.);
            laid.parts.push((Part::More, Rect { x: right - width, width, ..row }, words));
        }
        laid
    }

    /// Puts the line over the field whose top is `field`, in pixels, and
    /// draws it: where it was put, for a panel to open over it; none where
    /// the chat has no line.
    pub(in crate::app::talk) fn paint_line_over(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, field: i32) -> Option<i32> {
        if !self.line_shown() {
            self.reading.line_row = None;
            self.reading.line_more_at = None;
            return None;
        }
        let row = Rect { x: frame.column.x, y: field - frame.px(OVER_FIELD + HIGH), width: frame.column.width, height: frame.px(HIGH) };
        self.reading.line_row = Some(row);
        self.reading.line_more_at = self.lay_line(frame).parts.iter().find(|(part, ..)| *part == Part::More).map(|(_, r, _)| *r);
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
        let open = self.panel.as_ref().map(|o| o.of);
        for (part, r, words) in &laid.parts {
            let lit = hover == Some(part);
            match part {
                Part::Todos | Part::Work => {
                    let shown = match part {
                        Part::Todos => self.reading.planned,
                        _ => self.reading.listed,
                    };
                    p.fill(Rect { x: r.x - 1, y: r.y - 1, width: r.width + 2, height: r.height + 2 }, 9., c.edge);
                    p.fill(*r, 9., tint(composer_face(t), 0xff));
                    if lit || shown {
                        p.fill(*r, 9., c.hover);
                    }
                    let icon = Rect { x: r.x + p.px(9.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                    let done = matches!(part, Part::Todos) && self.reading.plan.as_ref().is_some_and(|plan| plan.steps.iter().all(|s| s.1 == "done"));
                    if done {
                        p.sized(icon, Icon::Complete, 14., c.tertiary);
                    } else if matches!(part, Part::Todos) {
                        p.sized(icon, Icon::Check, 13., t.accent());
                    } else {
                        p.sized(icon, Icon::Spinner(spin), 14., t.accent());
                    }
                    p.text(Rect { x: icon.x + p.px(21.), width: r.width - p.px(30.), ..*r }, words, Style::Note, Align::Start, c.label);
                }
                Part::Panel(of) => {
                    let shown = open == Some(*of);
                    if shown {
                        p.fill(*r, 7., tint(c.label, 0x16));
                    } else if lit {
                        p.fill(*r, 7., c.hover);
                    }
                    let ink = if shown || lit { c.label } else { c.secondary };
                    p.text(*r, words, Style::Note, Align::Center, ink);
                }
                Part::More => {
                    let shown = open.is_some_and(|of| ON_LINE.contains(&of));
                    if shown {
                        p.fill(*r, 7., tint(c.label, 0x16));
                    } else if lit {
                        p.fill(*r, 7., c.hover);
                    }
                    let ink = if shown || lit { c.label } else { c.secondary };
                    let words_at = Rect { x: r.x + p.px(10.), width: r.width - p.px(24.), ..*r };
                    p.text(words_at, words, Style::Note, Align::Start, ink);
                    let chevron = Rect { x: r.x + r.width - p.px(20.), y: r.y + (r.height - p.px(14.)) / 2, width: p.px(12.), height: p.px(14.) };
                    p.sized(chevron, Icon::Up, 10., c.tertiary);
                }
            }
        }
        if let Some(r) = laid.reading {
            p.text(r, "Reading the conversation…", Style::Note, Align::End, c.tertiary);
        }
    }

    /// Lines for the control channel's `describe`.
    pub(in crate::app::talk) fn describe_line(&self, frame: &Frame, out: &mut String) {
        use std::fmt::Write as _;
        let id = self.terminal;
        let laid = self.lay_line(frame);
        let open = self.panel.as_ref().map(|o| o.of);
        for (part, r, words) in &laid.parts {
            let (name, state) = match part {
                Part::Todos => ("talk-line-todos".to_owned(), if self.reading.planned { " open" } else { "" }),
                Part::Work => ("talk-line-work".to_owned(), if self.reading.listed { " open" } else { "" }),
                Part::Panel(of) => (format!("talk-line-panel-{of}"), if open == Some(*of) { " open" } else { "" }),
                Part::More => ("talk-line-more".to_owned(), ""),
            };
            let _ = writeln!(out, "{name} {id} {} {} {} {} {words}{state}", r.x, r.y, r.width, r.height);
        }
        if let Some(r) = laid.reading {
            let _ = writeln!(out, "talk-line-reading {id} {} {} {} {} Reading the conversation…", r.x, r.y, r.width, r.height);
        }
    }

    /// The panels a More press lists, with the one open ticked.
    pub fn more_panels(&self) -> Vec<(&'static str, String, bool)> {
        let open = self.panel.as_ref().map(|o| o.of);
        self.line_panels().into_iter().map(|of| (of, self.button_words(of), open == Some(of))).collect()
    }

    /// A press on a panel's name: it opens, or goes where it is open.
    pub fn toggle_panel(&mut self, of: &'static str) {
        if self.panel.as_ref().is_some_and(|o| o.of == of) {
            self.panel = None;
        } else {
            super::open(self, of);
        }
    }
}

/// How many MCP servers an answer of the agent names, for the line.
pub fn servers(answer: &crate::chat::js::J) -> Option<usize> {
    answer.get("servers").map(|_| answer.arr("servers").len())
}
