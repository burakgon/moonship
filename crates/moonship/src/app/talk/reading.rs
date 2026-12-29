//! Reading a conversation: the line at its head (its name, which opens the
//! card about it, and how much of the agent's work shows), the strip of work
//! that goes on by itself above the field, "Jump to Latest", and the card
//! about the conversation. The rail at the feed's right edge is in
//! `messages.rs`.

use super::panels::line::Part;
use super::kin::Other;
use super::model::{Conversation, Item};
use super::takeback::Ask;
use super::view::{Frame, Talk, Want};
use super::work::over;
pub use super::work::{End, Work, tabs, works};
use crate::app::card::{self, Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::{Rect, Shown};
use crate::app::text_field::TextField;
use crate::app::theme::Theme;
use crate::chat::diff;
use crate::chat::js::J;
use crate::settings::card::{Card, Part as Shows};
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;

/// How high the line at the head is, in points.
pub const HEAD: f64 = 40.;
/// In a split, where the head is the Pane's line: its mark before the
/// name, and its cross at the end, a little past the column's.
const LINE_MARK: f64 = 14.;
const LINE_CROSS: f64 = 20.;
const LINE_PAST: f64 = 2.;
/// The card about the conversation.
const ABOUT_WIDE: f64 = 360.;
/// What it keeps from the chat it stands beside, and what that has at least.
const KEPT: f64 = 16.;
const CHAT: f64 = 560.;
const PAD: f64 = 14.;
/// What the card says of the files at most before "Review All Changes".
const FILES_MOST: usize = 6;
/// And of the conversations that began in this one.
const KIN_MOST: usize = 8;

/// What the card shows, as the settings say; a test sets its own.
static CARD: std::sync::Mutex<Option<Card>> = std::sync::Mutex::new(None);

pub fn set_card(card: Card) {
    *CARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(card);
}

pub(super) fn card() -> Card {
    CARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).unwrap_or_default()
}

/// Whether its program can tell what it has to do with others.
fn can_kin(conv: &Conversation) -> bool {
    super::takeback::can(conv, "kin")
}

/// What the window does for reading.
#[derive(Debug, Clone)]
pub enum Read {
    /// The head's "…": what can go on from the chat of a Terminal, how
    /// much of the work shows and the agent's panels, under a place.
    More(u32, Rect),
    /// A new name for the conversation: its Terminal's.
    Rename(u32, String),
    /// The forms a table is copied in.
    Table(std::rc::Rc<super::tables::Table>),
    /// The agent's panels, from the name of the one open (parity): the
    /// chat of Terminal `id`, each by its name, the open one ticked, under
    /// a place.
    Panels(u32, Rect, Vec<(&'static str, String, bool)>),
    /// What the card about a conversation shows, under a place.
    Card(Rect),
    /// The side questions of a chat that are open, under a place (0.52).
    Asides(u32, Rect, Vec<Other>),
}

/// A part of the head, the rail, the strip or the card.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    /// The name at the head: the card about the conversation.
    Title,
    /// The head's "…".
    More,
    /// The rail, at the person's message of a number; the row of one in its
    /// card, the field over those, and the rest of that.
    Mark(usize),
    Message(usize),
    Sought,
    Messages,
    /// A chip of the line above the field: what goes on.
    Line(super::panels::line::Part),
    /// A row of the list: its step, brought into view.
    Work(String),
    /// The Stop of a step that can be stopped alone.
    Halt(String),
    /// Stop All, under the list, where two or more can be stopped.
    HaltAll,
    /// The Copy under a table, in an answer.
    Table(std::rc::Rc<super::tables::Table>),
    /// In the card: a new name, an address, a pull request, a file, all
    /// changes; and the rest of it, which does nothing.
    Rename,
    /// And what it shows; and the Stop of a server the conversation started,
    /// by its port.
    Parts,
    EndServer(u16),
    Open(String),
    Pull(String),
    File(String),
    Changes,
    /// All that the conversation changed in one repository (0.53).
    Whole(Box<super::several::Part>),
    /// In the card: a conversation this one came from, or that came of it.
    Kin(Other),
    /// And a scheduled task that writes here, where its row is.
    Task(Rect, Box<super::other_agent::Task>),
    Card,
}

impl Spot {
    /// Whether it belongs to a card that is open.
    fn in_card(&self) -> bool {
        matches!(self, Spot::Work(_) | Spot::Halt(_) | Spot::HaltAll | Spot::Rename | Spot::Parts | Spot::EndServer(_) | Spot::Open(_) | Spot::Pull(_) | Spot::File(_) | Spot::Changes | Spot::Whole(_) | Spot::Kin(_) | Spot::Task(..) | Spot::Card)
    }
}

/// Where the card about the conversation was opened from: its name at the
/// head, or the ring of how full it is beside the field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    Head,
    Ring,
}

