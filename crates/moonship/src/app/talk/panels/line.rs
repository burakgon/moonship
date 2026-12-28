//! The line above a chat's field: what stands there only while it is true,
//! each a chip that opens its own list. The step the agent's list is at, for
//! how long the turn works, and how much is done ("Running the tests 5 m
//! 2/5"); what goes on by itself ("1 sub-agent working", or that the agent
//! waits for them, and since when; "npm start 3 h", "2 commands in the
//! background"); and at its right while the conversation is still read,
//! that it is. What the agent does now is the last line of the
//! conversation, never here, nor is what goes on while the rows that say so
//! are in sight: its chips stand in their place again once one of them is
//! not. When there is nothing there is no line. It has its own height in the
//! chat: it never lies over an answer.

use super::super::reading::{Read, Work};
use super::super::todos::State;
use super::super::view::{Frame, Talk, Want};
use super::{AGENTS, ALL, CONTEXT, MCP, MEMORY, REVIEW, RULES, STATUS, TODOS, offered};
use crate::app::card::Paint;
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use std::collections::HashSet;

/// How high a chip or a button is, in points, in the line's row.
const HIGH: f64 = 26.;
/// The gap between chips.
const CHIP_GAP: f64 = 6.;
/// Where a chip's words begin, after its sign, and the room after them.
const CHIP_WORDS: f64 = 31.;
const CHIP_SIDE: f64 = 10.;
/// The room between a chip's words and its time, and the sign at its end.
const TIME: f64 = 8.;
const OPENS: f64 = 18.;
/// The least a step's words have beside what goes on by itself, before that
/// says less.
const WORDS: f64 = 180.;
/// The most of a command's name.
const NAME: usize = 32;
/// The least room between the chips and the words at the right.
const APART: f64 = 16.;
/// How much of a row's air may lie outside the view while its words are read.
const CUT: f64 = 6.;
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
    /// The side questions that are open: their menu opens (0.52).
    Aside,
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

/// What a chip says before its words: that the agent works, rests, or is
/// done with it; or that it is a command, which works by itself.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sign {
    Works,
    Rests,
    Done,
    Command,
    Aside,
}

/// A chip: its words, since when, and how much of the list is done.
pub struct Chip {
    pub part: Part,
    sign: Sign,
    words: String,
    time: Option<String>,
    count: Option<String>,
}

impl Chip {
    /// How wide all of it is but its words, in points.
    fn around(&self) -> f64 {
        let ends = self.time.iter().chain(&self.count).map(|words| TIME + Style::Figure.wide(words)).sum::<f64>();
        CHIP_WORDS + ends + OPENS + CHIP_SIDE
    }

    fn wide(&self) -> f64 {
        self.around() + Style::Entry.wide(&self.words)
    }
}

/// Where the line's parts are, and where it says that the conversation is
/// still read.
pub struct Laid {
    pub parts: Vec<(Chip, Rect)>,
    pub reading: Option<Rect>,
}

/// What goes on by itself, by its kind, each with its own words and whether
/// sub-agents are in it: "1 sub-agent working", "2 commands in the
/// background", one command alone by its name. In a pane too narrow for
/// them, `narrow` 1, "1 sub-agent" and "2 commands"; in one too narrow for
/// these, 2, "3 at work".
pub fn work_words(works: &[Work], narrow: u8) -> Vec<(String, bool)> {
    let agents = works.iter().filter(|w| w.agent).count();
    // One in a tab of its own is no sub-agent of the agent's.
    let called = if works.iter().any(|w| w.tab.is_some()) { "agent" } else { "sub-agent" };
    if narrow > 1 && (1..works.len()).contains(&agents) {
        return vec![(format!("{} at work", works.len()), true)];
    }
    let said = |count: usize, what: &str, how: &str| (count > 0).then(|| format!("{count} {what}{}{}", if count == 1 { "" } else { "s" }, if narrow > 0 { "" } else { how }));
    let mut commands = works.iter().filter(|w| !w.agent);
    let alone = commands.next().filter(|_| commands.next().is_none()).map(|work| {
        let name = if work.what.is_empty() { &work.title } else { &work.what };
        let line = name.lines().next().unwrap_or_default();
        if line.chars().count() > NAME { format!("{}…", line.chars().take(NAME - 1).collect::<String>().trim_end()) } else { line.to_owned() }
    });
    let commands = alone.or_else(|| said(works.len() - agents, "command", " in the background"));
    [said(agents, called, " working").map(|words| (words, true)), commands.map(|words| (words, false))].into_iter().flatten().collect()
}

