//! Reading a conversation: the line at its head (its name, which opens the
//! card about it, and how much of the agent's work shows), the rail of the
//! person's messages at the feed's right edge, the strip of work that goes
//! on by itself above the field, "Jump to Latest", and the card about the
//! conversation.

use super::feed::{Body, Built, took};
use super::panels::line::Part;
use super::model::{Conversation, Item};
use super::view::{Frame, Talk, Want};
use crate::app::card::{self, Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::text_field::TextField;
use crate::app::theme::Theme;
use crate::chat::diff;
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// How high the line at the head is, in points.
pub const HEAD: f64 = 40.;
/// In a split, where the head is the Pane's line: its mark before the
/// name, and its cross at the end, a little past the column's.
const LINE_MARK: f64 = 14.;
const LINE_CROSS: f64 = 20.;
const LINE_PAST: f64 = 2.;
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
    /// The head's "…": what can go on from the chat of a Terminal, how
    /// much of the work shows and the agent's panels, under a place.
    More(u32, Rect),
    /// A new name for the conversation: its Terminal's.
    Rename(u32, String),
    /// The ways of copying a table: as Markdown, CSV, tab-separated.
    Table(std::rc::Rc<[String; 3]>),
    /// The agent's panels, from the name of the one open (parity): the
    /// chat of Terminal `id`, each by its name, the open one ticked, under
    /// a place.
    Panels(u32, Rect, Vec<(&'static str, String, bool)>),
}

/// A part of the head, the rail, the strip or the card.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    /// The name at the head: the card about the conversation.
    Title,
    /// The head's "…".
    More,
    /// The rail, at the person's message of a number.
    Mark(usize),
    /// A chip of the line above the field: what goes on.
    Line(super::panels::line::Part),
    /// A row of the list: its step, brought into view.
    Work(String),
    /// The Stop of a step that can be stopped alone.
    Halt(String),
    /// Stop All, under the list, where two or more can be stopped.
    HaltAll,
    /// The Copy under a table, in an answer.
    Table(std::rc::Rc<[String; 3]>),
    /// In the card: a new name, an address, a pull request, a file, all
    /// changes; and the rest of it, which does nothing.
    Rename,
    Open(String),
    Pull(String),
    File(String),
    Changes,
    Card,
}

impl Spot {
    /// Whether it belongs to a card that is open.
    fn in_card(&self) -> bool {
        matches!(self, Spot::Work(_) | Spot::Halt(_) | Spot::HaltAll | Spot::Rename | Spot::Open(_) | Spot::Pull(_) | Spot::File(_) | Spot::Changes | Spot::Card)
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
    /// The letters `what` is in.
    pub letters: Style,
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
}

#[derive(Default)]
pub struct Reading {
    /// The conversation's name: its Terminal's, as the window last drew it.
    pub title: String,
    pub about: Option<Anchor>,
    /// The strip's list is open.
    pub listed: bool,
    /// Where the line over the field was put last (parity, 0.30).
    pub line_row: Option<Rect>,
    pub hover: Option<Spot>,
    /// New words came while the view was away from the end; and where the
    /// newest were as it left there, and how long.
    pub unseen: bool,
    seen: (f64, usize),
    pub marks: Vec<Said>,
    pub works: Vec<Work>,
    /// The plan of the turn that runs, and whether its list is open.
    pub plan: Option<Plan>,
    pub planned: bool,
    /// The name being written anew, in place of the name at the head.
    pub renaming: Option<TextField>,
    /// A step to bring into view once the feed's size is known.
    pub bring: Option<String>,
    /// Where the head's "…" was drawn; where the caret of the name written
    /// anew was.
    pub more_at: Option<Rect>,
    pub caret: Option<Rect>,
    /// The Pane's mark, as its tab has it, where the head is the Pane's
    /// line in a split.
    pub mark: Option<(Icon, crate::app::theme::Rgb)>,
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
        let words = newest_words(conv);
        // Taken back, what comes next is new again.
        if follow || renewed || words.0 < self.seen.0 {
            self.seen = words;
        }
        self.unseen = !follow && !renewed && (self.unseen || words > self.seen);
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

    fn toggle_about(&mut self, anchor: Anchor) {
        self.listed = false;
        self.about = if self.about == Some(anchor) { None } else { Some(anchor) };
    }
}

/// Whether an item is words in the feed: said by the agent, to it, or a note.
/// No step is, and no message that still waits.
pub(super) fn says(item: &Item) -> bool {
    let words = match item.kind.as_str() {
        "text" | "note" => !item.str("text").trim().is_empty(),
        "user" => item.str("state") != "waiting",
        _ => false,
    };
    words && item.inside.is_none()
}

/// Where the newest words in the feed stand, and how long they are.
fn newest_words(conv: &Conversation) -> (f64, usize) {
    conv.items.iter().rfind(|item| says(item)).map_or((0., 0), |item| (item.at, item.str("text").len()))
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
        .map(|item| (item, super::feed::called(item)))
        .map(|(item, (called, told))| Work {
            id: item.id.clone(),
            agent: item.str("verb") == "agent",
            title: if told { called.clone() } else { item.str("title").to_owned() },
            what: if told { String::new() } else { called },
            letters: super::feed::letters(item.str("verb")),
            since: item.j.num("began").filter(|b| *b > 1e12).or_else(|| conv.doing_since.get(&item.id).copied()),
            stop: item.j.flag("stop"),
            asks: open.contains(item.id.as_str()),
        })
        .collect()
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
    Running { id: String, what: String, letters: Style, address: Option<String>, stop: bool },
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
        for (path, add, del) in each(item) {
            match at.get(&path) {
                Some(&k) => {
                    all[k].1 += add;
                    all[k].2 += del;
                }
                None => {
                    at.insert(path.clone(), all.len());
                    all.push((path, add, del));
                }
            }
        }
    }
    all.reverse();
    all
}

/// The files of one edit: of several, as one of Codex can be, each by the
/// diff, where that is there whole.
fn each(item: &Item) -> Vec<(String, f64, f64)> {
    let path = item.str("what").lines().next().unwrap_or_default().trim();
    let (add, del) = (item.j.num("add").unwrap_or(0.), item.j.num("del").unwrap_or(0.));
    if path.contains(", ") {
        let mut files: Vec<(String, f64, f64)> = Vec::new();
        for line in diff::read(item.str("diff")) {
            match (line, files.last_mut()) {
                (diff::Line::File(name, _), _) => files.push((name.to_owned(), 0., 0.)),
                (diff::Line::Of('+', ..), Some(file)) => file.1 += 1.,
                (diff::Line::Of('-', ..), Some(file)) => file.2 += 1.,
                _ => {}
            }
        }
        if files.len() > 1 && files.iter().fold((0., 0.), |(a, d), file| (a + file.1, d + file.2)) == (add, del) {
            return files;
        }
    }
    if path.is_empty() || path.contains(' ') && !path.contains('/') { Vec::new() } else { vec![(path.to_owned(), add, del)] }
}

/// The shown value of an option the agent tells of: the model, its effort.
fn shown(state: &J, id: &str) -> Option<String> {
    state.arr("options").iter().find(|o| o.str("id") == Some(id)).and_then(|o| o.str("shown").or(o.str("value"))).filter(|s| !s.is_empty()).map(str::to_owned)
}

/// What the whole conversation used, as its agent counts it: its tokens,
/// each number as `count` writes it, and its cost, where it tells them.
pub fn spent(usage: &J, count: fn(f64) -> String) -> Vec<(&'static str, String)> {
    let n = |k: &str| usage.num(k).filter(|v| v.is_finite() && *v > 0.).map(count);
    let tokens: Vec<String> = [("input", "in"), ("cached", "cached"), ("output", "out")].into_iter().filter_map(|(k, words)| Some(format!("{} {words}", n(k)?))).collect();
    let mut said = Vec::new();
    if !tokens.is_empty() {
        said.push(("Tokens used", tokens.join(" · ")));
    }
    if let Some(cost) = usage.num("cost").filter(|c| c.is_finite() && *c >= 0.) {
        said.push(("Cost, as the agent counts it", format!("${cost:.2}")));
    }
    said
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
        // A Helper opened with no model named tells its agent there.
        let named = !self.helper() || state.arr("options").iter().any(|o| o.str("id") == Some("model") && o.str("value").is_some_and(|value| !value.is_empty()));
        if let Some(model) = model.filter(|_| named) {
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
        lines.extend(state.get("usage").map(|usage| spent(usage, short)).unwrap_or_default().into_iter().map(|(what, value)| Line::Pair(what, value)));
        let running: Vec<&Item> = self.conv.items.iter().filter(|i| i.kind == "step" && i.inside.is_none() && i.str("verb") == "run" && i.str("state") == "doing" && i.j.flag("background")).collect();
        if !running.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Section("Running".into()));
            for item in running {
                let (what, told) = super::feed::called(item);
                let letters = if told { Style::Entry } else { super::feed::letters(item.str("verb")) };
                lines.push(Line::Running { id: item.id.clone(), what, letters, address: address(item.str("out")), stop: item.j.flag("stop") });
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

    /// The head's parts: the name, and "…", which also holds how much of
    /// the work shows and the agent's panels. In a split the Pane's mark
    /// stands before the name and its cross after the "…".
    fn head_place(&self, frame: &Frame) -> Option<(Rect, Rect)> {
        if frame.head.height == 0 {
            return None;
        }
        let (frame, _size) = &frame.usual();
        let y = frame.head.y + (frame.head.height - frame.px(26.)) / 2;
        let end = frame.column.x + frame.column.width - if frame.line { frame.px(LINE_CROSS - LINE_PAST + 1.) } else { 0 };
        let more = Rect { x: end - frame.px(26.), y, width: frame.px(26.), height: frame.px(26.) };
        let start = frame.column.x - frame.px(8.) + if frame.line { frame.px(LINE_MARK + 9.) } else { 0 };
        // Its chevron stands right after the name, where that is cut too.
        let room = more.x - start - frame.px(8.);
        let name = Style::Tab.wide_in(self.head_name(), f64::from(room) / frame.scale - 30.);
        let title_wide = frame.px(name + 30.).min(room).max(frame.px(80.));
        let title = Rect { x: start, y, width: title_wide, height: frame.px(26.) };
        Some((title, more))
    }

    /// What the head calls the conversation: its title, or its agent until
    /// it has one.
    fn head_name(&self) -> &str {
        if self.reading.title.is_empty() { self.conv.agent_name() } else { &self.reading.title }
    }

    /// Where the head is the Pane's line in a split: its name, its "…" and
    /// its cross, which the window presses and draws as every Pane's.
    pub(super) fn line_place(&self, frame: &Frame) -> Option<(Rect, Rect, Rect)> {
        if !frame.line {
            return None;
        }
        // A picture shown large has a head of its own there, and one being
        // marked up none: every press on the line is the chat's, and no
        // cross that is not drawn closes the Pane.
        if self.looking.is_some() || self.marking.is_some() {
            let none = Rect { x: frame.head.x + frame.head.width, width: 0, ..frame.head };
            return Some((frame.head, none, none));
        }
        let (title, more) = self.head_place(frame)?;
        let (frame, _size) = &frame.usual();
        let side = frame.px(LINE_CROSS);
        let cross = Rect { x: frame.column.x + frame.column.width + frame.px(LINE_PAST) - side, y: frame.head.y + (frame.head.height - side) / 2, width: side, height: side };
        Some((title, more, cross))
    }

    /// The bottom of the head, in pixels, where the chat has one: what
    /// floats at the pane's top goes under it.
    pub(super) fn head_foot(&self, frame: &Frame) -> Option<i32> {
        (frame.head.height > 0).then_some(frame.head.y + frame.head.height)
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
                        Line::Pull(_, url) => Spot::Pull(url.clone()),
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
        if let Some((part, ..)) = self.lay_line(frame).parts.into_iter().find(|(_, r, ..)| has(*r)) {
            return Some(Spot::Line(part));
        }
        if let Some((title, more)) = self.head_place(frame) {
            if has(title) && self.reading.renaming.is_none() {
                return Some(Spot::Title);
            }
            if has(more) {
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

    /// Opens the card about the conversation, or closes it. Its files lead to
    /// what changed in them, so Changes is read anew with it, as at a turn's
    /// end: in the middle of one it can know less than the card.
    pub(super) fn toggle_about(&mut self, anchor: Anchor) {
        self.reading.toggle_about(anchor);
        self.conv.ended |= self.reading.about.is_some();
    }

    /// Does what a press on a spot does.
    pub(super) fn read_press(&mut self, spot: &Spot) {
        match spot {
            Spot::Title => self.toggle_about(Anchor::Head),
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
            Spot::Line(Part::Work) => {
                self.reading.about = None;
                self.reading.planned = false;
                self.reading.listed = !self.reading.listed;
            }
            Spot::Line(Part::Todos) => {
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
            Spot::Open(url) => self.wants.push(Want::Open(self.terminal, url.clone())),
            Spot::Pull(url) => {
                self.reading.about = None;
                self.wants.push(Want::Pull(self.terminal, url.clone()));
            }
            Spot::File(path) => {
                self.reading.about = None;
                self.wants.push(Want::Changed(self.terminal, path.clone()));
            }
            Spot::Changes => {
                self.reading.about = None;
                self.wants.push(Want::Changes);
            }
            Spot::Table(copies) => self.wants.push(Want::Reading(Read::Table(copies.clone()))),
            Spot::Card => {}
        }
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
            0x35 if !key.composing => self.reading.renaming = None,
            0x24 | 0x4c if !key.composing => self.keep_renaming(),
            _ => {
                field.edit_key(view, key);
            }
        }
    }

    /// Where the name is written anew, as wide as the head has room for, and
    /// where its words stand in that.
    fn name_place(&self, frame: &Frame) -> Option<(Rect, Rect)> {
        let (title, _) = self.head_place(frame)?;
        let (frame, _size) = &frame.usual();
        let r = Rect { x: title.x, y: title.y, width: (frame.column.x + frame.column.width - frame.px(180.) - title.x).max(frame.px(120.)), height: title.height };
        Some((r, Rect { x: r.x + frame.px(8.), width: r.width - frame.px(16.), ..r }))
    }

    /// A press in the name as it is written anew puts the caret there, twice
    /// chooses a word, and held it selects. Whether it was the name's.
    pub(super) fn point_in_name(&mut self, frame: &Frame, m: &desktop::window::Mouse) -> bool {
        use desktop::window::MouseKind;
        let (frame, _size) = &frame.usual();
        let Some((r, inner)) = self.name_place(frame) else { return false };
        match &mut self.reading.renaming {
            Some(name) if name.dragging && m.kind != MouseKind::Down || m.kind == MouseKind::Down && r.contains(m.x, m.y) => {
                name.pointer_in(Style::Tab, m, inner, frame.scale);
                true
            }
            _ => false,
        }
    }

    /// The field of one line that has the keys before the message's: the
    /// name written anew, or that of a panel over it.
    pub(super) fn line_written(&mut self) -> Option<&mut TextField> {
        let question = self.question_shown();
        match &mut self.reading.renaming {
            Some(name) => Some(name),
            None => self.panel.as_mut().filter(|_| !question)?.panel.field(),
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
    pub(super) fn paint_reading(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, _spin: u8) {
        let c = &t.chrome;
        let hover = self.reading.hover.clone();
        self.reading.more_at = None;
        if let Some((title, more)) = self.head_place(frame) {
            let (frame, _size) = &frame.usual();
            let p = &mut Paint { marks: p.marks, scale: frame.scale };
            // Words that scroll under it fade out at its foot.
            p.fill(Rect { height: frame.head.height, ..frame.head }, 0., tint(t.background, 0xff));
            // The Pane's mark, where the head is its line.
            if frame.line
                && let Some((icon, ink)) = self.reading.mark
            {
                let side = p.px(LINE_MARK);
                p.sized(Rect { x: frame.column.x, y: title.y + (title.height - side) / 2, width: side, height: side }, icon, 13., ink);
            }
            let band = Rect { y: frame.head.y + frame.head.height, height: p.px(10.), ..frame.head };
            for k in 0..5 {
                let (from, to) = (band.y + band.height * k / 5, band.y + band.height * (k + 1) / 5);
                p.fill(Rect { y: from, height: to - from, ..band }, 0., tint(t.background, (0xc0 - k * 0x26) as u8));
            }
            if let (Some(field), Some((r, inner))) = (&self.reading.renaming, self.name_place(frame)) {
                card::ring(p, r, 7., t);
                self.reading.caret = field.paint_in(Style::Tab, p, t, inner, true, "Name");
            } else {
                self.reading.caret = None;
                if hover == Some(Spot::Title) || self.reading.about == Some(Anchor::Head) {
                    p.fill(title, 7., c.hover);
                }
                let words = Rect { x: title.x + p.px(8.), width: title.width - p.px(28.), ..title };
                let name = self.head_name();
                p.text(words, name, Style::Tab, Align::Start, c.label);
                let wide = p.px(Style::Tab.wide_in(name, f64::from(words.width) / p.scale)).min(words.width);
                p.sized(Rect { x: words.x + wide + p.px(4.), y: title.y + (title.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) }, Icon::Down, 11., c.tertiary);
            }
            // Lit while its menu is open, as every button that opens one.
            if crate::app::look::lit(more, hover == Some(Spot::More)) {
                p.fill(more, 7., c.hover);
            }
            p.sized(more, Icon::More, 14., c.secondary);
            self.reading.more_at = Some(more);
        }
        if let Some(rail) = rail(frame, self.reading.marks.len()) {
            self.paint_rail(frame, p, t, &rail);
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
            let now = self.conv.now();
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
                p.text(what, &work.what, work.letters, Align::Start, c.secondary);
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
            Line::Running { id, what, letters, address, stop } => {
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
                let style = if address.is_some() { Style::Note } else { *letters };
                p.text(Rect { x, width: end - x - p.px(4.), ..r }, &said, style, Align::Start, if address.is_some() { t.accent() } else { c.label });
            }
            Line::Pull(number, _) => {
                let lit = matches!(hover, Some(Spot::Pull(_)));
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
                let counts = super::feed::counted(*add as u64, *del as u64);
                let place = right(p, &counts.iter().map(|(words, _)| words.as_str()).collect::<Vec<_>>().join(" "), Style::Note);
                let mut at = place.x;
                for (words, came) in &counts {
                    let wide = p.px(Style::Note.wide(words) + 4.);
                    p.text(Rect { x: at, width: place.x + place.width - at, ..place }, words, Style::Note, Align::Start, c.status[if *came { 3 } else { 4 }]);
                    at += wide;
                }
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
        if let Some((title, m)) = self.head_place(frame) {
            let _ = writeln!(out, "talk-more {id} {} {} {} {}", m.x, m.y, m.width, m.height);
            let renaming = self.reading.renaming.as_ref().map_or(String::new(), |f| format!(" renaming {}", f.value));
            let _ = writeln!(out, "talk-head {id} {} {} {} {} {}{renaming}", title.x, title.y, title.width, title.height, self.reading.title);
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
        self.describe_line(frame, out);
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
        let inside = matches!(hit, Some(super::view::Hit::Read(spot)) if spot.in_card() || matches!(spot, Spot::Line(Part::Work | Part::Todos) | Spot::Title));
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

    /// One change of Codex to several files is each of them, with its own
    /// lines; one whose diff is not there whole stays the one it was told as.
    #[test]
    fn a_change_of_several_files_is_told_file_by_file() {
        let changed = |add: u32| {
            let mut conv = Conversation::default();
            let diff = "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1,2 @@\n-a\n+b\n+c\n--- /dev/null\n+++ b/c.md\n@@ -0,0 +1,1 @@\n+new\n";
            let step = |id: &str, what: &str, add: u32, del: u32, diff: &str| J::obj().with("id", id).with("kind", "step").with("verb", "edit").with("state", "done").with("what", what).with("add", f64::from(add)).with("del", f64::from(del)).with("diff", diff);
            conv.apply(&J::obj().with("n", 1.0).with("set", J::Arr(vec![step("a", "src/a.rs", 1, 0, ""), step("b", "src/a.rs, c.md", add, 1, diff)])));
            files(&conv)
        };
        let is = |path: &str, add: f64, del: f64| (path.to_owned(), add, del);
        assert_eq!(changed(3), [is("c.md", 1., 0.), is("src/a.rs", 3., 1.)]);
        assert_eq!(changed(9), [is("src/a.rs, c.md", 9., 1.), is("src/a.rs", 1., 0.)]);
    }

    /// A step that begins or ends is no news to who reads further up, nor an
    /// older page that comes over it: words are, new ones and those that go on.
    #[test]
    fn jump_to_latest_lights_for_new_words_alone() {
        let (mut conv, mut reading) = (Conversation::default(), Reading::default());
        let mut lit = |line: &str, follow: bool| {
            conv.apply(&J::parse(line).unwrap());
            reading.heard(&conv, follow, false);
            reading.unseen
        };
        assert!(!lit(r#"{"n":1,"set":[{"id":"u","kind":"user","at":5,"text":"Go","state":"sent"},{"id":"x","kind":"text","at":6,"text":"I look.","open":true}]}"#, true));
        assert!(!lit(r#"{"n":2,"set":[{"id":"s","kind":"step","at":7,"verb":"read","title":"Reading","what":"a.rs","state":"doing"}]}"#, false));
        assert!(!lit(r#"{"n":3,"set":[{"id":"u2","kind":"user","at":8,"text":"And this","state":"waiting"},{"id":"x0","kind":"text","at":1,"text":"Longer than what is newest."}]}"#, false));
        assert!(lit(r#"{"n":4,"grow":{"id":"x","from":7,"text":" It is"}}"#, false));
        // It stays lit until the end is seen again.
        assert!(lit(r#"{"n":5,"set":[{"id":"s","kind":"step","at":7,"verb":"read","title":"Read","what":"a.rs","state":"done"}]}"#, false));
        assert!(!lit(r#"{"n":6,"state":{}}"#, true) && !lit(r#"{"n":7,"state":{}}"#, false));
        assert!(lit(r#"{"n":8,"set":[{"id":"y","kind":"text","at":9,"text":"So."}]}"#, false));
    }

    #[test]
    fn what_goes_on_by_itself_is_counted_by_its_kind() {
        let mut conv = Conversation::default();
        let line = J::parse(r#"{"n":1,"set":[{"id":"a","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Look","state":"doing"},{"id":"b","kind":"step","verb":"run","title":"Running","what":"make","state":"doing","background":true,"stop":true},{"id":"c","kind":"step","verb":"run","title":"Running","what":"ls","state":"doing"},{"id":"d","kind":"step","verb":"run","title":"Ran","what":"x","state":"done","background":true},{"id":"q","kind":"ask","in":"a","title":"Allow?","state":"open"}]}"#).unwrap();
        conv.apply(&line);
        let works = works(&conv);
        assert_eq!(works.iter().map(|w| (w.id.as_str(), w.stop, w.asks)).collect::<Vec<_>>(), [("a", false, true), ("b", true, false)]);
        assert_eq!(super::super::panels::line::work_words(&works), ["1 sub-agent working", "1 command in the background"]);
    }
}