#[derive(Default)]
pub struct Reading {
    /// The conversation's name: its Terminal's, as the window last drew it.
    pub title: String,
    pub about: Option<Anchor>,
    /// The strip's list is open; and how high it stands in the chat with the
    /// gap under it, in points: nothing where it lies over the conversation.
    pub listed: bool,
    pub list_high: Cell<f64>,
    /// Where the line over the field was put last (parity, 0.30).
    pub line_row: Option<Rect>,
    /// Where its chip of side questions was drawn.
    pub aside_at: Cell<Option<Rect>>,
    pub hover: Option<Spot>,
    /// New words came while the view was away from the end; and where the
    /// newest were as it left there, and how long.
    pub unseen: bool,
    seen: (f64, usize),
    pub works: Vec<Work>,
    /// The sub-agents that ended beside those that work, and how far the
    /// list of all is scrolled, in points.
    pub over: Vec<Work>,
    pub scrolled: f64,
    /// The list of what the agent does.
    pub todos: super::todos::Todos,
    /// The name being written anew, in place of the name at the head.
    pub renaming: Option<TextField>,
    /// A step to bring into view once the feed's size is known.
    pub bring: Option<String>,
    /// Where the head's "…" was drawn; where the caret of the name written
    /// anew was.
    pub more_at: Option<Rect>,
    /// The servers asked to end, by their ports, each with its request.
    pub ending: Vec<(u16, String)>,
    /// Where the card's own "…" is, for its menu.
    pub parts_at: Cell<Option<Rect>>,
    pub caret: Option<Rect>,
    /// The Pane's mark, as its tab has it, where the head is the Pane's
    /// line in a split.
    pub mark: Option<(Icon, crate::app::theme::Rgb)>,
}

impl Reading {
    /// Something was heard: what goes on is counted again; new words while
    /// the view is away from the end are told by "Jump to Latest".
    pub fn heard(&mut self, conv: &Conversation, follow: bool, renewed: bool) {
        (self.works, self.over) = (works(conv), over(conv));
        self.works.extend(tabs(conv).into_iter().filter(|work| work.ended.is_none()));
        if self.works.is_empty() {
            self.listed = false;
        }
        self.todos.heard(conv);
        self.ending.retain(|(port, _)| conv.state.arr("servers").iter().any(|server| server.num("port") == Some(f64::from(*port))));
        let words = newest_words(conv);
        // Taken back, what comes next is new again.
        if follow || renewed || words.0 < self.seen.0 {
            self.seen = words;
        }
        self.unseen = !follow && !renewed && (self.unseen || words > self.seen);
    }

    /// The end came into view: what was said up to there is seen.
    pub fn at_end(&mut self, conv: &Conversation) {
        (self.unseen, self.seen) = (false, newest_words(conv));
    }

    /// Whether a card of its own is open: the one about the conversation,
    /// or a list of the strip's.
    pub fn card_open(&self) -> bool {
        self.about.is_some() || self.listed
    }

    pub fn close(&mut self) {
        self.about = None;
        self.listed = false;
    }

    /// Whether the strip's list, while it is open, lies over the
    /// conversation.
    pub fn list_floats(&self) -> bool {
        self.list_high.get() == 0.
    }

    /// Puts away what lies over the conversation; whether anything did. A
    /// list with room of its own stays, until its chip is pressed again.
    pub fn put_away(&mut self) -> bool {
        let floats = self.listed && self.list_floats();
        self.listed &= !floats;
        self.about.take().is_some() || floats
    }