impl Talk {
    /// Whether the chat has the line: while its conversation is still
    /// read or something goes on, whatever is asked over it meanwhile.
    pub(in crate::app::talk) fn line_shown(&self) -> bool {
        !self.line_dropped.get() && (!self.conv.ready || self.kin.sides().next().is_some() || !self.reading.works.is_empty() || !self.reading.todos.steps.is_empty())
    }

    /// How high the line is, in points, with the gap under it.
    pub fn line_height(&self) -> f64 {
        if self.line_shown() { AIR } else { 0. }
    }

    /// What the line takes over the field, with the list that stands open
    /// over it.
    pub(in crate::app::talk) fn line_room(&self) -> f64 {
        if self.line_shown() { ROOM + self.reading.todos.high() + self.reading.list_high.get() } else { 0. }
    }

    /// Whether the list of a part stands open.
    fn line_open(&self, part: &Part) -> bool {
        match part {
            Part::Todos => self.reading.todos.high() > 0.,
            Part::Work => self.reading.listed,
            Part::Aside => false,
        }
    }

    /// The tip of a part of the line.
    pub(in crate::app::talk) fn line_tip(&self, part: &Part) -> String {
        match part {
            Part::Todos => {
                let todos = &self.reading.todos;
                format!("To-dos: {} of {} done. Press {}", todos.done(), todos.steps.len(), if self.reading.todos.high() > 0. { "to fold the list" } else { "for the list" })
            }
            Part::Work => "What goes on by itself now. Press for the list, with Stop".to_owned(),
            Part::Aside => "Asked beside this chat. Press to go to one, or to bring back what was said in it".to_owned(),
        }
    }

    /// The chip of the agent's list: the step it is at, for how long the
    /// turn has worked, and how many are done.
    fn todos_chip(&self) -> Option<Chip> {
        let todos = &self.reading.todos;
        let of = Some(todos.steps.len()).filter(|of| *of > 0)?;
        let (sign, words) = match todos.at.map(|at| &todos.steps[at]) {
            None => (Sign::Done, "All done".to_owned()),
            Some((words, state)) => (if self.working() && *state == State::Doing { Sign::Works } else { Sign::Rests }, words.clone()),
        };
        Some(Chip { part: Part::Todos, sign, words, time: self.turn_time(), count: Some(format!("{}/{of}", todos.done())) })
    }

    /// Those of what goes on by itself; `narrow` as in `work_words`.
    fn work_chips(&self, narrow: u8) -> Vec<Chip> {
        let works = &self.reading.works;
        // The first is that of the sub-agents, where there are any.
        let mut waits = self.conv.waits().filter(|_| works.iter().any(|work| work.agent));
        let since = |agents: bool| works.iter().filter(|work| work.agent == agents).filter_map(|work| work.since).reduce(f64::min);
        let chip = |(words, agents): (String, bool)| {
            let (words, time) = match waits.take() {
                Some((words, time)) => (words.to_owned(), time),
                // How long a server has run.
                None if !agents => (words, super::super::now::time(since(false), self.conv.now())),
                None => (words, None),
            };
            Chip { part: Part::Work, sign: if agents { Sign::Works } else { Sign::Command }, words, time, count: None }
        };
        let mut chips: Vec<Chip> = work_words(works, narrow).into_iter().map(chip).collect();
        let sides = self.kin.sides().count();
        if sides > 0 {
            let words = if sides == 1 { "1 side question".to_owned() } else { format!("{sides} side questions") };
            chips.push(Chip { part: Part::Aside, sign: Sign::Aside, words, time: None, count: None });
        }
        chips
    }

    /// Whether rows of the conversation in sight say all that goes on by
    /// itself. That the agent waits for it only the line says, and its list
    /// stands over the chip that opened it.
    fn told_in_sight(&self, frame: &Frame) -> bool {
        let Some((_, built)) = self.built.as_ref().filter(|_| !self.reading.listed && self.conv.waits().is_none()) else { return false };
        let (over, foot) = (self.under_card(frame) - self.begins(), frame.height() - self.begins());
        let first = built.rows.partition_point(|row| row.y + row.height <= over);
        let sight = built.rows[first..].iter().take_while(|row| row.y < foot).filter(|row| row.y >= over - CUT && row.y + row.height <= foot + CUT);
        let told: HashSet<&str> = sight.flat_map(|row| built.told_by(row)).collect();
        self.reading.works.iter().all(|work| told.contains(work.id.as_str()))
    }

