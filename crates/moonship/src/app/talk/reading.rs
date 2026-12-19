//! Reading a conversation: the line at its head (its name, which opens the
//! card about it, and how much of the agent's work shows), the rail of the
//! person's messages at the feed's right edge, the strip of work that goes
//! on by itself above the field, "Jump to Latest", and the card about the
//! conversation.

use super::feed::{Body, Built, took};
use super::model::{Conversation, Item};
use super::view::{Frame, Talk, Want};
use crate::app::card::{self, Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::text_field::TextField;
use crate::app::theme::Theme;
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// How high the line at the head is, in points.
pub const HEAD: f64 = 40.;
/// How high the strip is with the gap under it; a row of it, and the gap
/// between its two rows where it stacks them; the column's width under
/// which it does.
pub const STRIP: f64 = 38.;
const STRIP_ROW: f64 = 30.;
const STRIP_GAP: f64 = 6.;
const NARROW: f64 = 560.;
/// The rail's marks: how far apart at most and at least, how wide.
const MARK_GAP: f64 = 14.;
const MARK_LEAST: f64 = 5.;
const MARK_WIDE: f64 = 18.;
/// How far from the rail a press still reaches it.
const MARK_REACH: f64 = 10.;
/// The cards: the one about the conversation, the rows of the strip's list.
const ABOUT_WIDE: f64 = 360.;
const WORK_ROW: f64 = 40.;
const PAD: f64 = 14.;
/// What the card says of the files at most before "Review All Changes".
const FILES_MOST: usize = 6;

/// What the window does for reading.
#[derive(Debug, Clone)]
pub enum Read {
    /// The menu of how much of the work shows, under a place.
    Steps(Rect),
    /// The head's "…": what can go on from the chat of a Terminal, under
    /// a place (0.30).
    More(u32, Rect),
    /// A new name for the conversation: its Terminal's.
    Rename(u32, String),
    /// The ways of copying a table: as Markdown, CSV, tab-separated.
    Table(std::rc::Rc<[String; 3]>),
}

/// A part of the head, the rail, the strip or the card.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    /// The name at the head: the card about the conversation.
    Title,
    /// How much of the work shows.
    Shows,
    /// The head's "…".
    More,
    /// The rail, at the person's message of a number.
    Mark(usize),
    /// The strip: the list of what goes on by itself.
    Strip,
    /// The strip's part of the plan: its list.
    Plan,
    /// A row of the list: its step, brought into view.
    Work(String),
    /// The Stop of a step that can be stopped alone.
    Halt(String),
    /// Stop All, under the list, where two or more can be stopped.
    HaltAll,
    /// The Copy under a table, in an answer.
    Table(std::rc::Rc<[String; 3]>),
    /// In the card: a new name, an address or a pull request, a file, all
    /// changes; and the rest of it, which does nothing.
    Rename,
    Open(String),
    File(String),
    Changes,
    Card,
}

impl Spot {
    /// Whether it belongs to a card that is open.
    fn in_card(&self) -> bool {
        matches!(self, Spot::Work(_) | Spot::Halt(_) | Spot::HaltAll | Spot::Rename | Spot::Open(_) | Spot::File(_) | Spot::Changes | Spot::Card)
    }
}

/// Where the card about the conversation was opened from: its name at the
/// head, or the ring of how full it is beside the field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    Head,
    Ring,
}

/// A message of the person on the rail: where its row is in the feed, and
/// whether the agent asked something in the turn it began.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub id: String,
    pub y: f64,
    pub asked: bool,
}

/// What goes on by itself: a sub-agent, or a command in the background.
#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub id: String,
    pub agent: bool,
    pub title: String,
    pub what: String,
    pub since: Option<f64>,
    pub stop: bool,
    /// It asks the person something now.
    pub asks: bool,
}

/// The plan of the turn that runs: each step's words and state, and the
/// step it is at.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub steps: Vec<(String, String)>,
    pub now: usize,
}

impl Plan {
    fn of(conv: &Conversation) -> Option<Plan> {
        let turn = conv.running()?.id.clone();
        let plan = conv.items.iter().rev().find(|i| i.kind == "plan" && i.turn.as_deref() == Some(turn.as_str()))?;
        let steps: Vec<(String, String)> = plan.j.arr("steps").iter().map(|s| (s.str("text").unwrap_or_default().to_owned(), s.str("state").unwrap_or_default().to_owned())).collect();
        if steps.is_empty() {
            return None;
        }
        let now = steps.iter().position(|s| s.1 == "doing").or_else(|| steps.iter().position(|s| s.1 != "done")).unwrap_or(steps.len() - 1);
        Some(Plan { steps, now })
    }

    fn done(&self) -> bool {
        self.steps.iter().all(|s| s.1 == "done")
    }

    /// "2 of 4".
    fn count(&self) -> String {
        format!("{} of {}", if self.done() { self.steps.len() } else { self.now + 1 }, self.steps.len())
    }

    fn words(&self) -> &str {
        if self.done() { "All done" } else { self.steps.get(self.now).map_or("", |s| s.0.as_str()) }
    }
}

#[derive(Default)]
pub struct Reading {
    /// The conversation's name: its Terminal's, as the window last drew it.
    pub title: String,
    pub about: Option<Anchor>,
    /// The strip's list is open.
    pub listed: bool,
    pub hover: Option<Spot>,
    /// New words came while the view was away from the end.
    pub unseen: bool,
    pub marks: Vec<Said>,
    pub works: Vec<Work>,
    /// The plan of the turn that runs, and whether its list is open.
    pub plan: Option<Plan>,
    pub planned: bool,
    /// The name being written anew, in place of the name at the head.
    pub renaming: Option<TextField>,
    /// A step to bring into view once the feed's size is known.
    pub bring: Option<String>,
    /// Where the control of how much shows was last drawn, for its menu;
    /// where the caret of the name written anew was.
    pub shows_at: Option<Rect>,
    /// Where the head's "…" was drawn.
    pub more_at: Option<Rect>,
    pub caret: Option<Rect>,
}

impl Reading {
    /// Something was heard: what goes on is counted again; new words while
    /// the view is away from the end are told by "Jump to Latest".
    pub fn heard(&mut self, conv: &Conversation, follow: bool, renewed: bool) {
        self.works = works(conv);
        if self.works.is_empty() {
            self.listed = false;
        }
        self.plan = Plan::of(conv);
        if self.plan.is_none() {
            self.planned = false;
        }
        self.unseen = !follow && !renewed;
    }

    /// How high the strip is, in points, in a column `width` points wide:
    /// none with neither work nor a plan; one row, work at the left and the
    /// plan at the right; two in a narrow column.
    pub fn strip_height(&self, width: f64) -> f64 {
        match (!self.works.is_empty(), self.plan.is_some()) {
            (false, false) => 0.,
            (true, true) if width < NARROW => STRIP + STRIP_ROW + STRIP_GAP,
            _ => STRIP,
        }
    }

    /// The plan of the turn that runs stands in the strip (0.29), not over
    /// the field.
    pub fn holds_plan(&self) -> bool {
        true
    }

    /// Whether a card of its own is open: the one about the conversation,
    /// or a list of the strip's.
    pub fn card_open(&self) -> bool {
        self.about.is_some() || self.listed || self.planned
    }

    pub fn close(&mut self) {
        self.about = None;
        self.listed = false;
        self.planned = false;
    }

    pub fn toggle_about(&mut self, anchor: Anchor) {
        self.listed = false;
        self.about = if self.about == Some(anchor) { None } else { Some(anchor) };
    }
}