    fn toggle_about(&mut self, anchor: Anchor) {
        self.listed &= !self.list_floats();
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

/// One line of the card about the conversation.
enum Line {
    Title,
    Who(Icon, String, String),
    Pair(&'static str, String),
    Fill(f64),
    Section(String),
    Running { id: String, what: String, letters: Style, address: Option<String>, stop: bool },
    /// One that listens: its name, whether its command is over, its port and
    /// address, and whether it was asked to end.
    Server { name: String, left: bool, port: u16, url: String, ends: bool },
    Whole(super::whole::Whole),
    Pull(String, String),
    File(String, f64, f64),
    More(String),
    Kin(Other),
    Task(super::other_agent::Task),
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
            Line::Running { .. } | Line::Server { .. } => 32.,
            Line::Pull(..) | Line::Whole(_) | Line::File(..) | Line::Kin(_) | Line::Task(_) => 26.,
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

/// An address a command printed that a browser opens: of this computer. A
/// server may write it in colours, its port in others than the rest.
fn address(out: &str) -> Option<String> {
    let out = crate::chat::printed::words(out);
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
        let card = card();
        let mut lines = vec![Line::Title];
        let agent = self.conv.hello.str("agent").unwrap_or_default();
        let account = self.held_by.as_ref().map(|h| h.account.clone()).unwrap_or_default();
        lines.push(Line::Who(Icon::agent(agent), self.conv.agent_name().to_owned(), account));
        if let Some(left) = self.held_by.as_ref().map(|held| &held.said).filter(|said| !said.is_empty()) {
            lines.push(Line::Pair("Plan of the account", crate::app::new_tab::capital_first(left)));
        }
        let model = match (shown(state, "model"), shown(state, "effort")) {
            (Some(model), Some(effort)) => Some(format!("{model} · {effort}")),
            (model, _) => model,
        };
        // A Helper opened with no model named tells its agent there.
        let named = !self.helper() || state.arr("options").iter().any(|o| o.str("id") == Some("model") && o.str("value").is_some_and(|value| !value.is_empty()));
        if let Some(model) = model.filter(|_| named) {
            lines.push(Line::Pair("Model", model));
        }
        if let Some(folder) = Some(self.conv.folder()).filter(|f| !f.is_empty()) {
            lines.push(Line::Pair("Folder", homely(folder)));
        }
        if let Some(plan) = plan(&self.conv) {
            lines.push(Line::Pair("Plan", plan));
        }
        if card.has(Shows::Usage)
            && let Some(context) = state.get("context")
            && let Some((used, of)) = super::composer::measured(context)
        {
            lines.push(Line::Pair("Context", super::composer::fullness(used, of)));
            if context.num("of").is_some_and(|whole| whole > of) {
                lines.push(Line::Pair("Compacts at", short(of)));
            }
            lines.push(Line::Fill((used / of).clamp(0., 1.)));
        }
        lines.extend(state.get("usage").filter(|_| card.has(Shows::Usage)).map(|usage| spent(usage, short)).unwrap_or_default().into_iter().map(|(what, value)| Line::Pair(what, value)));
        let tasks = super::other_agent::tasks(&self.conv);
        if !tasks.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Section("Scheduled".into()));
            lines.extend(tasks.into_iter().map(Line::Task));
        }
        let servers = if card.has(Shows::Servers) { state.arr("servers") } else { &[] };
        if !servers.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Section("Servers".into()));
            for server in servers {
                let port = server.num("port").unwrap_or_default() as u16;
                let url = server.str("url").unwrap_or_default().to_owned();
                lines.push(Line::Server { name: server.str("name").unwrap_or("Server").to_owned(), left: server.str("by") == Some("left"), port, url, ends: self.reading.ending.iter().any(|(ends, _)| *ends == port) });
            }
        }
        // One whose server stands above is told there.
        let told = |item: &&Item| !servers.iter().any(|server| server.str("step") == Some(item.id.as_str()));
        let running: Vec<&Item> = self.conv.items.iter().filter(|i| i.kind == "step" && i.inside.is_none() && i.str("verb") == "run" && i.str("state") == "doing" && i.j.flag("background")).filter(|_| card.has(Shows::Commands)).filter(told).collect();
        if !running.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Section("Running".into()));
            for item in running {
                let (what, told) = super::feed::called(item);
                let letters = if told { Style::Entry } else { super::feed::letters(item.str("verb")) };
                lines.push(Line::Running { id: item.id.clone(), what, letters, address: address(item.str("out")), stop: item.j.flag("stop") });
            }
        }
        // What came of all of it.
        let changed = if card.has(Shows::Files) { super::whole::changed(&self.conv) } else { Vec::new() };
        let mut pulls = if card.has(Shows::Pull) { super::whole::pulls(&self.conv) } else { Vec::new() };
        if card.has(Shows::Pull) {
            let told: Vec<_> = self.repositories.iter().filter(|pull| !pulls.contains(pull)).cloned().collect();
            pulls.extend(told);
        }
        if !changed.is_empty() || !pulls.is_empty() {
            lines.push(Line::Rule);
            lines.extend(changed.into_iter().map(Line::Whole));
            lines.extend(pulls.into_iter().map(|(number, url)| Line::Pull(number, url)));
        }
        let files = if card.has(Shows::Files) { files(&self.conv) } else { Vec::new() };
        if !files.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Section(format!("Files changed · {}", files.len())));
            let more = files.len() > FILES_MOST;
            for (path, add, del) in files.into_iter().take(FILES_MOST) {
                lines.push(Line::File(path, add, del));
            }
            lines.push(Line::More(if more { "Review All Changes".into() } else { "Review Changes".into() }));
        }
        if can_kin(&self.conv) && card.has(Shows::Kin) {
            if let Some(first) = self.first() {
                lines.push(Line::Rule);
                lines.push(Line::Section("Came from".into()));
                lines.push(Line::Kin(first));
            }
            let came = &self.kin.came;
            if !came.is_empty() {
                lines.push(Line::Rule);
                lines.push(Line::Section(if came.len() > KIN_MOST { format!("Began here · the last {KIN_MOST} of {}", came.len()) } else { format!("Began here · {}", came.len()) }));
                lines.extend(came.iter().take(KIN_MOST).cloned().map(Line::Kin));
            }
        }
        lines
    }

    /// From where the card about the conversation is open: it stands beside
    /// the chat as if its name had opened it.
    pub(super) fn about_anchor(&self, frame: &Frame) -> Option<Anchor> {
        if frame.kept.is_some() { Some(Anchor::Head) } else { self.reading.about }
    }

    /// The Pane as the chat has it while the card about the conversation
    /// stands beside it, and where that is. It stands there while both have
    /// room, and nothing else does.
    pub(super) fn left_by_card(&self, shown: &Shown, scale: f64) -> (Shown, Option<Rect>) {
        let (mut left, at) = (*shown, |v: f64| (v * scale).round() as i32);
        let wide = ABOUT_WIDE + KEPT * 2.;
        if !card().has(Shows::Beside) || self.inner || self.side.is_some() || self.covered() || f64::from(shown.part.width) / scale < wide + CHAT {
            return (left, None);
        }
        left.part.width -= at(wide);
        let y = shown.header.y + shown.header.height + at(KEPT);
        let kept = Rect { x: left.part.x + left.part.width + at(KEPT), y, width: at(ABOUT_WIDE), height: shown.part.y + shown.part.height - y - at(KEPT) };
        (left, Some(kept))
    }

    /// The card about the conversation: where it is, and each line's place,
    /// in pixels.
    fn about_place(&self, frame: &Frame, lines: &[Line]) -> Option<(Rect, Vec<Rect>)> {
        let anchor = self.about_anchor(frame)?;
        let width = frame.px(ABOUT_WIDE).min(frame.column.width).min(frame.kept.map_or(i32::MAX, |kept| kept.width));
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
        let (x, top) = frame.kept.map_or((x, top), |kept| (kept.x, kept.y));
        let card = Rect { x, y: top.max(frame.area.y + frame.px(8.)), width, height };
        Some((card, places.into_iter().map(|r| Rect { x: card.x + r.x, y: card.y + r.y, ..r }).collect()))
    }

    /// What can be pressed in that card while it is open, from the top, each
    /// where it is; and where the card is.
    pub(super) fn about_parts(&self, frame: &Frame) -> Option<(Rect, Vec<(Rect, Spot)>)> {
        self.about_anchor(frame)?;
        let lines = self.about_lines();
        let (card, places) = self.about_place(frame, &lines)?;
        let mut parts = vec![];
        for (line, r) in lines.into_iter().zip(places) {
            // Of a line what lies between two distances from its end.
            let end = |from: f64, to: f64| Rect { x: r.x + r.width - frame.px(from), width: frame.px(from) - frame.px(to), ..r };
            match line {
                Line::Title => {
                    self.reading.parts_at.set(Some(end(28., 2.)));
                    parts.extend([(end(58., 30.), Spot::Rename), (end(30., 0.), Spot::Parts)]);
                }
                Line::Server { port, url, ends, .. } => {
                    parts.push((end(112., 54.), Spot::Open(url)));
                    parts.extend((!ends).then(|| (end(54., 0.), Spot::EndServer(port))));
                }
                Line::Running { id, address, stop, .. } => {
                    parts.extend(address.map(|url| (if stop { end(112., 54.) } else { end(54., 0.) }, Spot::Open(url))));
                    parts.extend(stop.then(|| (end(54., 0.), Spot::Halt(id))));
                }
                Line::Pull(_, url) => parts.push((r, Spot::Pull(url))),
                Line::Whole(whole) => parts.push((r, Spot::Whole(Box::new(whole.part)))),
                Line::File(path, ..) => parts.push((r, Spot::File(path))),
                Line::More(_) => parts.push((r, Spot::Changes)),
                Line::Kin(other) if !other.gone => parts.push((r, Spot::Kin(other))),
                Line::Task(task) => parts.push((r, Spot::Task(r, Box::new(task)))),
                _ => {}
            }
        }
        Some((card, parts))
    }

    /// The head's parts: the name, and "…", which also holds how much of
    /// the work shows and the agent's panels. In a split the Pane's mark
    /// stands before the name and its cross after the "…".
    pub(super) fn head_place(&self, frame: &Frame) -> Option<(Rect, Rect)> {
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
        // A picture or a file shown there has a head of its own, and one being
        // marked up none: every press on the line is the chat's, and no
        // cross that is not drawn closes the Pane.
        if self.covered() {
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
        if self.inner {
            return None;
        }
        let has = |r: Rect| r.contains(x, y);
        if let Some((_, parts)) = self.about_parts(frame).filter(|(card, _)| has(*card)) {
            return Some(parts.into_iter().find(|(r, _)| has(*r)).map_or(Spot::Card, |(_, spot)| spot));
        }
        if let Some(spot) = self.listed_at(frame, x, y) {
            return Some(spot);
        }
        if self.todos_at(x, y) {
            return Some(Spot::Card);
        }
        if let Some((chip, _)) = self.lay_line(frame).parts.into_iter().find(|(_, r)| has(*r)) {
            return Some(Spot::Line(chip.part));
        }
        if let Some((title, more)) = self.head_place(frame) {
            if has(title) && self.reading.renaming.is_none() {
                return Some(Spot::Title);
            }
            if has(more) {
                return Some(Spot::More);
            }
        }
        self.messages_at(frame, x, y)
    }

    /// Opens the card about the conversation, or closes it. Its files lead to
    /// what changed in them, so Changes is read anew with it, as at a turn's
    /// end: in the middle of one it can know less than the card.
    pub(super) fn toggle_about(&mut self, anchor: Anchor) {
        self.messages.close();
        self.reading.toggle_about(anchor);
        if self.reading.about.is_some() {
            self.ask_repositories();
        }
        self.conv.ended |= self.reading.about.is_some();
    }

    /// Stops a step alone, or all at work of the sub-agents a line stands
    /// over, by what the row of either calls it.
    pub(super) fn halt(&mut self, id: &str) {
        let ends = self.built.as_ref().map_or_else(|| vec![id.to_owned()], |(_, built)| built.halted(id));
        let stops = |step: &String| step == id || self.conv.get(step).is_some_and(|step| step.str("state") == "doing" && step.j.flag("stop"));
        for step in ends.into_iter().filter(stops).collect::<Vec<_>>() {
            self.ask(J::obj().with("do", "act").with("id", step.as_str()).with("action", "stop"));
        }
    }

    /// Opens the step of what goes on by itself, and has it brought into view
    /// as soon as it is here.
    pub fn go_to_work(&mut self, id: &str) {
        if let Some(tab) = self.reading.works.iter().find(|work| work.id == id).and_then(|work| work.tab) {
            return self.wants.push(Want::Visit(tab));
        }
        self.opened.steps.insert(id.to_owned());
        self.opened.rev += 1;
        self.reading.bring = Some(id.to_owned());
    }

    /// Does what a press on a spot does.
    pub(super) fn read_press(&mut self, spot: &Spot) {
        match spot {
            Spot::Title => self.toggle_about(Anchor::Head),
            Spot::Parts => {
                if let Some(r) = self.reading.parts_at.get() {
                    self.wants.push(Want::Reading(Read::Card(r)));
                }
            }
            Spot::EndServer(port) => {
                let key = self.ask(J::obj().with("do", "end-server").with("port", f64::from(*port)));
                self.reading.ending.push((*port, key));
            }
            Spot::More => {
                self.reading.put_away();
                if let Some(r) = self.reading.more_at {
                    self.wants.push(Want::Reading(Read::More(self.terminal, r)));
                }
            }
            Spot::Mark(_) | Spot::Message(_) | Spot::Messages | Spot::Sought => self.message_press(spot),
            Spot::Line(Part::Work) => {
                self.reading.about = None;
                self.reading.listed = !self.reading.listed;
                self.reading.scrolled = 0.;
            }
            Spot::Line(Part::Aside) => {
                self.reading.put_away();
                if let Some(r) = self.reading.aside_at.get() {
                    let asides = self.kin.sides().cloned().collect();
                    self.wants.push(Want::Reading(Read::Asides(self.terminal, r, asides)));
                }
            }
            Spot::Kin(other) => {
                self.reading.about = None;
                self.wants.push(Want::Takeback(Ask::Go { other: other.clone() }));
            }
            // The two lists have one place: a press on the chip of one that
            // the other keeps from it brings it back.
            Spot::Line(Part::Todos) => {
                let kept = self.reading.listed && self.todos_kept();
                self.reading.close();
                if !kept {
                    self.toggle_todos();
                }
            }
            Spot::Work(id) => {
                self.reading.listed &= !self.reading.list_floats();
                self.go_to_work(id);
            }
            Spot::Task(under, task) => self.wants.push(Want::OtherAgent(super::other_agent::Ask::Task(self.terminal, *under, (**task).clone()))),
            Spot::Halt(id) => self.halt(id),
            Spot::HaltAll => {
                let ids: Vec<String> = self.reading.works.iter().filter(|w| w.stop).map(|w| w.id.clone()).collect();
                ids.iter().for_each(|id| self.halt(id));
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
            Spot::Whole(part) => {
                self.reading.about = None;
                self.wants.push(Want::Takeback(Ask::Turn { terminal: self.terminal, parts: vec![(**part).clone()], n: 0, at: None }));
            }
            Spot::Changes => {
                self.reading.about = None;
                self.wants.push(Want::Changes);
            }
            Spot::Table(table) => self.wants.push(Want::Reading(Read::Table(table.clone()))),
            Spot::Card => {}
        }
    }

    /// The name is written anew in its place, all of it selected.
    pub(super) fn start_renaming(&mut self) {
        self.reading.put_away();
        self.messages.close();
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
    /// name written anew, the one over the person's messages, or that of a
    /// panel over it.
    pub(super) fn line_written(&mut self) -> Option<&mut TextField> {
        if self.types_on_card() {
            return self.line_on_card();
        }
        if self.reading.renaming.is_some() {
            return self.reading.renaming.as_mut();
        }
        if self.messages.sought() {
            return self.message_field();
        }
        let question = self.question_shown();
        self.panel.as_mut().filter(|_| !question)?.panel.field()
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
        if self.inner {
            return;
        }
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
        self.paint_rail(frame, p, t);
    }

    /// What lies over everything else of the chat: the rail's card, the
    /// strip's list, the card about the conversation. Where the caret of the
    /// name written anew is.
    pub(super) fn paint_over(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, spin: u8) -> Option<Rect> {
        if self.inner {
            return None;
        }
        let sought = self.paint_messages(frame, p, t);
        self.paint_list(frame, p, t, spin);
        let lines = if self.about_anchor(frame).is_some() { self.about_lines() } else { Vec::new() };
        if let Some((card, places)) = self.about_place(frame, &lines) {
            card::small(card, 14., frame.scale, t, p.marks);
            p.marks.push(Mark::Clip(Some(card)));
            for (line, r) in lines.iter().zip(&places) {
                self.paint_line(line, *r, p, t, spin);
            }
            p.marks.push(Mark::Clip(None));
        }
        self.reading.caret.filter(|_| self.reading.renaming.is_some()).or(sought)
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
                p.text(Rect { width: r.width - p.px(64.), ..r }, name, Style::Strong, Align::Start, c.label);
                for (from, icon, spot) in [(56., Icon::Pencil, Spot::Rename), (28., Icon::More, Spot::Parts)] {
                    let button = Rect { x: r.x + r.width - p.px(from), y: r.y + (r.height - p.px(26.)) / 2, width: p.px(26.), height: p.px(26.) };
                    if hover == Some(&spot) {
                        p.fill(button, 7., c.hover);
                    }
                    p.sized(button, icon, 13., c.secondary);
                }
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
            Line::Server { name, left, port, url, ends } => {
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, Icon::Browser, 14., c.secondary);
                let mut end = r.x + r.width;
                for (words, lit) in [(if *ends { "Ending" } else { "Stop" }, hover == Some(&Spot::EndServer(*port))), ("Open", hover == Some(&Spot::Open(url.clone())))] {
                    let b = Rect { x: end - p.px(50.), y: r.y + (r.height - p.px(24.)) / 2, width: p.px(50.), height: p.px(24.) };
                    let ending = words == "Ending";
                    p.fill(b, 12., tint(c.label, if ending { 0x0a } else if lit { 0x26 } else { 0x14 }));
                    p.text(b, words, Style::Note, Align::Center, if ending { c.tertiary } else { c.label });
                    end = b.x - p.px(6.);
                }
                let x = mark.x + p.px(24.);
                let words = Rect { x, width: end - x - p.px(4.), ..r };
                p.text(words, name, Style::Entry, Align::Start, c.label);
                let past = p.px(Style::Entry.wide(name) + 6.);
                let after = if *left { format!(":{port} · left running") } else { format!(":{port}") };
                p.text(Rect { x: x + past, width: (words.width - past).max(0), ..words }, &after, Style::Note, Align::Start, c.secondary);
            }
            Line::Pull(number, address) => {
                let lit = matches!(hover, Some(Spot::Pull(url)) if url == address);
                if lit {
                    p.fill(Rect { x: r.x - p.px(6.), width: r.width + p.px(12.), ..r }, 6., c.hover);
                }
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, Icon::PullRequest, 14., c.secondary);
                p.text(Rect { x: mark.x + p.px(24.), width: r.width - p.px(24.), ..r }, &format!("Pull request #{number}"), Style::Tab, Align::Start, t.accent());
            }
            Line::Whole(whole) => {
                if matches!(hover, Some(Spot::Whole(part)) if **part == whole.part) {
                    p.fill(Rect { x: r.x - p.px(6.), width: r.width + p.px(12.), ..r }, 6., c.hover);
                }
                let (add, del) = (&whole.add, &whole.del);
                let counts = super::feed::counted(*add, *del);
                let place = right(p, &counts.iter().map(|(words, _)| words.as_str()).collect::<Vec<_>>().join(" "), Style::Note);
                let mut at = place.x;
                for (words, came) in &counts {
                    let wide = p.px(Style::Note.wide(words) + 4.);
                    p.text(Rect { x: at, width: place.x + place.width - at, ..place }, words, Style::Note, Align::Start, c.status[if *came { 3 } else { 4 }]);
                    at += wide;
                }
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, Icon::Branch, 14., c.secondary);
                let x = mark.x + p.px(24.);
                p.text(Rect { x, width: (place.x - x - p.px(8.)).max(0), ..r }, &whole.called, Style::Tab, Align::Start, c.label);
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
            Line::Kin(other) => {
                if hover == Some(&Spot::Kin(other.clone())) {
                    p.fill(Rect { x: r.x - p.px(6.), width: r.width + p.px(12.), ..r }, 6., c.hover);
                }
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, other.icon(), 14., c.secondary);
                p.text(Rect { x: mark.x + p.px(24.), width: r.width - p.px(24.), ..r }, other.called(), Style::Entry, Align::Start, if other.gone { c.tertiary } else { c.label });
            }
            Line::Task(task) => {
                if matches!(hover, Some(Spot::Task(_, over)) if **over == *task) {
                    p.fill(Rect { x: r.x - p.px(6.), width: r.width + p.px(12.), ..r }, 6., c.hover);
                }
                let mark = Rect { x: r.x, y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.sized(mark, Icon::Clock, 14., c.secondary);
                let says = task.says();
                let place = right(p, &says, Style::Note);
                p.text(place, &says, Style::Note, Align::End, if task.last.is_some() && !task.runs { c.label } else { c.secondary });
                let x = mark.x + p.px(24.);
                p.text(Rect { x, width: (place.x - x - p.px(8.)).max(0), ..r }, &task.name, Style::Entry, Align::Start, c.label);
            }
            Line::Rule => {
                p.fill(Rect { y: r.y + r.height / 2, height: p.px(0.5).max(1), ..r }, 0., c.rule);
            }
        }
    }

    /// The head, the rail, the strip and the cards, in words.
    pub(super) fn describe_reading(&mut self, frame: &Frame, out: &mut String) {
        if self.inner {
            return;
        }
        let id = self.terminal;
        if let Some((title, m)) = self.head_place(frame) {
            let _ = writeln!(out, "talk-more {id} {} {} {} {}", m.x, m.y, m.width, m.height);
            let renaming = self.reading.renaming.as_ref().map_or(String::new(), |f| format!(" renaming {}", f.value));
            let _ = writeln!(out, "talk-head {id} {} {} {} {} {}{renaming}", title.x, title.y, title.width, title.height, self.reading.title);
        }
        self.describe_messages(frame, out);
        self.describe_line(frame, out);
        self.describe_todos(frame, out);
        self.describe_list(frame, out);
        let lines = if self.about_anchor(frame).is_some() { self.about_lines() } else { Vec::new() };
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
                    Line::Server { name, left, port, ends, .. } => format!("server {name} {port}{}{}", if *left { " left" } else { "" }, if *ends { " ends" } else { "" }),
                    Line::Pull(number, url) => format!("pull #{number} {url}"),
                    Line::Whole(whole) => format!("whole {} +{} -{}", whole.called, whole.add, whole.del),
                    Line::File(path, add, del) => format!("file {path} +{add} -{del}"),
                    Line::More(words) => format!("more {words}"),
                    Line::Kin(other) => format!("kin {}", other.called()),
                    Line::Task(task) => format!("task {}: {}", task.name, task.says()),
                    Line::Rule => continue,
                };
                let _ = writeln!(out, "talk-about-line {id} {} {} {} {} {said}", r.x, r.y, r.width, r.height);
            }
        }
    }

    /// A press outside a card that is open puts it away, and does nothing
    /// else; whether it did.
    pub(super) fn read_put_away(&mut self, hit: Option<&super::view::Hit>) -> bool {
        let of_messages = matches!(hit, Some(super::view::Hit::Read(Spot::Mark(_) | Spot::Message(_) | Spot::Sought | Spot::Messages)));
        if !of_messages && self.messages.close() {
            return true;
        }
        if self.reading.about.is_none() && !(self.reading.listed && self.reading.list_floats()) {
            return false;
        }
        let inside = matches!(hit, Some(super::view::Hit::Read(spot)) if spot.in_card() || matches!(spot, Spot::Line(Part::Work | Part::Todos) | Spot::Title));
        !inside && self.reading.put_away()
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
        assert_eq!(address("  \x1b[32m➜\x1b[39m  \x1b[1mLocal\x1b[22m:   \x1b[36mhttp://localhost:\x1b[1m5173\x1b[22m/\x1b[39m\n").as_deref(), Some("http://localhost:5173/"));
        let mut conv = Conversation::default();
        let line = J::parse(r#"{"n":1,"set":[{"id":"r","kind":"step","verb":"run","title":"Ran","what":"gh pr create","state":"done","out":"https://github.com/bgn/orbit/pull/42\n"},{"id":"q","kind":"step","verb":"run","title":"Ran","what":"echo","state":"done","out":"see https://github.com/bgn/orbit/pulls"}]}"#).unwrap();
        conv.apply(&line);
        assert_eq!(super::super::whole::pulls(&conv), [("42".into(), "https://github.com/bgn/orbit/pull/42".into())]);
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
        // The end came into view and went before anything else was heard.
        reading.at_end(&conv);
        conv.apply(&J::parse(r#"{"n":9,"set":[{"id":"z","kind":"step","at":10,"verb":"read","title":"Reading","what":"b.rs","state":"doing"}]}"#).unwrap());
        reading.heard(&conv, false, false);
        assert!(!reading.unseen);
    }

    #[test]
    fn what_goes_on_by_itself_is_counted_by_its_kind() {
        let mut conv = Conversation::default();
        let line = J::parse(r#"{"n":1,"set":[{"id":"a","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Look","state":"doing"},{"id":"b","kind":"step","verb":"run","title":"Running","what":"make","state":"doing","background":true,"stop":true},{"id":"c","kind":"step","verb":"run","title":"Running","what":"ls","state":"doing"},{"id":"d","kind":"step","verb":"run","title":"Ran","what":"x","state":"done","background":true},{"id":"q","kind":"ask","in":"a","title":"Allow?","state":"open"}]}"#).unwrap();
        conv.apply(&line);
        let works = works(&conv);
        assert_eq!(works.iter().map(|w| (w.id.as_str(), w.stop, w.asks)).collect::<Vec<_>>(), [("a", false, true), ("b", true, false)]);
        let words = |works: &[Work], narrow: u8| super::super::panels::line::work_words(works, narrow).into_iter().map(|(words, _)| words).collect::<Vec<_>>();
        // A command alone goes by its own name, and says no ring for it.
        assert_eq!(super::super::panels::line::work_words(&works, 0), [("1 sub-agent working".to_owned(), true), ("make".to_owned(), false)]);
        assert_eq!(words(&works, 1), ["1 sub-agent", "make"]);
        assert_eq!(words(&works, 2), ["2 at work"]);
        assert_eq!(words(&works[..1], 2), ["1 sub-agent"]);
        assert_eq!(words(&[works[1].clone(), works[1].clone()], 0), ["2 commands in the background"]);
    }
}