    /// Where the line's parts go, in the strip's place: never past its end.
    pub(in crate::app::talk) fn lay_line(&self, frame: &Frame) -> Laid {
        let mut laid = Laid { parts: vec![], reading: None };
        // Where the dock put it last, over the field.
        let Some(row) = self.reading.line_row else { return laid };
        let px = |v: f64| frame.px(v);
        let (mut x, end) = (row.x, row.x + row.width);
        let mut todos = self.todos_chip();
        // What the list keeps, however much stands beside it.
        let least = todos.as_ref().map_or(0, |chip| px(chip.wide().min(chip.around() + WORDS) + CHIP_GAP));
        let beside = |chips: &Vec<Chip>| chips.iter().map(|chip| px(chip.wide() + CHIP_GAP)).sum::<i32>() - px(CHIP_GAP);
        let works = (0..2).map(|narrow| self.work_chips(narrow)).find(|chips| least + beside(chips) <= row.width).unwrap_or_else(|| self.work_chips(2));
        if let Some(chip) = &mut todos {
            let room = row.width - if works.is_empty() { 0 } else { beside(&works) + px(CHIP_GAP) };
            // Its words before how long the turn works.
            if px(chip.wide()) > room && room < least {
                chip.time = None;
            }
            let width = px(chip.wide()).min(room.max(px(chip.around())));
            x += width + px(CHIP_GAP);
        }
        for (k, chip) in todos.into_iter().chain(works).enumerate() {
            let (at, width) = match chip.part {
                Part::Todos => (row.x, x - px(CHIP_GAP) - row.x),
                Part::Work | Part::Aside if k == 0 => (row.x, px(chip.wide()).min(row.width)),
                Part::Work | Part::Aside => (x, px(chip.wide()).min(end - x)),
            };
            // Without room for a word it is left out: the list has it, too.
            if width < px(2. * CHIP_WORDS) {
                break;
            }
            laid.parts.push((chip, Rect { x: at, width, ..row }));
            x = at + width + px(CHIP_GAP);
        }
        // What the conversation says in sight is not said here once more. Its
        // place is kept, so that nothing moves as it comes and goes.
        if self.told_in_sight(frame) {
            laid.parts.retain(|(chip, _)| chip.part != Part::Work);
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
        Some(self.paint_todos(frame, p, t, row.y) - frame.px(self.reading.list_high.get()))
    }

    /// Draws the line, `hover` the part under the pointer.
    fn paint_above(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, spin: u8, hover: Option<&Part>) {
        let c = &t.chrome;
        let laid = self.lay_line(frame);
        self.reading.aside_at.set(None);
        for (chip, r) in &laid.parts {
            if chip.part == Part::Aside {
                self.reading.aside_at.set(Some(*r));
            }
            let lit = hover == Some(&chip.part);
            let shown = self.line_open(&chip.part);
            // An outline on the conversation's ground; filled while its
            // list is open or the pointer is over it.
            if lit || shown {
                p.fill(*r, 8., c.hover);
            }
            p.marks.push(Mark::Edge { x: r.x, y: r.y, width: r.width as u16, height: r.height as u16, radius: p.px(8.) as u16, line: p.px(1.).max(1) as u16, color: c.edge });
            let icon = Rect { x: r.x + p.px(9.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
            match chip.sign {
                Sign::Works => p.sized(icon, Icon::Spinner(spin), 14., t.accent()),
                Sign::Rests => p.sized(icon, Icon::Dot, 14., c.tertiary),
                Sign::Done => p.sized(icon, Icon::Complete, 14., c.tertiary),
                Sign::Command => p.sized(icon, Icon::Prompt, 14., c.secondary),
                Sign::Aside => p.sized(icon, Icon::Chat, 14., c.secondary),
            }
            let mut right = r.x + r.width - p.px(CHIP_SIDE);
            let opens = Rect { x: right - p.px(11.), width: p.px(12.), ..*r };
            p.sized(opens, if shown { Icon::Down } else { Icon::Up }, 11., c.tertiary);
            right -= p.px(OPENS);
            for (words, ink) in chip.count.iter().map(|count| (count, c.secondary)).chain(chip.time.iter().map(|time| (time, c.tertiary))) {
                let wide = p.px(Style::Figure.wide(words)) + 2;
                p.text(Rect { x: right - wide, width: wide, ..*r }, words, Style::Figure, Align::End, ink);
                right -= wide - 2 + p.px(TIME);
            }
            let x = r.x + p.px(CHIP_WORDS);
            p.text(Rect { x, width: (right - x).max(0) + 2, ..*r }, &chip.words, Style::Entry, Align::Start, c.label);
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
        for (chip, r) in &laid.parts {
            let ends: String = chip.time.iter().chain(&chip.count).map(|words| format!(" {words}")).collect();
            let name = match chip.part {
                Part::Todos => "talk-line-todos",
                Part::Work => "talk-line-work",
                Part::Aside => "talk-line-aside",
            };
            let state = if self.line_open(&chip.part) { " open" } else { "" };
            let _ = writeln!(out, "{name} {id} {} {} {} {} {}{ends}{state}", r.x, r.y, r.width, r.height, chip.words);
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