/// The person's messages in the feed, where their rows are.
pub fn marks(conv: &Conversation, built: &Built) -> Vec<Said> {
    // A turn with a question in it: the message that began it is marked.
    let mut asked = HashSet::new();
    let mut last: Option<&str> = None;
    for item in &conv.items {
        match item.kind.as_str() {
            "user" => last = Some(item.id.as_str()),
            "ask" => {
                if let Some(id) = last {
                    asked.insert(id);
                }
            }
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    built
        .rows
        .iter()
        .filter(|row| matches!(row.body, Body::Bubble { .. }) && seen.insert(row.id.as_str()))
        .map(|row| Said { id: row.id.clone(), y: row.y, asked: asked.contains(row.id.as_str()) })
        .collect()
}

/// What goes on by itself now: sub-agents at work and steps in the
/// background, in the order they began.
pub fn works(conv: &Conversation) -> Vec<Work> {
    let open: HashSet<&str> = conv.items.iter().filter(|i| i.kind == "ask" && i.str("state") == "open").filter_map(|i| i.j.str("in")).collect();
    conv.items
        .iter()
        .filter(|item| item.kind == "step" && item.inside.is_none() && item.str("state") == "doing")
        .filter(|item| item.j.flag("background") || item.str("verb") == "agent")
        .map(|item| Work {
            id: item.id.clone(),
            agent: item.str("verb") == "agent",
            title: item.str("title").to_owned(),
            what: item.j.str("short").filter(|s| !s.is_empty()).unwrap_or(item.str("what")).lines().next().unwrap_or_default().to_owned(),
            since: item.j.num("began").filter(|b| *b > 1e12).or_else(|| conv.doing_since.get(&item.id).copied()),
            stop: item.j.flag("stop"),
            asks: open.contains(item.id.as_str()),
        })
        .collect()
}

/// "2 agents · 1 shell": what goes on, counted.
pub fn counted(works: &[Work]) -> String {
    let agents = works.iter().filter(|w| w.agent).count();
    let shells = works.len() - agents;
    let mut parts = Vec::new();
    if agents > 0 {
        parts.push(format!("{agents} {}", if agents == 1 { "agent" } else { "agents" }));
    }
    if shells > 0 {
        parts.push(format!("{shells} {}", if shells == 1 { "shell" } else { "shells" }));
    }
    parts.join(" · ")
}

/// Where the rail's marks are: the rail, and each mark's place down it, in
/// pixels, with the messages it stands for. None where there is no room
/// for one, or fewer than two messages.
struct Rail {
    rect: Rect,
    /// Each mark: its y, the first message it stands for and how many.
    marks: Vec<(i32, usize, usize)>,
}

fn rail(frame: &Frame, count: usize) -> Option<Rail> {
    let right = frame.area.x + frame.area.width;
    let gutter = right - (frame.column.x + frame.column.width);
    if count < 2 || gutter < frame.px(18.) || frame.feed.height < frame.px(160.) {
        return None;
    }
    let room = f64::from(frame.feed.height) / frame.scale - 120.;
    let height = ((count.min(12) - 1) as f64 * MARK_GAP).min(room).max(8.);
    // At most twelve marks (0.30), so that it never reads as a scrollbar.
    let shown = ((height / MARK_LEAST).floor() as usize + 1).clamp(2, count).min(12);
    let top = frame.feed.y + (frame.feed.height - frame.px(height)) / 2;
    let x = frame.column.x + frame.column.width + (gutter - frame.px(MARK_WIDE)) / 2;
    let rect = Rect { x, y: top, width: frame.px(MARK_WIDE), height: frame.px(height) };
    let mut marks: Vec<(i32, usize, usize)> = Vec::with_capacity(shown);
    for n in 0..count {
        let k = if shown >= count { n } else { ((n as f64 / (count - 1) as f64) * (shown - 1) as f64).round() as usize };
        let y = top + frame.px(height * k as f64 / (shown - 1) as f64);
        match marks.last_mut() {
            Some(last) if last.0 == y => last.2 += 1,
            _ => marks.push((y, n, 1)),
        }
    }
    Some(Rail { rect, marks })
}

/// The rows of the strip's list, each with its Stop.
type WorkRows = Vec<(Rect, Option<Rect>)>;

/// One line of the card about the conversation.
enum Line {
    Title,
    Who(Icon, String, String),
    Pair(&'static str, String),
    Fill(f64),
    Section(String),
    Running { id: String, what: String, address: Option<String>, stop: bool },
    Pull(String, String),
    File(String, f64, f64),
    More(String),
    Rule,
}

impl Line {
    fn height(&self) -> f64 {
        match self {
            Line::Title => 34.,
            Line::Who(..) => 26.,
            Line::Pair(..) => 24.,
            Line::Fill(_) => 12.,
            Line::Section(_) => 28.,
            Line::Running { .. } => 32.,
            Line::Pull(..) | Line::File(..) => 26.,
            Line::More(_) => 30.,
            Line::Rule => 13.,
        }
    }
}

/// A folder with the home folder as ~, where it is this computer's.
fn homely(folder: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && folder.starts_with(&home) && folder[home.len()..].starts_with('/') => format!("~{}", &folder[home.len()..]),
        _ => folder.to_owned(),
    }
}

/// How far the agent's plan is: "2 of 5 done · Write the tests", the step
/// on now after it, or "All 5 done".
fn plan(conv: &Conversation) -> Option<String> {
    let plan = conv.items.iter().rfind(|i| i.kind == "plan")?;
    let steps = plan.j.arr("steps");
    if steps.is_empty() {
        return None;
    }
    let done = steps.iter().filter(|s| s.str("state") == Some("done")).count();
    if done == steps.len() {
        return Some(format!("All {done} done"));
    }
    let now = steps.iter().find(|s| s.str("state") == Some("doing")).and_then(|s| s.str("text")).map(|t| t.lines().next().unwrap_or_default().trim());
    Some(match now.filter(|t| !t.is_empty()) {
        Some(now) => format!("{done} of {} done · {now}", steps.len()),
        None => format!("{done} of {} done", steps.len()),
    })
}

/// "1.2M", "45K": a count of tokens, short.
fn short(n: f64) -> String {
    match n {
        n if n >= 999_500. => format!("{}M", (n / 100_000.).round() / 10.),
        n if n >= 1000. => format!("{}K", (n / 1000.).round()),
        n => format!("{}", n.round()),
    }
}

/// An address a command printed that a browser opens: of this computer.
fn address(out: &str) -> Option<String> {
    for start in ["http://localhost:", "http://127.0.0.1:", "http://0.0.0.0:", "http://[::1]:", "https://localhost:"] {
        if let Some(at) = out.rfind(start) {
            let rest = &out[at..];
            let end = rest.find(|c: char| c.is_whitespace() || "\"'<>)]".contains(c)).unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ';']);
            return Some(url.replace("0.0.0.0", "localhost"));
        }
    }
    None
}

/// The last pull request a command of the conversation told of: its
/// number and address.
fn pull(conv: &Conversation) -> Option<(String, String)> {
    conv.items.iter().rev().filter(|i| i.kind == "step" && i.str("verb") == "run").find_map(|item| {
        let out = item.str("out");
        let at = out.rfind("https://github.com/")?;
        let rest = &out[at..];
        let end = rest.find(|c: char| c.is_whitespace() || "\"'<>)]".contains(c)).unwrap_or(rest.len());
        let url = &rest[..end];
        let (head, number) = url.rsplit_once("/pull/")?;
        let number: String = number.chars().take_while(char::is_ascii_digit).collect();
        (!number.is_empty() && head.matches('/').count() == 4).then(|| (number.clone(), format!("{head}/pull/{number}")))
    })
}

/// The files the conversation changed, by its steps: each with the lines
/// it added and took away, the latest first.
fn files(conv: &Conversation) -> Vec<(String, f64, f64)> {
    let mut all: Vec<(String, f64, f64)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for item in conv.items.iter().filter(|i| i.kind == "step" && i.str("verb") == "edit" && i.str("state") == "done") {
        let path = item.str("what").lines().next().unwrap_or_default().trim();
        if path.is_empty() || path.contains(' ') && !path.contains('/') {
            continue;
        }
        let (add, del) = (item.j.num("add").unwrap_or(0.), item.j.num("del").unwrap_or(0.));
        match at.get(path) {
            Some(&k) => {
                all[k].1 += add;
                all[k].2 += del;
            }
            None => {
                at.insert(path.to_owned(), all.len());
                all.push((path.to_owned(), add, del));
            }
        }
    }
    all.reverse();
    all
}

/// The shown value of an option the agent tells of: the model, its effort.
fn shown(state: &J, id: &str) -> Option<String> {
    state.arr("options").iter().find(|o| o.str("id") == Some(id)).and_then(|o| o.str("shown").or(o.str("value"))).filter(|s| !s.is_empty()).map(str::to_owned)
}

impl Talk {
    /// The card's lines, as the conversation stands.
    fn about_lines(&self) -> Vec<Line> {
        let state = &self.conv.state;
        let mut lines = vec![Line::Title];
        let agent = self.conv.hello.str("agent").unwrap_or_default();
        let account = self.held_by.as_ref().map(|h| h.account.clone()).unwrap_or_default();
        lines.push(Line::Who(Icon::agent(agent), self.conv.agent_name().to_owned(), account));
        let model = match (shown(state, "model"), shown(state, "effort")) {
            (Some(model), Some(effort)) => Some(format!("{model} · {effort}")),
            (model, _) => model,
        };
        if let Some(model) = model {
            lines.push(Line::Pair("Model", model));
        }
        if let Some(folder) = self.conv.hello.str("folder").filter(|f| !f.is_empty()) {
            lines.push(Line::Pair("Folder", homely(folder)));
        }
        if let Some(plan) = plan(&self.conv) {
            lines.push(Line::Pair("Plan", plan));
        }
        if let Some(context) = state.get("context")
            && let (Some(used), Some(of)) = (context.num("used"), context.num("of"))
            && used > 0.
            && of > 0.
        {
            lines.push(Line::Pair("Context", super::composer::fullness(used, of)));
            lines.push(Line::Fill((used / of).clamp(0., 1.)));
        }
        if let Some(usage) = state.get("usage") {
            let n = |k: &str| usage.num(k).filter(|v| v.is_finite() && *v > 0.);
            let mut said = Vec::new();
            if let Some(input) = n("input") {
                said.push(format!("{} in", short(input)));
            }
            if let Some(cached) = n("cached") {
                said.push(format!("{} cached", short(cached)));
            }
            if let Some(output) = n("output") {
                said.push(format!("{} out", short(output)));
            }
            if !said.is_empty() {
                lines.push(Line::Pair("Tokens used", said.join(" · ")));
            }
            if let Some(cost) = usage.num("cost").filter(|c| c.is_finite() && *c >= 0.) {
                lines.push(Line::Pair("Cost, as the agent counts it", format!("${cost:.2}")));
            }
        }
        let running: Vec<&Item> = self.conv.items.iter().filter(|i| i.kind == "step" && i.inside.is_none() && i.str("verb") == "run" && i.str("state") == "doing" && i.j.flag("background")).collect();
        if !running.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Section("Running".into()));
            for item in running {
                let what = item.j.str("short").filter(|s| !s.is_empty()).unwrap_or(item.str("what")).lines().next().unwrap_or_default().to_owned();
                lines.push(Line::Running { id: item.id.clone(), what, address: address(item.str("out")), stop: item.j.flag("stop") });
            }
        }
        if let Some((number, url)) = pull(&self.conv) {
            lines.push(Line::Rule);
            lines.push(Line::Pull(number, url));
        }
        let files = files(&self.conv);
        if !files.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Section(format!("Files changed · {}", files.len())));
            let more = files.len() > FILES_MOST;
            for (path, add, del) in files.into_iter().take(FILES_MOST) {
                lines.push(Line::File(path, add, del));
            }
            lines.push(Line::More(if more { "Review All Changes".into() } else { "Review Changes".into() }));
        }
        lines
    }

    /// The card about the conversation: where it is, and each line's place,
    /// in pixels.
    fn about_place(&self, frame: &Frame, lines: &[Line]) -> Option<(Rect, Vec<Rect>)> {
        let anchor = self.reading.about?;
        let width = frame.px(ABOUT_WIDE).min(frame.column.width);
        let pad = frame.px(PAD);
        let most = frame.dock.y + frame.dock.height - frame.head.y - frame.px(24.);
        let mut y = pad - frame.px(4.);
        let mut places = Vec::with_capacity(lines.len());
        for line in lines {
            let h = frame.px(line.height());
            if y + h + pad > most {
                break;
            }
            places.push(Rect { x: pad, y, width: width - 2 * pad, height: h });
            y += h;
        }
        let height = y + pad - frame.px(2.);
        let (x, top) = match anchor {
            Anchor::Head => (frame.column.x, frame.head.y + frame.head.height.max(frame.px(8.))),
            Anchor::Ring => (frame.column.x + frame.column.width - width, frame.dock.y + frame.px(6.) - height),
        };
        let card = Rect { x, y: top.max(frame.area.y + frame.px(8.)), width, height };
        Some((card, places.into_iter().map(|r| Rect { x: card.x + r.x, y: card.y + r.y, ..r }).collect()))
    }

    /// The strip's parts: what goes on by itself, and the plan; side by
    /// side, or stacked where the strip has two rows.
    fn strip_parts(&self, frame: &Frame) -> (Option<Rect>, Option<Rect>) {
        if frame.strip.height == 0 {
            return (None, None);
        }
        let row = Rect { height: frame.px(STRIP_ROW), ..frame.strip };
        match (!self.reading.works.is_empty(), self.reading.plan.is_some()) {
            (true, true) if frame.strip.height >= frame.px(STRIP + STRIP_ROW) => (Some(row), Some(Rect { y: row.y + row.height + frame.px(STRIP_GAP), ..row })),
            (true, true) => {
                // The work as wide as its words, within two fifths.
                let said = counted(&self.reading.works);
                let asks = if self.reading.works.iter().any(|w| w.asks) { 84. } else { 0. };
                let natural = frame.px(34. + Style::Tab.wide(&said) + 64. + asks + 30.);
                let left = natural.clamp(frame.px(180.), row.width * 2 / 5);
                (Some(Rect { width: left, ..row }), Some(Rect { x: row.x + left, width: row.width - left, ..row }))
            }
            (true, false) => (Some(row), None),
            (false, true) => (None, Some(row)),
            (false, false) => (None, None),
        }
    }

    /// The plan's list over the strip, and each step's row.
    fn plan_place(&self, frame: &Frame) -> Option<(Rect, Vec<Rect>)> {
        let plan = self.reading.plan.as_ref().filter(|_| self.reading.planned && frame.strip.height > 0)?;
        let pad = frame.px(9.);
        let each = frame.px(28.);
        let room = (frame.strip.y - frame.feed.y - frame.px(16.) - 2 * pad).max(each);
        let n = (plan.steps.len() as i32).min(room / each).max(1);
        let height = each * n + 2 * pad;
        let card = Rect { x: frame.column.x, y: frame.strip.y - height - frame.px(6.), width: frame.column.width, height };
        let rows = (0..n).map(|k| Rect { x: card.x + frame.px(14.), y: card.y + pad + each * k, width: card.width - frame.px(28.), height: each }).collect();
        Some((card, rows))
    }

    /// The strip's list: its card, and each row with its Stop.
    fn list_place(&self, frame: &Frame) -> Option<(Rect, WorkRows, Option<Rect>)> {
        if !self.reading.listed || frame.strip.height == 0 {
            return None;
        }
        let n = self.reading.works.len().min(8);
        let pad = frame.px(6.);
        let all = self.reading.works.iter().filter(|w| w.stop).count() >= 2;
        let height = frame.px(WORK_ROW) * (n + usize::from(all)) as i32 + 2 * pad;
        let card = Rect { x: frame.column.x, y: frame.strip.y - height - frame.px(6.), width: frame.column.width, height };
        let rows = (0..n)
            .map(|k| {
                let row = Rect { x: card.x + pad, y: card.y + pad + frame.px(WORK_ROW) * k as i32, width: card.width - 2 * pad, height: frame.px(WORK_ROW) };
                let stop = self.reading.works[k].stop.then(|| Rect { x: row.x + row.width - frame.px(62.), y: row.y + (row.height - frame.px(24.)) / 2, width: frame.px(54.), height: frame.px(24.) });
                (row, stop)
            })
            .collect();
        let all = all.then(|| {
            let y = card.y + pad + frame.px(WORK_ROW) * n as i32 + (frame.px(WORK_ROW) - frame.px(24.)) / 2;
            Rect { x: card.x + card.width - pad - frame.px(78.), y, width: frame.px(70.), height: frame.px(24.) }
        });
        Some((card, rows, all))
    }

    /// Whether the head offers "…": a whole turn to go on from in a chat
    /// that is no side question, or a Terminal to go on in.
    fn more_offered(&self) -> bool {
        let answered = self.conv.items.iter().any(|i| i.kind == "turn" && i.j.get("end").is_some()) && super::takeback::side_of(&self.conv).is_none();
        answered || crate::chat::goes_on_in_terminal(self.conv.hello.str("agent").unwrap_or_default())
    }

    /// The head's parts: the name, how much shows, and "…" where it is
    /// offered.
    fn head_place(&self, frame: &Frame) -> Option<(Rect, Rect, Option<Rect>)> {
        if frame.head.height == 0 {
            return None;
        }
        let y = frame.head.y + (frame.head.height - frame.px(26.)) / 2;
        let more = self.more_offered().then(|| Rect { x: frame.column.x + frame.column.width - frame.px(26.), y, width: frame.px(26.), height: frame.px(26.) });
        let end = more.map_or(frame.column.x + frame.column.width, |m| m.x - frame.px(4.));
        let words = self.reading_shows().name();
        let shows_wide = frame.px(Style::Note.wide(words) + 50.);
        let shows = Rect { x: end - shows_wide, y, width: shows_wide, height: frame.px(26.) };
        let title_wide = frame.px(Style::Tab.wide(&self.reading.title) + 30.).min(shows.x - frame.column.x - frame.px(16.)).max(frame.px(80.));
        let title = Rect { x: frame.column.x - frame.px(8.), y: shows.y, width: title_wide, height: shows.height };
        Some((title, shows, more))
    }

    fn reading_shows(&self) -> crate::settings::Steps {
        self.opened.shows
    }

    /// What of these is at a point, in pixels.
    pub(super) fn read_at(&mut self, frame: &Frame, x: f64, y: f64) -> Option<Spot> {
        let has = |r: Rect| r.contains(x, y);
        if self.reading.about.is_some() {
            let lines = self.about_lines();
            if let Some((card, places)) = self.about_place(frame, &lines)
                && has(card)
            {
                for (line, r) in lines.iter().zip(&places) {
                    if !has(*r) {
                        continue;
                    }
                    return Some(match line {
                        Line::Title if x >= f64::from(r.x + r.width - frame.px(30.)) => Spot::Rename,
                        Line::Running { id, address, stop, .. } => {
                            let right = f64::from(r.x + r.width);
                            if *stop && x >= right - f64::from(frame.px(54.)) {
                                Spot::Halt(id.clone())
                            } else if let Some(url) = address.as_ref().filter(|_| x >= right - f64::from(frame.px(if *stop { 112. } else { 54. }))) {
                                Spot::Open(url.clone())
                            } else {
                                Spot::Card
                            }
                        }
                        Line::Pull(_, url) => Spot::Open(url.clone()),
                        Line::File(path, ..) => Spot::File(path.clone()),
                        Line::More(_) => Spot::Changes,
                        _ => Spot::Card,
                    });
                }
                return Some(Spot::Card);
            }
        }
        if let Some((card, rows, all)) = self.list_place(frame)
            && has(card)
        {
            if all.is_some_and(has) {
                return Some(Spot::HaltAll);
            }
            for (k, (row, stop)) in rows.iter().enumerate() {
                let Some(work) = self.reading.works.get(k) else { break };
                if stop.is_some_and(has) {
                    return Some(Spot::Halt(work.id.clone()));
                }
                if has(*row) {
                    return Some(Spot::Work(work.id.clone()));
                }
            }
            return Some(Spot::Card);
        }
        if let Some((card, _)) = self.plan_place(frame)
            && has(card)
        {
            return Some(Spot::Card);
        }
        let (work, plan) = self.strip_parts(frame);
        if work.is_some_and(has) {
            return Some(Spot::Strip);
        }
        if plan.is_some_and(has) {
            return Some(Spot::Plan);
        }
        if let Some((title, shows, more)) = self.head_place(frame) {
            if has(title) && self.reading.renaming.is_none() {
                return Some(Spot::Title);
            }
            if has(shows) {
                return Some(Spot::Shows);
            }
            if more.is_some_and(has) {
                return Some(Spot::More);
            }
        }
        if let Some(rail) = rail(frame, self.reading.marks.len()) {
            let reach = frame.px(MARK_REACH);
            let wide = Rect { x: rail.rect.x - reach, y: rail.rect.y - reach, width: rail.rect.width + 2 * reach, height: rail.rect.height + 2 * reach };
            if has(wide) {
                // The nearest mark, and the first message it stands for.
                let near = rail.marks.iter().min_by_key(|(my, ..)| (f64::from(*my) - y).abs() as i64)?;
                return Some(Spot::Mark(near.1));
            }
        }
        None
    }

    /// Does what a press on a spot does.
    pub(super) fn read_press(&mut self, spot: &Spot) {
        match spot {
            Spot::Title => self.reading.toggle_about(Anchor::Head),
            Spot::Shows => {
                self.reading.close();
                if let Some(r) = self.reading_head_rect() {
                    self.wants.push(Want::Reading(Read::Steps(r)));
                }
            }
            Spot::More => {
                self.reading.close();
                if let Some(r) = self.reading.more_at {
                    self.wants.push(Want::Reading(Read::More(self.terminal, r)));
                }
            }
            Spot::Mark(n) => {
                if let Some(said) = self.reading.marks.get(*n) {
                    let y = said.y;
                    self.show_at(y);
                }
            }
            Spot::Strip => {
                self.reading.about = None;
                self.reading.planned = false;
                self.reading.listed = !self.reading.listed;
            }
            Spot::Plan => {
                self.reading.about = None;
                self.reading.listed = false;
                self.reading.planned = !self.reading.planned;
            }
            Spot::Work(id) => {
                self.reading.listed = false;
                self.opened.steps.insert(id.clone());
                self.opened.rev += 1;
                self.reading.bring = Some(id.clone());
            }
            Spot::Halt(id) => {
                self.ask(J::obj().with("do", "act").with("id", id.as_str()).with("action", "stop"));
            }
            Spot::HaltAll => {
                let ids: Vec<String> = self.reading.works.iter().filter(|w| w.stop).map(|w| w.id.clone()).collect();
                for id in ids {
                    self.ask(J::obj().with("do", "act").with("id", id.as_str()).with("action", "stop"));
                }
            }
            Spot::Rename => self.start_renaming(),
            Spot::Open(url) => self.wants.push(Want::Open(url.clone())),
            Spot::File(path) => {
                self.reading.about = None;
                self.wants.push(Want::File(self.terminal, path.clone(), 1));
            }
            Spot::Changes => {
                self.reading.about = None;
                self.wants.push(Want::Changes);
            }
            Spot::Table(copies) => self.wants.push(Want::Reading(Read::Table(copies.clone()))),
            Spot::Card => {}
        }
    }

    /// Where the head's control of how much shows was last drawn: the menu
    /// opens under it.
    fn reading_head_rect(&self) -> Option<Rect> {
        self.reading.shows_at
    }

    /// The name is written anew in its place, all of it selected.
    pub(super) fn start_renaming(&mut self) {
        self.reading.close();
        self.reading.renaming = Some(TextField::new(self.reading.title.clone(), true));
    }

    /// A key while the name is written anew: Return keeps it, Escape
    /// leaves it as it was.
    pub(super) fn rename_key(&mut self, view: desktop::window::View, key: &desktop::window::Key) {
        let Some(field) = &mut self.reading.renaming else { return };
        match key.code {
            0x35 => self.reading.renaming = None,
            0x24 | 0x4c => self.keep_renaming(),
            _ => {
                field.edit_key(view, key);
            }
        }
    }

    pub(super) fn rename_type(&mut self, text: &str) {
        if let Some(field) = &mut self.reading.renaming {
            field.insert(text, false);
        }
    }

    /// What is written is the name, unless it says nothing new.
    pub(super) fn keep_renaming(&mut self) {
        let Some(field) = self.reading.renaming.take() else { return };
        let name = field.value.trim().to_owned();
        // An emptied name leaves the name as it was.
        if !name.is_empty() && name != self.reading.title {
            self.reading.title = name.clone();
            self.wants.push(Want::Reading(Read::Rename(self.terminal, name)));
        }
    }

    /// The message before the one at the top of the view, or after it.
    pub(super) fn step_message(&mut self, later: bool) -> bool {
        let top = self.top + 13.;
        let marks = &self.reading.marks;
        let target = if later { marks.iter().find(|m| m.y > top) } else { marks.iter().rev().find(|m| m.y < top - 2.) };
        match target.map(|m| m.y) {
            Some(y) => {
                self.show_at(y);
                true
            }
            // Past the last message, the end.
            None if later => {
                self.follow_end();
                true
            }
            None => false,
        }
    }

    /// The round button to the end, or "Jump to Latest" when new words
    /// came meanwhile.
    pub(super) fn jump(&self, frame: &Frame) -> Rect {
        if !self.reading.unseen {
            return super::view::jump(frame);
        }
        let width = frame.px(Style::Note.wide("Jump to Latest") + 44.);
        let height = frame.px(32.);
        Rect { x: frame.column.x + (frame.column.width - width) / 2, y: frame.feed.y + frame.feed.height - height - frame.px(10.), width, height }
    }

    pub(super) fn paint_jump(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        let r = self.jump(frame);
        let c = &t.chrome;
        if !self.reading.unseen {
            card::small(r, 17., frame.scale, t, p.marks);
            p.sized(r, Icon::Down, 16., c.label);
            return;
        }
        card::small(r, 16., frame.scale, t, p.marks);
        let icon = Rect { x: r.x + p.px(12.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
        p.sized(icon, Icon::Down, 14., t.accent());
        p.text(Rect { x: icon.x + p.px(20.), width: r.width - p.px(40.), ..r }, "Jump to Latest", Style::Note, Align::Start, c.label);
    }

    /// The head, the rail and the strip: drawn with the feed.
    pub(super) fn paint_reading(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, spin: u8) {
        let c = &t.chrome;
        let hover = self.reading.hover.clone();
        self.reading.shows_at = None;
        self.reading.more_at = None;
        if let Some((title, shows, more)) = self.head_place(frame) {
            // Words that scroll under it fade out at its foot.
            p.fill(Rect { height: frame.head.height, ..frame.head }, 0., tint(t.background, 0xff));
            let band = Rect { y: frame.head.y + frame.head.height, height: p.px(10.), ..frame.head };
            for k in 0..5 {
                let (from, to) = (band.y + band.height * k / 5, band.y + band.height * (k + 1) / 5);
                p.fill(Rect { y: from, height: to - from, ..band }, 0., tint(t.background, (0xc0 - k * 0x26) as u8));
            }
            if let Some(field) = &self.reading.renaming {
                let r = Rect { x: title.x, y: title.y, width: (frame.column.x + frame.column.width - p.px(180.) - title.x).max(p.px(120.)), height: title.height };
                card::ring(p, r, 7., t);
                let inner = Rect { x: r.x + p.px(8.), width: r.width - p.px(16.), ..r };
                self.reading.caret = field.paint_in(Style::Tab, p, t, inner, true, "Name");
            } else {
                self.reading.caret = None;
                if hover == Some(Spot::Title) || self.reading.about == Some(Anchor::Head) {
                    p.fill(title, 7., c.hover);
                }
                let words = Rect { x: title.x + p.px(8.), width: title.width - p.px(28.), ..title };
                let name = if self.reading.title.is_empty() { self.conv.agent_name() } else { self.reading.title.as_str() };
                p.text(words, name, Style::Tab, Align::Start, c.label);
                let wide = p.px(Style::Tab.wide(name)).min(words.width);
                p.sized(Rect { x: words.x + wide + p.px(4.), y: title.y + (title.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) }, Icon::Down, 11., c.tertiary);
            }
            if hover == Some(Spot::Shows) {
                p.fill(shows, 7., c.hover);
            }
            let eye = Rect { x: shows.x + p.px(8.), y: shows.y + (shows.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
            p.sized(eye, Icon::Eye, 13., c.secondary);
            let words = self.reading_shows().name();
            p.text(Rect { x: eye.x + p.px(20.), width: shows.width - p.px(46.) + 2, ..shows }, words, Style::Note, Align::Start, c.secondary);
            p.sized(Rect { x: shows.x + shows.width - p.px(20.), y: eye.y, width: p.px(14.), height: p.px(16.) }, Icon::Down, 11., c.tertiary);
            self.reading.shows_at = Some(shows);
            if let Some(more) = more {
                if hover == Some(Spot::More) {
                    p.fill(more, 7., c.hover);
                }
                p.sized(more, Icon::More, 14., c.secondary);
                self.reading.more_at = Some(more);
            }
        }
        if let Some(rail) = rail(frame, self.reading.marks.len()) {
            self.paint_rail(frame, p, t, &rail);
        }
        let (work, plan) = self.strip_parts(frame);
        // One slab for both parts side by side, a hairline between them.
        let slab = |p: &mut Paint<'_, '_>, r: Rect| {
            p.fill(Rect { x: r.x - 1, y: r.y - 1, width: r.width + 2, height: r.height + 2 }, 10., c.edge);
            p.fill(r, 10., tint(super::view::composer_face(t), 0xff));
        };
        match (work, plan) {
            (Some(w), Some(l)) if w.y == l.y => {
                slab(p, Rect { width: l.x + l.width - w.x, ..w });
                p.fill(Rect { x: l.x, y: l.y + p.px(7.), width: p.px(1.).max(1), height: l.height - p.px(14.) }, 0., c.edge);
            }
            _ => {
                for r in [work, plan].into_iter().flatten() {
                    slab(p, r);
                }
            }
        }
        if let Some(r) = work {
            if hover == Some(Spot::Strip) || self.reading.listed {
                p.fill(r, 10., c.hover);
            }
            let icon = Rect { x: r.x + p.px(10.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
            p.sized(icon, Icon::Spinner(spin), 14., t.accent());
            let said = counted(&self.reading.works);
            let x = icon.x + p.px(24.);
            let right = r.x + r.width - p.px(30.);
            p.text(Rect { x, width: (right - x).max(0), ..r }, &said, Style::Tab, Align::Start, c.label);
            let mut x = x + p.px(Style::Tab.wide(&said) + 8.);
            let now = crate::chat::js::now_ms();
            if let Some(since) = self.reading.works.iter().filter_map(|w| w.since).reduce(f64::min).filter(|s| now - s >= 1000.) {
                let time = took(now - since);
                p.text(Rect { x, width: (right - x).max(0), ..r }, &time, Style::Note, Align::Start, c.tertiary);
                x += p.px(Style::Note.wide(&time) + 8.);
            }
            if self.reading.works.iter().any(|w| w.asks) {
                let words = "Asks you";
                let wide = p.px(Style::Note.wide(words) + 16.);
                if x + wide <= right {
                    let badge = Rect { x: right - wide, y: r.y + (r.height - p.px(20.)) / 2, width: wide, height: p.px(20.) };
                    p.fill(badge, 10., tint(c.status[2], 0x30));
                    p.text(badge, words, Style::Note, Align::Center, c.status[2]);
                }
            }
            let chevron = Rect { x: r.x + r.width - p.px(26.), y: icon.y, width: p.px(16.), height: p.px(16.) };
            p.sized(chevron, if self.reading.listed { Icon::Down } else { Icon::Up }, 12., c.tertiary);
        }
        if let (Some(r), Some(plan)) = (plan, &self.reading.plan) {
            if hover == Some(Spot::Plan) || self.reading.planned {
                p.fill(r, 10., c.hover);
            }
            let icon = Rect { x: r.x + p.px(12.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
            if plan.done() {
                p.sized(icon, Icon::Complete, 14., c.tertiary);
            } else {
                p.sized(icon, Icon::Spinner(spin), 14., t.accent());
            }
            let count = plan.count();
            let cw = p.px(Style::Figure.wide(&count) + 2.);
            let right = r.x + r.width - p.px(30.);
            let x = icon.x + p.px(24.);
            p.text(Rect { x, width: (right - cw - p.px(10.) - x).max(0), ..r }, plan.words(), Style::Tab, Align::Start, c.label);
            p.text(Rect { x: right - cw, width: cw, ..r }, &count, Style::Figure, Align::Start, c.tertiary);
            let chevron = Rect { x: r.x + r.width - p.px(26.), y: icon.y, width: p.px(16.), height: p.px(16.) };
            p.sized(chevron, if self.reading.planned { Icon::Down } else { Icon::Up }, 12., c.tertiary);
        }
    }

    fn paint_rail(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, rail: &Rail) {
        let c = &t.chrome;
        let hovered = match &self.reading.hover {
            Some(Spot::Mark(n)) => rail.marks.iter().position(|(_, first, count)| (*first..first + count).contains(n)),
            _ => None,
        };
        let (from, to) = (self.top, self.top + f64::from(frame.feed.height) / frame.scale);
        for (k, (y, first, count)) in rail.marks.iter().enumerate() {
            let said = &self.reading.marks[*first..first + count];
            let near = hovered.map(|h| h.abs_diff(k));
            let wide = MARK_WIDE * match near {
                Some(0) => 1.,
                Some(1) => 0.8,
                _ => 0.6,
            };
            let in_view = said.iter().any(|s| s.y >= from - 4. && s.y <= to);
            let asked = said.iter().any(|s| s.asked);
            let color = match (asked, near, in_view) {
                (true, ..) => tint(c.status[2], if near == Some(0) || in_view { 0xff } else { 0xb0 }),
                (_, Some(0), _) => tint(c.label, 0xe0),
                (_, _, true) => tint(c.label, 0x90),
                _ => tint(c.label, 0x66),
            };
            let height = if asked { p.px(3.5) } else { p.px(2.5) };
            let width = p.px(wide);
            p.fill(Rect { x: rail.rect.x + rail.rect.width - width, y: y - height / 2, width, height }, 1., color);
        }
    }

    /// What lies over everything else of the chat: the rail's preview, the
    /// strip's list, the card about the conversation. Where the caret of the
    /// name written anew is.
    pub(super) fn paint_over(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, spin: u8) -> Option<Rect> {
        let c = &t.chrome;
        let scale = frame.scale;
        if let (Some(Spot::Mark(n)), Some(rail)) = (&self.reading.hover, rail(frame, self.reading.marks.len()))
            && let Some(said) = self.reading.marks.get(*n)
            && let Some(item) = self.conv.get(&said.id)
        {
            let y = rail.marks.iter().find(|(_, first, count)| (*first..first + count).contains(n)).map_or(rail.rect.y, |m| m.0);
            let width = p.px(320.).min(frame.column.width - p.px(20.));
            let reply = self.reply_to(&said.id);
            let height = p.px(if reply.is_some() { 64. } else { 40. });
            let card = Rect { x: rail.rect.x - width - p.px(10.), y: (y - height / 2).clamp(frame.feed.y + p.px(4.), frame.feed.y + frame.feed.height - height - p.px(4.)), width, height };
            card::small(card, 12., scale, t, p.marks);
            let (x, y, w, h) = (card.x + p.px(12.), card.y + p.px(8.), card.width - p.px(24.), p.px(22.));
            let line = |k: i32| Rect { x, y: y + h * k, width: w, height: h };
            let first = item.str("text").lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("A picture");
            p.text(line(0), first, Style::Body, Align::Start, c.label);
            if let Some(reply) = reply {
                p.text(line(1), &reply, Style::Note, Align::Start, if said.asked { c.status[2] } else { c.secondary });
            }
        }
        if let Some((card, rows, all)) = self.list_place(frame) {
            card::small(card, 12., scale, t, p.marks);
            if let Some(all) = all {
                let lit = self.reading.hover == Some(Spot::HaltAll);
                p.fill(all, 12., tint(c.label, if lit { 0x26 } else { 0x14 }));
                p.text(all, "Stop All", Style::Note, Align::Center, c.label);
            }
            let now = crate::chat::js::now_ms();
            for ((row, stop), work) in rows.iter().zip(&self.reading.works) {
                if self.reading.hover == Some(Spot::Work(work.id.clone())) {
                    p.fill(*row, 8., c.hover);
                }
                let icon = Rect { x: row.x + p.px(10.), y: row.y + (row.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(icon, Icon::Spinner(spin), 14., t.accent());
                let right = stop.map_or(row.x + row.width - p.px(8.), |s| s.x - p.px(8.));
                let time = work.since.filter(|s| now - s >= 1000.).map(|s| took(now - s));
                let time_wide = time.as_ref().map_or(0, |time| p.px(Style::Note.wide(time) + 10.));
                let x = icon.x + p.px(26.);
                let title_wide = p.px(Style::Tab.wide(&work.title) + 8.).min(right - time_wide - x);
                p.text(Rect { x, width: title_wide, ..*row }, &work.title, Style::Tab, Align::Start, c.label);
                let what = Rect { x: x + title_wide, width: (right - time_wide - x - title_wide).max(0), ..*row };
                p.text(what, &work.what, Style::Mono, Align::Start, c.secondary);
                if work.asks {
                    p.text(Rect { x: right - time_wide - p.px(70.), width: p.px(66.), ..*row }, "Asks you", Style::Note, Align::End, c.status[2]);
                }
                if let Some(time) = &time {
                    p.text(Rect { x: right - time_wide, width: time_wide, ..*row }, time, Style::Note, Align::End, c.tertiary);
                }
                if let Some(stop) = stop {
                    let lit = self.reading.hover == Some(Spot::Halt(work.id.clone()));
                    p.fill(*stop, 12., tint(c.label, if lit { 0x26 } else { 0x14 }));
                    p.text(*stop, "Stop", Style::Note, Align::Center, c.label);
                }
            }
        }
        if let (Some((card, rows)), Some(plan)) = (self.plan_place(frame), &self.reading.plan) {
            card::small(card, 12., scale, t, p.marks);
            for (row, (words, state)) in rows.iter().zip(&plan.steps) {
                let icon = Rect { x: row.x, y: row.y + (row.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                match state.as_str() {
                    "done" => p.sized(icon, Icon::Complete, 15., c.tertiary),
                    "doing" => p.sized(icon, Icon::Spinner(spin), 15., t.accent()),
                    _ => p.sized(icon, Icon::Dot, 15., c.tertiary),
                }
                p.text(Rect { x: row.x + p.px(26.), width: row.width - p.px(26.), ..*row }, words, Style::Quiet, Align::Start, if state == "done" { c.tertiary } else { c.label });
            }
        }
        let lines = if self.reading.about.is_some() { self.about_lines() } else { Vec::new() };
        if let Some((card, places)) = self.about_place(frame, &lines) {
            card::small(card, 14., scale, t, p.marks);
            p.marks.push(Mark::Clip(Some(card)));
            for (line, r) in lines.iter().zip(&places) {
                self.paint_line(line, *r, p, t, spin);
            }
            p.marks.push(Mark::Clip(None));
        }
        self.reading.caret.filter(|_| self.reading.renaming.is_some())
    }

    /// The first line of the answer to message `id`: what came after it
    /// first, in its turn.
    fn reply_to(&self, id: &str) -> Option<String> {
        let at = self.conv.items.iter().position(|i| i.id == id)?;
        let mut steps = 0;
        for item in self.conv.items.iter().skip(at + 1) {
            match item.kind.as_str() {
                "user" => break,
                "ask" => return Some(format!("Asked: {}", item.str("title"))),
                "text" if item.inside.is_none() => {
                    let line = item.str("text").lines().map(|l| l.trim().trim_start_matches(['#', '>', '-', '*', ' '])).find(|l| !l.is_empty())?;
                    return Some(if steps > 0 { format!("{} · {line}", super::feed::of_steps(steps)) } else { line.to_owned() });
                }
                "step" if item.inside.is_none() => steps += 1,
                _ => {}
            }
        }
        (steps > 0).then(|| super::feed::of_steps(steps))
    }

    fn paint_line(&self, line: &Line, r: Rect, p: &mut Paint<'_, '_>, t: &Theme, spin: u8) {
        let c = &t.chrome;
        let hover = self.reading.hover.as_ref();
        let right = |p: &Paint<'_, '_>, words: &str, style: Style| {
            let wide = p.px(style.wide(words) + 2.).min(r.width);
            Rect { x: r.x + r.width - wide, width: wide, ..r }
        };
        match line {
            Line::Title => {
                let name = if self.reading.title.is_empty() { self.conv.agent_name() } else { self.reading.title.as_str() };
                p.text(Rect { width: r.width - p.px(36.), ..r }, name, Style::Strong, Align::Start, c.label);
                let pencil = Rect { x: r.x + r.width - p.px(28.), y: r.y + (r.height - p.px(26.)) / 2, width: p.px(26.), height: p.px(26.) };
                if hover == Some(&Spot::Rename) {
                    p.fill(pencil, 7., c.hover);
                }
                p.sized(pencil, Icon::Pencil, 13., c.secondary);
            }
            Line::Who(icon, agent, account) => {
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, *icon, 14., c.label);
                let x = mark.x + p.px(24.);
                p.text(Rect { x, width: r.width - p.px(24.), ..r }, agent, Style::Tab, Align::Start, c.label);
                if !account.is_empty() {
                    let x = x + p.px(Style::Tab.wide(agent) + 8.);
                    p.text(Rect { x, width: r.x + r.width - x, ..r }, account, Style::Note, Align::Start, c.secondary);
                }
            }
            Line::Pair(caption, value) => {
                let place = right(p, value, Style::Note);
                p.text(Rect { width: place.x - r.x - p.px(8.), ..r }, caption, Style::Note, Align::Start, c.secondary);
                p.text(place, value, Style::Note, Align::End, c.label);
            }
            Line::Fill(part) => {
                let bar = Rect { x: r.x, y: r.y + p.px(3.), width: r.width, height: p.px(4.) };
                p.fill(bar, 2., tint(c.label, 0x1a));
                let tone = match part {
                    f if *f >= 0.95 => c.status[4],
                    f if *f >= 0.8 => c.status[2],
                    _ => t.accent(),
                };
                p.fill(Rect { width: ((f64::from(bar.width) * part).round() as i32).max(p.px(4.)), ..bar }, 2., tint(tone, 0xff));
            }
            Line::Section(words) => {
                p.text(Rect { y: r.y + p.px(4.), ..r }, words, Style::Note, Align::Start, c.tertiary);
            }
            Line::Running { id, what, address, stop } => {
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, Icon::Spinner(spin), 14., t.accent());
                let mut end = r.x + r.width;
                let button = |p: &mut Paint<'_, '_>, end: i32, words: &str, lit: bool| {
                    let b = Rect { x: end - p.px(50.), y: r.y + (r.height - p.px(24.)) / 2, width: p.px(50.), height: p.px(24.) };
                    p.fill(b, 12., tint(c.label, if lit { 0x26 } else { 0x14 }));
                    p.text(b, words, Style::Note, Align::Center, c.label);
                    b.x - p.px(6.)
                };
                if *stop {
                    end = button(p, end, "Stop", hover == Some(&Spot::Halt(id.clone())));
                }
                if let Some(url) = address {
                    end = button(p, end, "Open", hover == Some(&Spot::Open(url.clone())));
                }
                let x = mark.x + p.px(24.);
                let said = address.as_deref().map_or_else(|| what.clone(), |url| url.trim_start_matches("http://").trim_start_matches("https://").to_owned());
                let style = if address.is_some() { Style::Note } else { Style::Mono };
                p.text(Rect { x, width: end - x - p.px(4.), ..r }, &said, style, Align::Start, if address.is_some() { t.accent() } else { c.label });
            }
            Line::Pull(number, _) => {
                let lit = matches!(hover, Some(Spot::Open(_)));
                if lit {
                    p.fill(Rect { x: r.x - p.px(6.), width: r.width + p.px(12.), ..r }, 6., c.hover);
                }
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, Icon::PullRequest, 14., c.secondary);
                p.text(Rect { x: mark.x + p.px(24.), width: r.width - p.px(24.), ..r }, &format!("Pull request #{number}"), Style::Tab, Align::Start, t.accent());
            }
            Line::File(path, add, del) => {
                if hover == Some(&Spot::File(path.clone())) {
                    p.fill(Rect { x: r.x - p.px(6.), width: r.width + p.px(12.), ..r }, 6., c.hover);
                }
                let counts = format!("+{add} −{del}");
                let place = right(p, &counts, Style::Note);
                let added = format!("+{add}");
                let added_wide = p.px(Style::Note.wide(&added) + 4.);
                p.text(Rect { width: added_wide, ..place }, &added, Style::Note, Align::Start, c.status[3]);
                p.text(Rect { x: place.x + added_wide, width: place.width - added_wide, ..place }, &format!("−{del}"), Style::Note, Align::Start, c.status[4]);
                let name = path.rsplit('/').next().unwrap_or(path);
                let x = r.x;
                let name_wide = p.px(Style::Mono.wide(name) + 8.).min(place.x - x - p.px(8.));
                p.text(Rect { x, width: name_wide, ..r }, name, Style::Mono, Align::Start, c.label);
                if let Some((folder, _)) = path.rsplit_once('/') {
                    let x = x + name_wide;
                    p.text(Rect { x, width: (place.x - x - p.px(8.)).max(0), ..r }, folder, Style::Note, Align::Start, c.tertiary);
                }
            }
            Line::More(words) => {
                let lit = hover == Some(&Spot::Changes);
                let b = Rect { y: r.y + p.px(4.), height: r.height - p.px(6.), ..r };
                p.fill(b, 8., tint(c.label, if lit { 0x26 } else { 0x12 }));
                p.text(b, words, Style::Tab, Align::Center, c.label);
            }
            Line::Rule => {
                p.fill(Rect { y: r.y + r.height / 2, height: p.px(0.5).max(1), ..r }, 0., c.rule);
            }
        }
    }

    /// The head, the rail, the strip and the cards, in words.
    pub(super) fn describe_reading(&mut self, frame: &Frame, out: &mut String) {
        let id = self.terminal;
        if let Some((title, shows, more)) = self.head_place(frame) {
            if let Some(m) = more {
                let _ = writeln!(out, "talk-more {id} {} {} {} {}", m.x, m.y, m.width, m.height);
            }
            let renaming = self.reading.renaming.as_ref().map_or(String::new(), |f| format!(" renaming {}", f.value));
            let _ = writeln!(out, "talk-head {id} {} {} {} {} {}{renaming}", title.x, title.y, title.width, title.height, self.reading.title);
            let _ = writeln!(out, "talk-shows {id} {} {} {} {} {}", shows.x, shows.y, shows.width, shows.height, self.reading_shows().name());
        }
        if let Some(rail) = rail(frame, self.reading.marks.len()) {
            let top = self.top + 13.;
            let current = self.reading.marks.iter().rposition(|m| m.y <= top).map_or("none".to_owned(), |k| k.to_string());
            let _ = writeln!(out, "talk-rail {id} {} {} {} {} {} messages {} marks current {current}", rail.rect.x, rail.rect.y, rail.rect.width, rail.rect.height, self.reading.marks.len(), rail.marks.len());
            for (y, first, count) in &rail.marks {
                let said = &self.reading.marks[*first];
                let words: String = self.conv.get(&said.id).map_or("", |i| i.str("text")).chars().take(60).collect::<String>().replace('\n', " ");
                let asked = if self.reading.marks[*first..first + count].iter().any(|s| s.asked) { " asked" } else { "" };
                let _ = writeln!(out, "talk-mark {}/{first} {} {} {} {} {words}{asked}", said.id, rail.rect.x, y - frame.px(3.), rail.rect.width, frame.px(6.));
            }
        }
        let (work, plan) = self.strip_parts(frame);
        if let Some(r) = work {
            let _ = writeln!(out, "talk-strip {id} {} {} {} {} {}{}", r.x, r.y, r.width, r.height, counted(&self.reading.works), if self.reading.listed { " open" } else { "" });
        }
        if let (Some(r), Some(plan)) = (plan, &self.reading.plan) {
            let _ = writeln!(out, "talk-plan {id} {} {} {} {} {} · {}{}", r.x, r.y, r.width, r.height, plan.words(), plan.count(), if self.reading.planned { " open" } else { "" });
        }
        if let (Some((_, rows)), Some(plan)) = (self.plan_place(frame), &self.reading.plan) {
            for (k, (row, (words, state))) in rows.iter().zip(&plan.steps).enumerate() {
                let _ = writeln!(out, "talk-plan-step {id}/{} {} {} {} {} {state} {words}", k + 1, row.x, row.y, row.width, row.height);
            }
        }
        if let Some((_, rows, all)) = self.list_place(frame) {
            if let Some(a) = all {
                let _ = writeln!(out, "talk-work-stop-all {id} {} {} {} {}", a.x, a.y, a.width, a.height);
            }
            for ((row, stop), work) in rows.iter().zip(&self.reading.works) {
                let _ = writeln!(out, "talk-work {} {} {} {} {} {} {}{}", work.id, row.x, row.y, row.width, row.height, work.title, work.what, if work.asks { " asks" } else { "" });
                if let Some(s) = stop {
                    let _ = writeln!(out, "talk-work-stop {} {} {} {} {}", work.id, s.x, s.y, s.width, s.height);
                }
            }
        }
        let lines = if self.reading.about.is_some() { self.about_lines() } else { Vec::new() };
        if let Some((card, places)) = self.about_place(frame, &lines) {
            let _ = writeln!(out, "talk-about {id} {} {} {} {}", card.x, card.y, card.width, card.height);
            for (line, r) in lines.iter().zip(&places) {
                let said = match line {
                    Line::Title => format!("title {}", self.reading.title),
                    Line::Who(_, agent, account) => format!("agent {agent} {account}").trim_end().to_owned(),
                    Line::Pair(caption, value) => format!("pair {caption}: {value}"),
                    Line::Fill(part) => format!("fill {:.0}%", part * 100.),
                    Line::Section(words) => format!("section {words}"),
                    Line::Running { what, address, stop, .. } => format!("running {what}{}{}", address.as_ref().map_or(String::new(), |a| format!(" at {a}")), if *stop { " stop" } else { "" }),
                    Line::Pull(number, url) => format!("pull #{number} {url}"),
                    Line::File(path, add, del) => format!("file {path} +{add} -{del}"),
                    Line::More(words) => format!("more {words}"),
                    Line::Rule => continue,
                };
                let _ = writeln!(out, "talk-about-line {id} {} {} {} {} {said}", r.x, r.y, r.width, r.height);
            }
        }
    }

    /// A press outside a card that is open puts it away, and does nothing
    /// else; whether it did.
    pub(super) fn read_put_away(&mut self, hit: Option<&super::view::Hit>) -> bool {
        if !self.reading.card_open() {
            return false;
        }
        let inside = matches!(hit, Some(super::view::Hit::Read(spot)) if spot.in_card() || matches!(spot, Spot::Strip | Spot::Plan | Spot::Title));
        if inside {
            return false;
        }
        self.reading.close();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_and_a_pull_request_are_found_in_what_commands_printed() {
        assert_eq!(address("  ➜  Local:   http://localhost:5173/\n").as_deref(), Some("http://localhost:5173/"));
        assert_eq!(address("Listening on http://0.0.0.0:8080.").as_deref(), Some("http://localhost:8080"));
        assert_eq!(address("no server here"), None);
        let mut conv = Conversation::default();
        let line = J::parse(r#"{"n":1,"set":[{"id":"r","kind":"step","verb":"run","title":"Ran","what":"gh pr create","state":"done","out":"https://github.com/bgn/orbit/pull/42\n"},{"id":"q","kind":"step","verb":"run","title":"Ran","what":"echo","state":"done","out":"see https://github.com/bgn/orbit/pulls"}]}"#).unwrap();
        conv.apply(&line);
        assert_eq!(pull(&conv), Some(("42".into(), "https://github.com/bgn/orbit/pull/42".into())));
    }

    #[test]
    fn what_goes_on_by_itself_is_counted_by_its_kind() {
        let mut conv = Conversation::default();
        let line = J::parse(r#"{"n":1,"set":[{"id":"a","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Look","state":"doing"},{"id":"b","kind":"step","verb":"run","title":"Running","what":"make","state":"doing","background":true,"stop":true},{"id":"c","kind":"step","verb":"run","title":"Running","what":"ls","state":"doing"},{"id":"d","kind":"step","verb":"run","title":"Ran","what":"x","state":"done","background":true},{"id":"q","kind":"ask","in":"a","title":"Allow?","state":"open"}]}"#).unwrap();
        conv.apply(&line);
        let works = works(&conv);
        assert_eq!(works.iter().map(|w| (w.id.as_str(), w.stop, w.asks)).collect::<Vec<_>>(), [("a", false, true), ("b", true, false)]);
        assert_eq!(counted(&works), "1 agent · 1 shell");
    }
}
