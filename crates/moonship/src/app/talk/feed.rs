//! The stream of a chat, as rows in a column: what the person said in its
//! bubble, the agent's words, its steps folded in runs, finished turns
//! folded to one line and their last words. Built from the items, laid out
//! to the column's width, and kept until either changes.

use super::asking::{folders_of, of_trust};
use super::below::Below;
use super::chips::quoted;
use super::drawing;
use super::under::{self, Action, Under};
use crate::chat::diff;
use crate::settings::Steps;
use super::markdown::{self, ASIDE, Span};
use super::model::{Conversation, Item};
use super::plan_lines::{self, Room, Strip};
use super::printed;
use super::ran::{self, Sign};
use super::several;
use super::text::{self, Ink, Laid, Line, Run};
use crate::app::{glyphs::{Size, Style}, icons::Icon, page, text_field::visible};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// What a row is, and what it needs to be drawn.
#[derive(Debug, Clone)]
pub enum Body {
    /// What the person said, and the actions beside it, shown while the
    /// pointer is over.
    Bubble { laid: Rc<Laid>, actions: Vec<Action> },
    /// What a message quotes: where it is from, and its first line.
    Quoted { from: String, first: String, open: bool },
    /// How far that is, where it did not just go, and what can be done.
    Below(Below),
    /// The agent's words.
    Text { laid: Rc<Laid> },
    /// A finished turn folded, or a run of steps: its words, open or not;
    /// in the warning tone, of a turn its plan stopped.
    Fold { label: String, open: bool, warn: bool },
    /// A step: what it did, to what, and what it came to; and a Stop of its
    /// own at its end, where the agent lets it be stopped alone. Where the
    /// agent says what it is for, that is its words (`told`), and what it did
    /// is for the one who opens or copies it. `letters` are those of `what`.
    Step { icon: Icon, ink: Ink, verb: String, told: bool, what: String, letters: Style, right: Vec<(String, Ink)>, depth: usize, opens: bool, open: bool, spins: bool, stop: bool },
    /// What an opened step shows: lines in a box; a diff's in the colours
    /// of the file at `path`.
    /// `out` is what a step printed, by the side of it that shows, which can
    /// be copied whole; `more` says what is left out of it there.
    Box { lines: Vec<BoxLine>, more: Option<String>, framed: bool, path: String, out: Option<Side> },
    /// A thought opened, or streaming.
    Thought { laid: Rc<Laid> },
    /// A step of a plan, in a turn opened.
    Plan { text: String, state: super::todos::State },
    /// A note of the agent's or the program's, and what it offers.
    /// Its buttons by the action each does and its name, the first the
    /// main one.
    Note { laid: Rc<Laid>, tone: String, actions: Vec<(String, String)> },
    /// A card answered: what was answered and by whom.
    Answered { said: String, code: String, by: String, yes: bool },
    /// Questions answered, each with its answer behind it, and where each
    /// starts, in points from the first.
    Given { laid: Rc<Laid>, tops: Vec<f64> },
    /// What a finished turn changed, and in which repositories of several:
    /// a button that opens Changes.
    /// One file alone is named.
    Summary { files: u64, file: Option<String>, place: String, add: u64, del: u64 },
    /// The folder its agent made in it, of a conversation without a project: a
    /// button that turns it into one.
    Becomes { name: String },
    /// What ran in it and how that ended, in few words, a line each: a
    /// button that opens What Ran under it.
    Ran { sign: Sign, words: Vec<String>, open: bool },
    /// What Ran, opened.
    WhatRan { lines: Vec<ran::Line> },
    /// The buttons under what a turn came to: Copy, and the actions of
    /// other parts (`under`).
    Foot { actions: Vec<Action> },
    /// An item of a kind this window does not know, by its title.
    Other { title: String },
    /// A break in the conversation, as Orca's NativeChatCompactionRow draws
    /// one: its words between two short rules, and the sizes it went
    /// between; turning while it is under way.
    Divider { label: String, sizes: String, running: bool },
    /// Over what was said while nobody looked (`left_off`).
    New,
    /// What Moonship says of the folder the chat works in (`arriving`).
    Told(super::arriving::Told),
    /// What the agent does now, and for how long.
    Now {
        text: String,
        time: Option<String>,
        /// Whether what is thought is open under it, where it has words.
        opens: Option<bool>,
    },
    /// What was sent with a message, a chip for each file and a tile for
    /// each picture, or the pictures of steps, where each is from the row's
    /// left and top.
    Files { chips: Vec<Chip> },
}

/// Words under a bubble or over it, laid out against its right.
pub(super) fn against_right(words: &str, look: text::Look, most: f64) -> Laid {
    let mut lines = vec![];
    let height = text::paragraph(&text::plain(words), look, most, 0., 0., &mut lines);
    let end = |line: &Line| line.runs.last().map_or(0., |r| r.x + r.width);
    let widest = lines.iter().map(end).fold(0., f64::max);
    for line in &mut lines {
        line.x = widest - end(line);
    }
    Laid { lines, height, widest, ..Laid::default() }
}

/// Whether a note is Claude Code's word that its plan stopped the turn:
/// the one with its Go On.
fn plan_note(item: &Item) -> bool {
    item.j.get("action").and_then(|a| a.str("id")) == Some("continue-at-reset")
}

/// A file sent with a message, as a chip; or a picture, as itself.
#[derive(Debug, Clone, Default)]
pub struct Chip {
    pub name: String,
    pub picture: bool,
    /// Where the chat's computer keeps it; empty where it was not said.
    pub path: String,
    /// The item it is a picture of, and its number there.
    pub of: Option<(String, usize)>,
    /// What a press does other than show the picture.
    pub act: Option<Act>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Drawn as the picture itself; or, with a number, the pictures more
    /// than are shown.
    pub thumb: bool,
    pub more: usize,
}

/// A file chip's height, and the room between chips.
pub const CHIP: f64 = 36.;
const CHIP_GAP: f64 = 6.;
/// A picture sent, at most, and its corners.
pub const THUMB: (f64, f64) = (180., 120.);
pub const THUMB_RADIUS: f64 = 8.;
/// The pictures shown before "+3", and how wide that is.
const THUMBS_MOST: usize = 3;
const MORE: f64 = 64.;
/// A picture in the conversation, at most and at least; and how high those
/// of steps folded away are, as wide as they are at most and at least.
const TILE: (f64, f64) = (240., 120.);
const TILE_LEAST: (f64, f64) = (48., 28.);
const SMALL: f64 = 56.;
const SMALL_WIDE: (f64, f64) = (112., 40.);
/// How wide "+12" is beside small ones.
const SMALL_MORE: f64 = 44.;

/// A picture of an item.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub id: String,
    pub n: usize,
    pub name: String,
    pub width: f64,
    pub height: f64,
}

/// The pictures of an item, as far as they say how large they are: what was
/// sent with a message, or what a step looked at.
pub fn pictures(item: &Item) -> Vec<Picture> {
    let all = item.j.arr(if item.kind == "user" { "files" } else { "pictures" });
    let name = |p: &crate::chat::js::J| {
        let of = p.str("name").or_else(|| p.str("file")).unwrap_or_else(|| item.str("what").lines().next().unwrap_or_default());
        let last = of.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        if last.is_empty() { item.j.str("title").unwrap_or("Picture").to_owned() } else { last.to_owned() }
    };
    all.iter()
        .enumerate()
        .filter_map(|(n, p)| {
            let side = |k: &str| p.num(k).filter(|v| *v >= 1.);
            Some(Picture { id: item.id.clone(), n, name: name(p), width: side("w")?, height: side("h")? })
        })
        .collect()
}

/// Pictures side by side, as many as go into `room`, then how many more: of
/// a step, or of a message, the first; of what is folded away, small, the
/// last, and what opens it before them.
pub(super) fn tiles(pictures: &[Picture], room: f64, fold: Option<&Act>) -> Vec<Chip> {
    let more = if fold.is_some() { SMALL_MORE } else { MORE };
    // In a narrow pane the first leaves room for how many more there are.
    let widest = if pictures.len() > 1 { room - more - CHIP_GAP } else { room };
    let side = |p: &Picture| -> (f64, f64) {
        if fold.is_some() {
            return ((p.width * SMALL / p.height).round().min(SMALL_WIDE.0).min(widest).max(SMALL_WIDE.1), SMALL);
        }
        let by = (TILE.0.min(widest) / p.width).min(TILE.1 / p.height).min(1.);
        ((p.width * by).round().max(TILE_LEAST.0), (p.height * by).round().max(TILE_LEAST.1))
    };
    let order: Vec<&Picture> = if fold.is_some() { pictures.iter().rev().collect() } else { pictures.iter().collect() };
    let mut shown = vec![];
    let mut wide = 0.;
    for (k, p) in order.iter().enumerate() {
        let (w, _) = side(p);
        let rest = if k + 1 < order.len() { more + CHIP_GAP } else { 0. };
        if k > 0 && wide + w + rest > room {
            break;
        }
        wide += w + CHIP_GAP;
        shown.push(*p);
    }
    let hidden = order.get(shown.len()).map(|p| (p.id.clone(), p.n));
    let count = order.len() - shown.len();
    if fold.is_some() {
        shown.reverse();
    }
    let high = shown.iter().map(|p| side(p).1).fold(0., f64::max);
    let mut x = 0.;
    let mut chips = vec![];
    let rest = |x: f64| Chip { picture: true, of: hidden.clone(), act: fold.cloned(), x, width: more, height: high, more: count, ..Chip::default() };
    if count > 0 && fold.is_some() {
        chips.push(rest(0.));
        x = more + CHIP_GAP;
    }
    for p in shown {
        let (w, h) = side(p);
        chips.push(Chip { name: p.name.clone(), picture: true, of: Some((p.id.clone(), p.n)), x, width: w, height: h, thumb: true, ..Chip::default() });
        x += w + CHIP_GAP;
    }
    if count > 0 && fold.is_none() {
        chips.push(rest(x));
    }
    chips
}

/// A thin line round a picture: one as dark as the chat's ground is seen to
/// end.
pub fn edge(p: &mut crate::app::card::Paint<'_, '_>, r: crate::app::sidebar::Rect, label: [u8; 3]) {
    let line = p.px(0.5).max(1);
    let around = crate::app::sidebar::Rect { x: r.x - line, y: r.y - line, width: r.width + 2 * line, height: r.height + 2 * line };
    p.fill(around, THUMB_RADIUS + 0.5, crate::app::card::tint(label, 0x24));
}

/// How wide the button that copies is.
pub const FOOT: f64 = 28.;

/// Whether a step is the setup of a new workspace. Each of several
/// repositories has one, by an id with its number behind from the second on.
fn is_setup(id: &str) -> bool {
    let number = id.strip_prefix(crate::chat::SETUP_STEP);
    number.is_some_and(|rest| rest.is_empty() || rest.strip_prefix('-').is_some_and(|n| n.parse::<u32>().is_ok()))
}

/// What is copied of an item: its words as they were written, or what a
/// step ran or looked at. A command leaves out the `cd` into the chat's own
/// folder, as its line does; one whose line has the way into another
/// repository is copied as it ran.
pub fn copied(item: &Item) -> &str {
    match item.kind.as_str() {
        "step" => {
            let what = item.str("what");
            line_of(item).filter(|line| what.is_empty() || what.ends_with(line)).unwrap_or(what)
        }
        _ => item.str("text"),
    }
}

/// What the agent says a step is for, in its own words.
pub fn about(item: &Item) -> Option<&str> {
    item.j.str("about").map(str::trim).filter(|about| !about.is_empty())
}

/// What a step is called where there is room for a line alone: what it is
/// for, else what it does, and whether that is the agent's words.
pub fn called(item: &Item) -> (String, bool) {
    let what = || line_of(item).unwrap_or(item.str("what")).lines().next().unwrap_or_default();
    (about(item).unwrap_or_else(what).to_owned(), about(item).is_some())
}

/// The letters of what stands behind the title of a step of `verb`: plain
/// ones for words, of a fixed width for a command, a path or a pattern.
pub(super) fn letters(verb: &str) -> Style {
    if matches!(verb, "agent" | "tool" | "ask") { Style::Entry } else { Style::Mono }
}

/// A command as the line of its step has it, where that is shorter.
fn line_of(item: &Item) -> Option<&str> {
    item.j.str("short").filter(|line| !line.is_empty())
}

/// "+42" and "−7", and whether it says what came: the lines of a change, each
/// side where it is not nought, as Changes says them.
pub fn counted(add: u64, del: u64) -> Vec<(String, bool)> {
    [(add, '+', true), (del, '−', false)].into_iter().filter(|(lines, ..)| *lines > 0).map(|(lines, sign, came)| (format!("{sign}{lines}"), came)).collect()
}

/// How many files a turn changed, in words.
pub fn of_files(n: u64) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

/// What a turn changed, as its button says it.
pub fn changed(files: u64, file: Option<&str>, place: &str) -> String {
    file.map_or_else(|| of_files(files), str::to_owned) + place
}

/// Where "2 failed" begins at the end of a folded line: it is red.
pub fn failing(label: &str) -> usize {
    label.rfind(" · ").filter(|_| label.ends_with(" failed")).map_or(label.len(), |at| at + " · ".len())
}

/// How many steps failed at last: of each kind those after the last that went
/// well. What was mended since is no failure any more.
fn failed<'b>(steps: impl DoubleEndedIterator<Item = &'b Item>) -> usize {
    let (mut well, mut n) = (HashSet::new(), 0);
    for step in steps.rev().filter(|step| step.kind == "step") {
        let bad = step.str("state") == "failed" || step.j.num("exit").is_some_and(|exit| exit != 0.);
        if !bad && step.str("state") == "done" {
            well.insert(step.str("verb"));
        }
        n += usize::from(bad && !well.contains(step.str("verb")));
    }
    n
}

/// How far chips reach to the right and down.
pub(super) fn reach(chips: &[Chip]) -> (f64, f64) {
    (chips.iter().map(|c| c.x + c.width).fold(0., f64::max), chips.iter().map(|c| c.y + c.height).fold(0., f64::max))
}

/// A line of a box: a diff's, a command's output, what was found.
#[derive(Debug, Clone, Default)]
pub struct BoxLine {
    pub number: String,
    pub text: String,
    /// Of what a command printed, the same in its colours.
    pub look: printed::Row,
    /// +1 added, -1 removed, 0 neither; `RAN` what a step ran, over what
    /// came of it, and `CUT` how much of that is left out.
    pub sign: i8,
}

/// Which side of what a step printed shows: a command's end, where it says
/// how it went; of what was read or found, the beginning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Beginning,
    End,
}

/// A line of the command a step ran, in its box.
pub const RAN: i8 = 2;
pub const CUT: i8 = 3;

/// How many lines a box shows at first of what a step ran or printed, and
/// how many more with each press.
pub const FIT: usize = 12;
pub const FIT_MORE: usize = 400;
/// The most the chat's program sends of what a step printed by itself; more
/// than that is all of it, as it was asked for.
pub const SENT: usize = 4 << 10;

/// What stands between a command and what it printed.
pub const RAN_GAP: f64 = 13.;
/// Between two texts of a folded turn, beyond a paragraph's space: work was
/// done between them that is out of sight.
const APART: f64 = 16.;

/// Where a step's words begin, right of its sign.
pub const TOLD: f64 = 24.;

/// Where the words after a step's verb begin, and where they end at most;
/// a Stop of its own takes its room at the end.
pub fn step_room(width: f64, verb: &str, right: &[(String, Ink)], stop: bool) -> (f64, f64) {
    let told: f64 = right.iter().map(|(s, _)| text::wide(Style::Figure, s)).sum::<f64>() + 6. * right.len().saturating_sub(1) as f64;
    let width = if stop { width - STOP - 10. } else { width };
    (15. + 9. + text::wide(Style::Tab, verb) + 9., width - told - 12.)
}

/// How wide a step's own Stop is, and how high.
pub const STOP: f64 = 52.;
pub const STOP_HIGH: f64 = 22.;

/// How many of a running command's last lines show under it.
const LIVE: usize = 5;

/// A message longer than this, in points, folds to the second; the
/// person's sooner, an answer only when a newer one is there.
const LONG_SAID: f64 = 460.;
/// A card of Moonship's words shows its first lines, and the rest with
/// Show All.
const CARD_LONG: f64 = 100.;
const CARD_FOLDED: f64 = 74.;
const FOLDED_SAID: f64 = 300.;
const LONG_TEXT: f64 = 1100.;
const FOLDED_TEXT: f64 = 620.;

/// What a command printed as it stands in a box `room` points wide: a line
/// longer than that goes on in the next.
fn printed_lines(out: &str, room: f64) -> Vec<BoxLine> {
    let rows = printed::lines(out).into_iter().flat_map(|line| printed::wrap(&line, room - 26., usize::MAX));
    rows.map(|look| BoxLine { text: printed::words(&look), look, ..BoxLine::default() }).collect()
}

/// Whether a step or a thought is over and went well: what Hide What
/// Worked folds away.
fn worked(item: &Item) -> bool {
    match item.kind.as_str() {
        "thought" => !item.open(),
        "step" => item.str("state") == "done" && item.j.num("exit").is_none_or(|e| e == 0.),
        _ => false,
    }
}

/// Whether a step went wrong: it failed, was stopped or refused, or its
/// command ended with another code than 0.
fn went_wrong(item: &Item) -> bool {
    item.kind == "step" && (matches!(item.str("state"), "failed" | "stopped" | "refused") || item.j.num("exit").is_some_and(|e| e != 0.))
}

/// The pictures written into an answer as `![words](path)`, which this
/// computer has: whole paths, or paths in the chat's folder, of a kind that
/// can be shown.
fn shown_pictures(text: &str, folder: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("![") {
        rest = &rest[at + 2..];
        let Some(close) = rest.find("](") else { break };
        let after = &rest[close + 2..];
        let Some(end) = after.find(')') else { break };
        let target = after[..end].split_whitespace().next().unwrap_or_default().trim_matches(['<', '>']);
        rest = &after[end..];
        let path = target.strip_prefix("file://").unwrap_or(target);
        let kind = path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default();
        if !matches!(kind.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") || path.contains("://") || path.split('/').any(|p| p == "..") {
            continue;
        }
        let whole = if path.starts_with('/') { path.to_owned() } else if !folder.is_empty() { format!("{}/{}", folder.trim_end_matches('/'), path.trim_start_matches("./")) } else { continue };
        if !found.contains(&whole) {
            found.push(whole);
        }
    }
    found
}

/// How tall a break in the conversation is, in points.
pub const DIVIDER: f64 = 36.;

/// What stands over what was said while nobody looked.
pub const NEW: &str = "New";

/// How high a button under a finished turn is, and the room between two.
pub const LINE: f64 = 30.;
const BESIDE: f64 = 6.;
/// What the button of a folder that was made in a turn does with it.
pub const BECOMES: &str = "Turn into Project…";

/// How wide the name of the one file that changed is there at most.
const NAMED: f64 = 260.;

/// "152K", "9.8K", "1.2M": a count of tokens, short.
pub fn tokens(n: f64) -> String {
    match n {
        n if n >= 999_500. => format!("{}M", (n / 100_000.).round() / 10.),
        n if n >= 9_950. => format!("{}K", (n / 1000.).round()),
        n if n >= 1000. => format!("{}K", (n / 100.).round() / 10.),
        n => format!("{}", n.round()),
    }
}

/// What an approval asked for, whole; nothing of a card that asked for
/// something else.
fn allowed(item: &Item) -> &str {
    if item.str("of") == "allow" { item.str("code") } else { "" }
}

/// The change an approval asked for, where it was one.
fn change_allowed(item: &Item) -> Option<&str> {
    item.j.str("diff").filter(|diff| !diff.is_empty() && !allowed(item).is_empty())
}

/// How long the words of a folded line stand at least while a turn runs, in
/// milliseconds.
const CALM: f64 = 1500.;

/// How many steps, in words.
pub fn of_steps(n: usize) -> String {
    format!("{n} step{}", if n == 1 { "" } else { "s" })
}

/// How a row's words are laid out, for laying them out again when the
/// row comes near the view after they were let go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lay {
    Said(f64),
    Markdown(f64),
    Thought(f64),
    Note(f64),
    /// Who sent a message the person did not, against the right over it.
    By(f64),
    /// What let a step run without asking.
    Why(f64),
    /// What a message quotes, whole.
    Quotes(f64),
}

/// An item's words laid out as a row shows them, but the diagrams written
/// at `texts`, which show as text.
pub fn lay(item: &Item, how: Lay, texts: &HashSet<usize>) -> Laid {
    match how {
        Lay::Said(most) => {
            let mut lines = vec![];
            // What it quotes has a line of its own.
            let words = item.str("text");
            let own = quoted(words).map_or(0, |(_, at)| at);
            let spans: Vec<Span> = text::plain(&words[own..]).into_iter().map(|span| Span { src: span.src + own, end: span.end + own, ..span }).collect();
            let height = text::paragraph(&spans, text::SAID, most, 0., 0., &mut lines);
            let widest = lines.iter().map(|l| l.runs.last().map_or(0., |r| r.x + r.width)).fold(0., f64::max);
            Laid { lines, height, widest, ..Laid::default() }
        }
        Lay::Markdown(room) => {
            let mut blocks = markdown::parse(item.str("text"), item.open());
            super::paths::link(&mut blocks, item);
            Laid { told: super::paths::told(item), ..drawing::laid(&blocks, room, Ink::Label, texts) }
        }
        // Agents write a thought as they write an answer: it reads as one,
        // in quieter letters.
        Lay::Thought(room) => drawing::laid(&markdown::parse(item.str("text"), item.open()), room, Ink::Secondary, texts),
        Lay::Note(room) => {
            let mut lines = vec![];
            let look = text::Look { style: Style::Entry, line: 20., ink: Ink::Label };
            let mut height = text::paragraph(&text::plain(item.str("text")), look, room, 0., 0., &mut lines);
            let more = item.str("more");
            if !more.is_empty() {
                height += text::paragraph(&text::plain(more), text::Look { ink: Ink::Secondary, ..look }, room, 0., height, &mut lines);
            }
            Laid { lines, height, widest: room, ..Laid::default() }
        }
        Lay::Why(room) => {
            let mut lines = vec![];
            let height = text::paragraph(&text::plain(item.str("why")), text::THOUGHT, room, 0., 0., &mut lines);
            Laid { lines, height, widest: room, ..Laid::default() }
        }
        Lay::Quotes(room) => {
            let quotes = quoted(item.str("text")).unwrap_or_default().0;
            let mut lines = vec![];
            let mut height = 0.;
            for (n, quote) in quotes.iter().enumerate() {
                height += if n > 0 { 10. } else { 0. };
                height += text::paragraph(&text::plain(&quote.text), text::THOUGHT, room, 0., height, &mut lines);
            }
            let widest = lines.iter().filter_map(|line| line.runs.last()).map(|run| run.x + run.width).fold(0., f64::max);
            Laid { lines, height, widest, ..Laid::default() }
        }
        Lay::By(most) => against_right(item.str("text"), text::Look { style: Style::Entry, line: 20., ink: Ink::Label }, most),
    }
}

/// What a press on a row does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Act {
    Turn(String),
    Run(String),
    Step(String),
    Thought(String),
    Changes(String),
    More(String),
    Note(String, String),
    SendAgain(String),
    /// A message that waits where the agent is, or one that was not sent,
    /// taken back into the field.
    DontSend(String),
    /// One that was not sent goes from the chat.
    Dismiss(String),
    /// A step's command into the clipboard.
    Copy(String),
    /// A step that goes on by itself stopped, and nothing else.
    Halt(String),
    /// A long message shown whole, or folded again; a step's command.
    Whole(String),
    /// More of what a step printed.
    Out(String),
    /// What a step printed into the clipboard, all of it.
    CopyOut(String),
    /// What ran in a turn, opened under it or closed.
    Ran(String),
    /// A turn opened, at a step of it with what that printed, or at its
    /// beginning.
    Into(String, Option<String>),
    /// A recording an agent made, by its path on this computer.
    Play(String),
    /// An action on a message (`under`): its id and the action's.
    Under(String, String),
    /// A repository on its way stopped, and what waits for it with it.
    Stop,
    /// The conversation back in the folder it was in.
    Undo,
    /// It is to go on in the folder that was made in this turn.
    Becomes(String),
}

#[derive(Debug, Clone)]
pub struct Row {
    /// The item it is of, or the first of those it stands for.
    pub id: String,
    pub part: u8,
    pub y: f64,
    pub height: f64,
    /// From the column's left, and how wide.
    pub x: f64,
    pub width: f64,
    pub body: Body,
    pub act: Option<Act>,
    /// How its words are laid out, where it has words.
    pub lay: Option<Lay>,
}

/// What the person opened or closed: turns, runs of steps, steps,
/// thoughts, long messages, what ran; and how much of the work shows.
#[derive(Debug, Default, Clone)]
pub struct Opened {
    pub turns: HashSet<String>,
    pub runs: HashSet<String>,
    pub steps: HashSet<String>,
    pub thoughts: HashSet<String>,
    pub whole: HashSet<String>,
    /// How many lines show of what a step printed, where more were asked for.
    pub out: HashMap<String, usize>,
    /// The turns under which What Ran is open.
    pub ran: HashSet<String>,
    /// The diagrams of each item that show as text, by where each was
    /// written in it.
    pub texts: HashMap<String, HashSet<usize>>,
    /// The plans whose lines take notes or have some, by their text's id.
    pub noted: HashMap<String, Noted>,
    /// The turn opened last whose steps are still on their way.
    pub coming: Option<String>,
    /// Answers in view as a newer one came: they stay whole.
    pub kept: HashSet<String>,
    pub shows: Steps,
    pub rev: u64,
}

/// What a plan is laid out with for the notes on its lines: whether it still
/// waits for an answer, and the room each of their cards takes.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Noted {
    pub waits: bool,
    pub rooms: Vec<Room>,
}

impl Opened {
    /// Whether the agent waits for an answer to the plan `id`: all of it is
    /// in sight then.
    fn waits(&self, id: &str) -> bool {
        self.noted.get(id).is_some_and(|noted| noted.waits)
    }

    /// Which diagrams of an item show as text.
    fn texts_of(&self, id: &str) -> &HashSet<usize> {
        static NONE: std::sync::LazyLock<HashSet<usize>> = std::sync::LazyLock::new(HashSet::new);
        self.texts.get(id).unwrap_or(&NONE)
    }

    /// Whether anything stands otherwise than it does by itself.
    pub fn any(&self) -> bool {
        [&self.turns, &self.runs, &self.steps, &self.thoughts, &self.whole].iter().any(|set| !set.is_empty()) || self.texts.values().any(|texts| !texts.is_empty())
    }

    pub fn toggle(&mut self, act: &Act) -> bool {
        let (set, id) = match act {
            Act::Turn(id) => (&mut self.turns, id),
            Act::Run(id) => (&mut self.runs, id),
            Act::Step(id) => (&mut self.steps, id),
            Act::Thought(id) => (&mut self.thoughts, id),
            Act::Whole(id) => (&mut self.whole, id),
            Act::Ran(id) => (&mut self.ran, id),
            _ => return false,
        };
        if !set.remove(id) {
            set.insert(id.clone());
        }
        self.rev += 1;
        true
    }
}

/// An item laid out, with its change, and the width and the text's size it
/// was laid out for.
type Kept = (u64, (i64, Size), Rc<Laid>);

/// Items laid out, kept by id until they change or the column does.
#[derive(Debug, Default)]
pub struct Cache {
    /// By item and part; or only how high it is, far from the view.
    laid: HashMap<(String, u8), Kept>,
    /// Plans with room under their lines, by their text's id, and what each
    /// was made of.
    noted: HashMap<String, Spread>,
    /// The words of the folded lines of the turn that runs, and since when
    /// each stands there.
    calm: HashMap<String, (String, f64)>,
    /// Whether pictures sent can be read here, to be shown as themselves.
    pub thumbs: bool,
}

/// A plan as it is laid out alone, with where its lines are then, and the
/// same with room under them.
#[derive(Debug)]
struct Spread {
    alone: Rc<Laid>,
    strips: Vec<Strip>,
    rooms: Vec<Room>,
    laid: Rc<Laid>,
}

impl Cache {
    fn get(&mut self, item: &Item, part: u8, how: Lay, opened: &Opened) -> Rc<Laid> {
        match opened.noted.get(&item.id) {
            Some(noted) if part == 0 => self.spread(item, how, opened, &noted.rooms),
            _ => {
                self.noted.remove(&item.id);
                self.alone(item, part, how, opened)
            }
        }
    }

    /// A plan with `rooms` under its lines: laid out once, and apart again
    /// only as the room changes, as with each row a note grows by.
    fn spread(&mut self, item: &Item, how: Lay, opened: &Opened, rooms: &[Room]) -> Rc<Laid> {
        let mut alone = self.alone(item, 0, how, opened);
        if alone.stub {
            // It was far from the view before it had any.
            self.laid.remove(&(item.id.clone(), 0));
            alone = self.alone(item, 0, how, opened);
        }
        let before = self.noted.remove(&item.id).filter(|before| Rc::ptr_eq(&before.alone, &alone));
        let spread = match before {
            Some(before) if before.rooms == rooms => before,
            before => {
                let strips = before.map_or_else(|| plan_lines::strips(&alone, item.str("text")), |before| before.strips);
                let laid = Rc::new(plan_lines::with_rooms(&alone, &strips, rooms));
                Spread { alone, strips, rooms: rooms.to_vec(), laid }
            }
        };
        let laid = spread.laid.clone();
        self.noted.insert(item.id.clone(), spread);
        laid
    }

    fn alone(&mut self, item: &Item, part: u8, how: Lay, opened: &Opened) -> Rc<Laid> {
        let key = (item.id.clone(), part);
        let (w, texts) = (laid_for(how), opened.texts_of(&item.id));
        if let Some((rev, at, laid)) = self.laid.get(&key)
            && *rev == item.rev
            && *at == w
            && laid.drawings.stands(texts)
        {
            return laid.clone();
        }
        let laid = Rc::new(lay(item, how, texts));
        self.laid.insert(key, (item.rev, w, laid.clone()));
        laid
    }

    /// What is laid out for a row near the view: its words again, if they
    /// were let go.
    pub fn near(&mut self, item: &Item, part: u8, how: Lay, opened: &Opened) -> Rc<Laid> {
        let key = (item.id.clone(), part);
        if let Some((rev, at, laid)) = self.laid.get(&key)
            && (laid.stub || *rev != item.rev || *at != laid_for(how))
        {
            let _ = (rev, at);
            self.laid.remove(&key);
        }
        self.get(item, part, how, opened)
    }

    /// Lets go of a row's words, keeping how high and wide they are.
    pub fn far(&mut self, id: &str, part: u8) -> Option<Rc<Laid>> {
        if part == 0 && self.noted.contains_key(id) {
            return None;
        }
        let (_, _, laid) = self.laid.get_mut(&(id.to_owned(), part))?;
        if laid.stub {
            return None;
        }
        *laid = Rc::new(Laid { height: laid.height, widest: laid.widest, stub: true, drawings: laid.drawings.far(), ..Laid::default() });
        Some(laid.clone())
    }

    /// Forgets what no row uses now.
    fn keep(&mut self, used: &HashSet<(String, u8)>) {
        if self.laid.len() > used.len() * 2 + 64 {
            self.laid.retain(|key, _| used.contains(key));
        }
        self.noted.retain(|id, _| used.contains(&(id.clone(), 0)));
    }
}

fn laid_for(how: Lay) -> (i64, Size) {
    let (Lay::Said(w) | Lay::Markdown(w) | Lay::Thought(w) | Lay::Note(w) | Lay::By(w) | Lay::Why(w) | Lay::Quotes(w)) = how;
    ((w * 4.).round() as i64, Size::now())
}

/// The words a row holds, laid out, to be put in place of others.
pub fn laid_slot(body: &mut Body) -> Option<&mut Rc<Laid>> {
    match body {
        Body::Bubble { laid, .. } | Body::Text { laid } | Body::Thought { laid } | Body::Note { laid, .. } | Body::Given { laid, .. } => Some(laid),
        Body::Told(told) => Some(&mut told.laid),
        _ => None,
    }
}

/// How long something took, as the drawings say it.
pub fn took(ms: f64) -> String {
    let s = (ms / 1000.).round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 if s.is_multiple_of(60) => format!("{} m", s / 60),
        60..3600 => format!("{} m {} s", s / 60, s % 60),
        _ => format!("{} h {} m", s / 3600, s % 3600 / 60),
    }
}

/// The rows of a conversation in a column `width` points wide, and their
/// height together.
pub struct Built {
    pub rows: Vec<Row>,
    pub height: f64,
    /// The agent's newest words in them.
    pub newest: Option<String>,
    /// The room between what is said of how the folder came to be and the
    /// rest of a short conversation (`arriving`), a part of the height.
    pub gap: f64,
}

struct Builder<'a> {
    c: &'a Conversation,
    cache: &'a mut Cache,
    opened: &'a Opened,
    width: f64,
    now: f64,
    /// How this window signs its answers.
    signature: String,
    rows: Vec<Row>,
    used: HashSet<(String, u8)>,
    y: f64,
    /// What the last row was, for the space above the next.
    last: Option<Kind>,
    /// Children of a sub-agent's step, by its id.
    children: HashMap<&'a str, Vec<&'a Item>>,
    /// The step an open approval asks for.
    asked: Option<String>,
    /// The agent's newest words: never folded for being long.
    newest: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    By,
    Bubble,
    Below,
    Fold,
    Text,
    Step,
    Box,
    Summary,
    Foot,
    Note,
    Files,
    Pictures,
    Divider,
    Told,
}

/// The agent's newest words, by their item: never folded for being long.
pub fn newest(c: &Conversation) -> Option<&str> {
    c.items.iter().rev().find(|i| i.kind == "text" && i.inside.is_none()).map(|i| i.id.as_str())
}

pub fn build(c: &Conversation, cache: &mut Cache, opened: &Opened, width: f64, now: f64) -> Built {
    let mut children: HashMap<&str, Vec<&Item>> = HashMap::new();
    for item in &c.items {
        if let Some(parent) = &item.inside {
            children.entry(parent.as_str()).or_default().push(item);
        }
    }
    // Each turn's items, wherever they lie: a message that waits may come
    // between them. A step at work from before all this is only counted.
    let items = || c.items.iter().filter(|item| !c.alone(item));
    let mut turns: HashMap<&str, Vec<&Item>> = HashMap::new();
    for item in items() {
        if item.kind == "turn" {
            turns.entry(item.id.as_str()).or_default();
        }
    }
    for item in items() {
        if let Some(turn) = item.turn.as_deref()
            && let Some(list) = turns.get_mut(turn)
        {
            list.push(item);
        }
    }
    let known: HashSet<&str> = turns.keys().copied().collect();
    let signature = super::line::signed();
    let asked = asked_step(c);
    let newest = newest(c);
    let mut b = Builder { c, cache, opened, width, now, signature, rows: vec![], used: HashSet::new(), y: 0., last: None, children, asked, newest };
    for item in items() {
        if item.inside.is_some() || item.turn.as_deref().is_some_and(|t| known.contains(t)) {
            continue;
        }
        if item.kind == "turn" {
            let inside = turns.remove(item.id.as_str()).unwrap_or_default();
            b.turn(item, &inside);
            continue;
        }
        // Items of a turn whose own item is not held: as they come.
        b.item(item, 0);
    }
    // While the agent compacts the conversation, it says so at the end.
    if c.phase() == "compacting" {
        b.y += b.space(Kind::Divider);
        let time = super::now::time(c.state.num("compacting"), now).unwrap_or_default();
        let row = Row { id: "compacting".into(), part: 0, y: b.y, height: DIVIDER, x: 0., width, body: Body::Divider { label: "Compacting the conversation".into(), sizes: time, running: true }, act: None, lay: None };
        b.rows.push(row);
        b.y += DIVIDER;
        b.last = Some(Kind::Divider);
    }
    let used = std::mem::take(&mut b.used);
    let (rows, height) = (b.rows, b.y);
    cache.keep(&used);
    if c.running().is_none() {
        cache.calm.clear();
    }
    Built { rows, height, newest: newest.map(str::to_owned), gap: 0. }
}

impl<'a> Builder<'a> {
    fn space(&self, kind: Kind) -> f64 {
        use Kind::*;
        let Some(last) = self.last else { return 0. };
        match (last, kind) {
            (_, Below) => 0.,
            (_, Divider) | (Divider, _) => 10.,
            (Told, Told | Step | Box) => 8.,
            (_, Told) => 14.,
            (Files, Bubble) => 6.,
            (By, Bubble | Files | By) => 2.,
            (Files, By) => 6.,
            (Foot, By | Bubble | Files) => 8.,
            (_, By | Bubble | Files) => 22.,
            (_, Foot) => 4.,
            (_, Pictures) => 6.,
            (Pictures, Step) => 8.,
            (Bubble | Below, Fold) => 16.,
            (_, Fold) => 8.,
            (Bubble | Below, Text) => 16.,
            (Text, Text) => 10.,
            (_, Text) => 8.,
            (Bubble | Below, Step) => 14.,
            (Text | Fold, Step) => 4.,
            (Note | Summary | Foot, Step) => 8.,
            (_, Step) => 0.,
            (_, Box) => 0.,
            (_, Summary) => 14.,
            (_, Note) => 14.,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push(&mut self, item: &Item, part: u8, kind: Kind, height: f64, x: f64, width: f64, body: Body, act: Option<Act>) {
        self.y += self.space(kind);
        self.rows.push(Row { id: item.id.clone(), part, y: self.y, height, x, width, body, act, lay: None });
        self.y += height;
        self.last = Some(kind);
    }

    fn laid(&mut self, item: &Item, part: u8, how: Lay) -> Rc<Laid> {
        self.used.insert((item.id.clone(), part));
        self.cache.get(item, part, how, self.opened)
    }

    /// What stands under a message, against its right.
    fn below(&mut self, item: &Item, below: Option<Below>) {
        let Some(below) = below else { return };
        let wide = below.wide();
        self.push(item, 8, Kind::Below, below.high(), self.width - wide, wide, Body::Below(below), None);
    }

    /// The pictures of steps under a line that folds them away, small.
    fn folded(&mut self, of: &Item, steps: &[&Item], fold: &Act) {
        let seen: Vec<Picture> = steps.iter().flat_map(|step| pictures(step)).collect();
        if seen.is_empty() {
            return;
        }
        let chips = tiles(&seen, self.width, Some(fold));
        let (wide, high) = reach(&chips);
        self.push(of, 5, Kind::Pictures, high, 0., wide, Body::Files { chips }, None);
    }

    /// Says how the last row's words are laid out.
    fn laid_by(&mut self, how: Lay) {
        if let Some(row) = self.rows.last_mut() {
            row.lay = Some(how);
        }
    }

    fn turn(&mut self, turn: &'a Item, inside: &[&'a Item]) {
        let end = turn.j.str("end");
        let opened = self.opened.turns.contains(&turn.id);
        if let Some(end) = end {
            let ms = turn.j.num("ms");
            // One its plan stopped did not fail: it waits for its plan.
            let warn = end == "failed" && turn.j.str("by") == Some("plan");
            // One a message sent into it cut short (0.29).
            let cut = end == "stopped" && turn.j.str("by") == Some("message");
            let label = match (end, ms) {
                _ if warn => crate::plan_stop::fold(ms.filter(|ms| *ms >= 1000.).map(took)),
                (_, Some(ms)) if cut && ms >= 1000. => format!("Cut short after {}", took(ms)),
                _ if cut => "Cut short".into(),
                ("done", Some(ms)) if ms >= 1000. => format!("Worked for {}", took(ms)),
                ("stopped", Some(ms)) if ms >= 1000. => format!("Stopped after {}", took(ms)),
                ("failed", Some(ms)) if ms >= 1000. => format!("Failed after {}", took(ms)),
                ("stopped", _) => "Stopped".into(),
                ("failed", _) => "Failed".into(),
                // Lost unseen: no time can be told.
                ("unknown", _) => "Cut off".into(),
                _ => "Worked".into(),
            };
            // What it folds: how many steps, as the program told it or once
            // all of them are held.
            let lacks = self.c.lacks(turn);
            let counted = || inside.iter().filter(|i| i.kind == "step" && i.inside.is_none()).count();
            let steps = self.c.steps_of(&turn.id).unwrap_or_else(|| if self.c.follows(turn) { counted() } else { 0 });
            let label = if steps > 0 { format!("{label} · {}", of_steps(steps)) } else { label };
            let label = label + &wrong(inside.iter().copied().filter(|i| i.inside.is_none()));
            let messages = self.opened.shows == Steps::Messages;
            // Folded: what the person said into it and the answer to that,
            // its last words, and what asks for a hand; where what worked is
            // hidden, what went wrong stays in sight too.
            let wrong = self.opened.shows == Steps::HideWorked;
            let last = inside.iter().rposition(|i| i.kind == "text" && i.inside.is_none());
            let answers = answers(inside);
            let known = self.opened;
            // It did nothing but answer, or compact.
            let idle = !lacks && inside.iter().all(|i| answers_alone(i));
            let shown = |k: usize, item: &Item| match item.kind.as_str() {
                "user" => true,
                "ask" => decided(item),
                "text" => Some(k) == last || answers.contains(&k) || known.waits(&item.id),
                "note" => item.j.get("action").is_some() || matches!(item.str("tone"), "warn" | "bad") && Some(k) > last || matches!(item.str("of"), "cut" | "again") || idle && item.str("of") == "compact",
                "step" => wrong && went_wrong(item) && Some(k) < last,
                _ => false,
            };
            // A turn that did nothing but answer folds to nothing, nor one
            // that only compacted, whose note stays in sight; one that was
            // stopped, failed or was lost says so, steps or not. Where only
            // messages show, a turn that went well has no line.
            let hidden = end == "done" && (messages || idle);
            // What the turn left running in the background is in sight until
            // it ends, and what went wrong after its last words.
            let stays = |k: usize, i: &Item| i.kind == "step" && (doing(i) && (!messages || known.steps.contains(&i.id)) || wrong && went_wrong(i) && !doing(i) && Some(k) > last);
            if !hidden || opened {
                // Where all it has is in sight, there is nothing to open.
                let opens = opened || lacks || inside.iter().enumerate().any(|(k, i)| lies(i, known) && !shown(k, i) && !stays(k, i));
                self.push(turn, 0, Kind::Fold, 28., 0., self.width, Body::Fold { label, open: opened, warn }, opens.then(|| Act::Turn(turn.id.clone())));
            }
            if opened && lacks && known.coming.as_ref() == Some(&turn.id) {
                let label = if steps > 0 { format!("Opening {}", of_steps(steps)) } else { "Opening".into() };
                self.push(turn, 12, Kind::Divider, DIVIDER, 0., self.width, Body::Divider { label, sizes: String::new(), running: true }, None);
            }
            // While something of it is missing it stands as it did.
            if opened && !lacks {
                self.run_of(inside, false);
            } else {
                let steps: Vec<&Item> = inside.iter().copied().filter(|i| i.kind == "step").collect();
                if !messages {
                    self.folded(turn, &steps, &Act::Turn(turn.id.clone()));
                }
                let mut left_out = false;
                for (k, item) in inside.iter().enumerate() {
                    if shown(k, item) && item.inside.is_none() {
                        // What it said before the work left out here is not
                        // one text with what it said after.
                        if std::mem::take(&mut left_out) && item.kind == "text" && self.last == Some(Kind::Text) {
                            self.y += APART;
                        }
                        self.item(item, 0);
                    } else {
                        left_out = true;
                    }
                }
                let left: Vec<&'a Item> = inside.iter().enumerate().filter(|(k, i)| i.inside.is_none() && stays(*k, i)).map(|(_, i)| *i).collect();
                self.each(&left);
            }
            // A turn that failed or was lost is told once: by the program's
            // note, else by its fold.
            self.came_to(turn, inside, cut);
        } else {
            // For how long it has worked, where that will stand once it is
            // over: over what will fold then.
            // While it asks, it is the person it waits for.
            let began = turn.j.num("began").filter(|began| *began > 0. && *began <= self.now);
            let asks = self.c.phase() == "asking";
            let works = || began.filter(|_| !inside.iter().all(|i| answers_alone(i) || i.open())).map(|began| format!("Working for {}", took((self.now - began).max(1000.))));
            let label = if asks { Some("Waiting for you".to_owned()) } else { works() };
            if let Some(label) = label.filter(|_| self.opened.shows != Steps::Messages) {
                self.push(turn, 0, Kind::Fold, 28., 0., self.width, Body::Fold { label, open: false, warn: asks }, None);
            }
            self.run_of(inside, true);
        }
    }

    /// What stands under a finished turn: what it changed and what ran in
    /// it, a button each, and what can be done with its last words; on one
    /// line while there is room, else the last as signs alone, else each
    /// under the other. Under them what ran, opened.
    fn came_to(&mut self, turn: &Item, inside: &[&'a Item], cut: bool) {
        // How far the line under the turn goes, and where it is.
        let mut line: Option<(f64, f64)> = None;
        if let Some(sum) = several::sum(&turn.j).filter(|sum| sum.files > 0) {
            let least = 11. + 14. + 8. + 11.;
            let lines = |add, del| counted(add, del).iter().map(|(words, _)| 8. + text::wide(Style::Entry, words)).sum::<f64>();
            // In a narrow pane at the largest letters the files stand alone.
            let room = self.width - least - text::wide(Style::Entry, &of_files(sum.files));
            let (add, del) = if lines(sum.add, sum.del) <= room { (sum.add, sum.del) } else { (0, 0) };
            let rest = least + lines(add, del);
            // Of a long name the end: what ran has its room beside it.
            let named = |name: String| text::folder(&name, Style::Entry, (self.width - rest).min(NAMED));
            let file = sum.file.clone().or_else(|| only_file(inside).filter(|_| sum.files == 1)).map(named);
            let wide = |place: &str| rest + text::wide(Style::Entry, &changed(sum.files, file.as_deref(), place));
            let place = sum.place(|place| wide(place) <= self.width);
            let width = wide(&place);
            self.under_turn(turn, &mut line, 2, (width, LINE), Body::Summary { files: sum.files, file, place, add, del }, Act::Changes(turn.id.clone()));
        }
        // Not while its agent works: then the folder may not be done.
        if let Some(made) = turn.made().filter(|_| !self.c.at_work()) {
            let least = 11. + 14. + 8. + 4. + text::wide(Style::Entry, BECOMES) + 11.;
            let name = page::cut(Style::Tab, &visible(&made.name), (self.width - least).min(NAMED) as i32, 1.);
            let width = least + text::wide(Style::Tab, &name);
            self.under_turn(turn, &mut line, 3, (width, LINE), Body::Becomes { name }, Act::Becomes(turn.id.clone()));
        }
        let ran = turn.j.get("ran").and_then(|ran| Some((ran, ran::said(ran)?)));
        let open = ran.is_some() && self.opened.ran.contains(&turn.id);
        if let Some((_, (sign, words))) = &ran {
            let (words, width, height) = ran::button(words, self.width);
            self.under_turn(turn, &mut line, 10, (width, height), Body::Ran { sign: *sign, words, open }, Act::Ran(turn.id.clone()));
        }
        // What it came to can be copied: beside those, where there is room,
        // else right under them or its words.
        let last = inside.iter().rfind(|i| i.kind == "text" && i.inside.is_none());
        if let (Some(last), Some(row)) = (last, self.rows.last()) {
            let actions = under::actions(self.c, last, Under::Answer);
            let beside = line.and_then(|(y, end)| Some((y, end + BESIDE, under::fitting(&actions, self.width - end - BESIDE)?)));
            if let Some((y, x, actions)) = beside {
                self.rows.push(Row { id: last.id.clone(), part: 6, y, height: LINE, x, width: under::width(&actions), body: Body::Foot { actions }, act: None, lay: None });
            } else if line.is_some() || row.id == last.id || cut && row.id == format!("cut-{}", turn.id) {
                let actions = under::fitting(&actions, self.width + 6.).unwrap_or(actions);
                self.push(last, 6, Kind::Foot, 24., -6., under::width(&actions), Body::Foot { actions }, None);
            }
        }
        if open && let Some((ran, _)) = &ran {
            let steps = inside.iter().filter(|i| i.kind == "step");
            let pictures = if ran.num("pictures").is_some_and(|n| n > 0.) { steps.flat_map(|step| pictures(step)).collect() } else { Vec::new() };
            let of = ran::Of { turn: &turn.id, access: turn.j.str("access"), pictures, here: self.cache.thumbs, answer: &|told| self.answer_of(told), named: &|name| several::called(&turn.j, name) };
            let (lines, height) = ran::lines(ran, &of, self.width, self.now);
            if !lines.is_empty() {
                self.y += 9.;
                self.push(turn, 11, Kind::Box, height, 0., self.width, Body::WhatRan { lines }, None);
            }
        }
    }

    /// A button under a finished turn: beside those before it, which end where
    /// `line` says, while there is room for it.
    fn under_turn(&mut self, turn: &Item, line: &mut Option<(f64, f64)>, part: u8, (width, height): (f64, f64), body: Body, act: Act) {
        match *line {
            Some((y, end)) if height == LINE && end + BESIDE + width <= self.width => {
                let x = end + BESIDE;
                self.rows.push(Row { id: turn.id.clone(), part, y, height, x, width, body, act: Some(act), lay: None });
                *line = Some((y, x + width));
            }
            _ => {
                // Under those, close as they are one.
                if line.is_some() {
                    self.y += BESIDE - self.space(Kind::Summary);
                }
                self.push(turn, part, Kind::Summary, height, 0., width, body, Some(act));
                // Beside one of two lines stands nothing.
                *line = Some((self.y - height, if height == LINE { width } else { f64::INFINITY }));
            }
        }
    }

    /// An answer that What Ran tells, in the words of its card's own line: of
    /// one not held here, or with a standing yes, as the turn tells it.
    fn answer_of(&self, told: &crate::chat::js::J) -> ran::Answer {
        let what = told.str("what").unwrap_or_default();
        let said = told.str("said").unwrap_or_default();
        let card = told.str("ask").and_then(|id| self.c.get(id)).filter(|item| item.kind == "ask" && said != "always");
        let line = text::as_is(what).lines().next().unwrap_or_default().to_owned();
        if let Some(card) = card {
            let answer = self.answered(card);
            // A card may name in its question alone what it is about.
            return if answer.code.is_empty() { ran::Answer { code: line, ..answer } } else { answer };
        }
        let by = self.signed(told.str("by").unwrap_or_default());
        match said {
            "always" => ran::Answer { said: line, code: String::new(), by, yes: true },
            "yes" => ran::Answer { said: "Allowed".into(), code: line, by, yes: true },
            "no" => ran::Answer { said: "Not allowed:".into(), code: line, by, yes: false },
            _ => ran::Answer { said: "Answered".into(), code: line, by, yes: false },
        }
    }

    /// Who gave an answer, by how they signed it: nothing where they did not.
    fn signed(&self, by: &str) -> String {
        match by {
            "" => String::new(),
            by if by == self.signature => "you, here".to_owned(),
            // A Helper's opener answers it, too.
            by if self.c.state.flag("helper") && by.starts_with("Terminal ") => by.to_owned(),
            by => format!("you, on {by}"),
        }
    }

    /// A card answered, in the words of its line.
    fn answered(&self, item: &Item) -> ran::Answer {
        let answer = item.j.get("answer").cloned().unwrap_or_default();
        let choice = answer.str("choice").unwrap_or_default();
        let named = item.j.arr("choices").iter().find(|c| c.str("id") == Some(choice)).cloned();
        let yes = named.as_ref().is_none_or(|c| !c.flag("no"));
        let said = if item.str("state") == "gone" {
            format!("{} (withdrawn)", item.str("title"))
        } else if item.str("of") == "allow" && of_trust(item) {
            if yes { "Trusted" } else { "Not trusted:" }.into()
        } else {
            match named.as_ref().and_then(|c| c.str("name")) {
                Some(name) if yes && name.starts_with("Allow") && !name.contains(' ') => "Allowed".into(),
                Some(name) if !yes && name.starts_with("Don’t Allow") => if item.str("code").is_empty() { "Not allowed" } else { "Not allowed:" }.into(),
                Some(name) if !yes && !item.str("code").is_empty() => format!("{name}:"),
                Some(name) => name.to_owned(),
                None => "Answered".into(),
            }
        };
        // A change goes by its file's name.
        let whole = allowed(item);
        let last = |folder: &str| folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_owned();
        let several = crate::app::page::names(&folders_of(item).map(last).collect::<Vec<_>>());
        let one = last(item.str("what"));
        let line = match change_allowed(item) {
            // The names of all that were asked about.
            _ if of_trust(item) && !several.is_empty() => several.as_str(),
            Some(_) => item.str("what"),
            None if of_trust(item) => one.as_str(),
            None => item.j.str("short").filter(|s| !s.is_empty() && !whole.is_empty()).unwrap_or(whole),
        };
        let code = text::as_is(line).lines().next().unwrap_or_default().to_owned();
        let code = if item.j.flag("drawn") { code.trim_end_matches('␊').to_owned() } else { code };
        ran::Answer { said, code, by: self.signed(answer.str("by").unwrap_or_default()), yes }
    }

    /// What went on in the steps folded into the line that begins with `first`.
    /// While the turn runs its words change no quicker than they are read,
    /// however quickly the steps end; it is built anew each second, and says
    /// the newest then.
    fn summed(&mut self, first: &str, steps: &[&Item], live: bool) -> String {
        let label = summary(steps.iter().copied()) + &wrong(steps.iter().copied());
        if !live {
            return label;
        }
        if let Some((said, since)) = self.cache.calm.get(first)
            && (*said == label || (0. ..CALM).contains(&(self.now - since)))
        {
            return said.clone();
        }
        self.cache.calm.insert(first.to_owned(), (label.clone(), self.now));
        label
    }

    /// The items of a turn that runs, or of one opened: steps in a row
    /// beyond the last three fold into one line while it runs.
    fn run_of(&mut self, inside: &[&'a Item], live: bool) {
        // While it runs, a finished thought of under five seconds is no
        // line of its own; the live one is.
        let kept: Vec<&'a Item>;
        let inside = if live {
            kept = inside.iter().copied().filter(|i| !brief(i) || self.opened.thoughts.contains(&i.id)).collect();
            &kept[..]
        } else {
            inside
        };
        match self.opened.shows {
            Steps::Everything => {}
            // Only what was said: no step, no thought, no plan; but a step
            // the person opened, from the strip of what goes on by itself.
            Steps::Messages => {
                let steps = &self.opened.steps;
                let shown: Vec<&'a Item> = inside.iter().copied().filter(|i| i.inside.is_none() && (!is_step(i) && i.kind != "plan" || i.kind == "step" && steps.contains(&i.id))).collect();
                for item in shown {
                    self.item(item, 0);
                }
                return;
            }
            // What went well folds into one line for each run of it, which
            // says what it did and opens with a press.
            Steps::HideWorked => {
                // A thought the person opened stays as it ends.
                let opened = self.opened;
                let worked = |item: &Item| worked(item) && !(item.kind == "thought" && opened.thoughts.contains(&item.id));
                let mut k = 0;
                // Sub-agents of one line stay together until all ended well.
                while k < inside.len() {
                    let item = inside[k];
                    if item.inside.is_some() || (item.kind == "plan" && live) {
                        k += 1;
                        continue;
                    }
                    if let Some((group, after)) = group_at(inside, k) {
                        self.each(&group);
                        k = after;
                        continue;
                    }
                    if !worked(item) {
                        self.item(item, 0);
                        k += 1;
                        continue;
                    }
                    let mut end = k;
                    while end < inside.len() && (worked(inside[end]) && group_at(inside, end).is_none() || inside[end].inside.is_some()) {
                        end += 1;
                    }
                    // Thoughts that ended are of what went well: they go.
                    let run: Vec<&'a Item> = inside[k..end].iter().copied().filter(|i| i.inside.is_none() && i.kind != "thought").collect();
                    k = end;
                    let Some(first) = run.first() else { continue };
                    let open = self.opened.runs.contains(&first.id);
                    if run.len() > 1 {
                        let label = self.summed(&run[0].id, &run, live);
                        self.push(run[0], 3, Kind::Step, 28., 0., self.width, Body::Fold { label, open, warn: false }, Some(Act::Run(run[0].id.clone())));
                    }
                    if open || run.len() == 1 {
                        self.each(&run);
                    }
                }
                return;
            }
        }
        let mut k = 0;
        while k < inside.len() {
            let item = inside[k];
            if item.inside.is_some() {
                k += 1;
                continue;
            }
            if let Some((group, after)) = group_at(inside, k) {
                self.each(&group);
                k = after;
                continue;
            }
            if live && is_step(item) {
                let mut end = k;
                while end < inside.len() && (is_step(inside[end]) && group_at(inside, end).is_none() || inside[end].inside.is_some()) {
                    end += 1;
                }
                let run: Vec<&'a Item> = inside[k..end].iter().copied().filter(|i| i.inside.is_none()).collect();
                let finished = run.iter().filter(|i| !doing(i)).count();
                let folded = finished.saturating_sub(3);
                if folded > 1 {
                    let open = self.opened.runs.contains(&run[0].id);
                    let away: Vec<&Item> = run.iter().copied().filter(|i| !doing(i)).take(folded).collect();
                    let label = self.summed(&run[0].id, &away, live);
                    let act = Act::Run(run[0].id.clone());
                    self.push(run[0], 3, Kind::Step, 28., 0., self.width, Body::Fold { label, open, warn: false }, Some(act.clone()));
                    if !open {
                        self.folded(run[0], &away, &act);
                        let left: Vec<&'a Item> = run.iter().copied().filter(|step| !away.iter().any(|gone| gone.id == step.id)).collect();
                        self.each(&left);
                        k = end;
                        continue;
                    }
                }
                self.each(&run);
                k = end;
                continue;
            }
            if item.kind == "plan" && live {
                // A running turn's plan is over the composer.
                k += 1;
                continue;
            }
            let (row, after) = in_a_row(inside, k);
            self.each(&row);
            k = after;
        }
    }

    /// The rows of `items`: three sub-agents or more begun in a row are one
    /// line, which opens to them (0.49), so that a wide search does not push
    /// away what was said. One that waits for the person stays in sight.
    fn each(&mut self, items: &[&'a Item]) {
        let mut k = 0;
        while let Some(first) = items.get(k) {
            let group = &items[k..k + items[k..].iter().take_while(|item| is_agent(item)).count()];
            if group.len() < GROUP {
                self.item(first, 0);
                k += 1;
                continue;
            }
            k += group.len();
            let act = Act::Run(format!("{}/agents", first.id));
            let open = matches!(&act, Act::Run(id) if self.opened.runs.contains(id));
            let of = |state: &str| group.iter().filter(|item| item.str("state") == state).count();
            let states = [(of("doing"), "working"), (of("failed"), "failed"), (of("stopped"), "stopped")];
            let what = states.iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect::<Vec<_>>().join(", ");
            let spins = states[0].0 > 0;
            let began = group.iter().filter_map(|item| item.j.num("began")).filter(|began| *began > 1e12).fold(f64::INFINITY, f64::min);
            let over = group.iter().filter_map(|item| Some(item.j.num("began")? + item.j.num("ms")?)).fold(0., f64::max);
            let until = if spins { self.now } else { over };
            let right = Some(until - began).filter(|ms| ms.is_finite() && *ms >= 1000.).map(|ms| (took(ms), Ink::Tertiary)).into_iter().collect();
            let ink = if states[1].0 > 0 { Ink::Red } else { Ink::Tertiary };
            let verb = format!("{} sub-agents", group.len());
            let body = Body::Step { icon: Icon::Agent, ink, verb, told: false, what, letters: letters("agent"), right, depth: 0, opens: true, open, spins, stop: false };
            self.push(first, 12, Kind::Step, 28., 0., self.width, body, Some(act));
            for item in group {
                let asks = self.asked.as_deref().is_some_and(|asked| asked == item.id || self.children.get(item.id.as_str()).is_some_and(|kids| kids.iter().any(|kid| kid.id == asked)));
                if open || asks {
                    self.item(item, 1);
                }
            }
        }
    }

    fn item(&mut self, item: &'a Item, depth: usize) {
        let width = self.width;
        let indent = 25. * depth as f64 + if depth > 0 { 12.5 } else { 0. };
        match item.kind.as_str() {
            "user" => {
                if item.str("state") == "waiting" {
                    return;
                }
                // What a part of Moonship gave the agent is Moonship's,
                // never the person's: a line that says whose it is, and its
                // words at the left as a card, folded to their first lines.
                if let Some(part) = crate::chat::part_of(&item.j) {
                    let verb = format!("Moonship · {part}");
                    self.push(item, 0, Kind::Step, 28., indent, width - indent, Body::Step { icon: Icon::PullRequest, ink: Ink::Accent, verb, told: false, what: String::new(), letters: Style::Entry, right: Vec::new(), depth, opens: false, open: false, spins: false, stop: false }, None);
                    let room = width - indent - 22.;
                    let laid = self.laid(item, 1, Lay::Markdown(room));
                    let long = laid.folds(CARD_LONG, CARD_FOLDED);
                    let whole = self.opened.whole.contains(&item.id);
                    let height = if long && !whole { CARD_FOLDED } else { laid.height };
                    self.push(item, 1, Kind::Text, height, indent + 22., room, Body::Text { laid }, None);
                    self.laid_by(Lay::Markdown(room));
                    if long {
                        let label = if whole { "Show Less" } else { "Show All" }.to_owned();
                        self.push(item, 7, Kind::Fold, 28., indent + 22., room, Body::Fold { label, open: whole, warn: false }, Some(Act::Whole(item.id.clone())));
                    }
                    return;
                }
                // What was sent with it, over it, to the right as it is.
                let files = item.j.arr("files");
                if !files.is_empty() {
                    let room = width * 0.8;
                    let mut chips = vec![];
                    let (mut x, mut y, mut widest) = (0., 0., 0f64);
                    // Pictures that can be read here are themselves, side by
                    // side, as many as go, then how many more; the rest
                    // are chips.
                    let readable = |f: &crate::chat::js::J| {
                        let kind = f.str("type").unwrap_or_default();
                        self.cache.thumbs && f.str("path").is_some_and(|p| p.starts_with('/')) && kind.starts_with("image/") && kind != "image/svg+xml"
                    };
                    // Those that say how large they are are asked of the chat
                    // itself, wherever it is.
                    let told = pictures(item);
                    let is_told = |f: &crate::chat::js::J| f.num("w").is_some_and(|w| w >= 1.) && f.num("h").is_some_and(|h| h >= 1.);
                    if !told.is_empty() {
                        chips = tiles(&told, room, None);
                        (widest, y) = reach(&chips);
                        y += CHIP_GAP;
                        let top = y;
                        // Their line ends at their foot.
                        chips.iter_mut().for_each(|c| c.y = top - CHIP_GAP - c.height);
                    }
                    let readable = |f: &crate::chat::js::J| !is_told(f) && readable(f);
                    let pictures: Vec<&crate::chat::js::J> = files.iter().filter(|f| readable(f)).collect();
                    // As many as go beside each other, with room for "+3"
                    // where there are more.
                    let fit = |n: usize, more: bool| n as f64 * (THUMB.0 + CHIP_GAP) + if more { MORE + CHIP_GAP } else { 0. } <= room + CHIP_GAP;
                    let shown = if pictures.len() <= THUMBS_MOST && fit(pictures.len(), false) {
                        pictures.len()
                    } else {
                        (1..=THUMBS_MOST.min(pictures.len())).rev().find(|&n| fit(n, n < pictures.len())).unwrap_or(1)
                    };
                    for f in &pictures[..shown] {
                        let (w, h) = (THUMB.0.min(room), THUMB.1);
                        chips.push(Chip { name: f.str("name").unwrap_or("picture").to_owned(), picture: true, path: f.str("path").unwrap_or_default().to_owned(), x, y, width: w, height: h, thumb: true, ..Chip::default() });
                        x += w + CHIP_GAP;
                        widest = widest.max(x - CHIP_GAP);
                    }
                    if pictures.len() > shown {
                        chips.push(Chip { picture: true, x, y, width: MORE, height: THUMB.1, more: pictures.len() - shown, ..Chip::default() });
                        x += MORE + CHIP_GAP;
                        widest = widest.max(x - CHIP_GAP);
                    }
                    if !pictures.is_empty() {
                        (x, y) = (0., y + THUMB.1 + CHIP_GAP);
                    }
                    for f in files.iter().filter(|f| !readable(f) && !is_told(f)) {
                        let name = f.str("name").unwrap_or("file").to_owned();
                        let w = (11. + 15. + 8. + text::wide(Style::Entry, &name) + 12.).min(room);
                        if x > 0. && x + w > room {
                            (x, y) = (0., y + CHIP + CHIP_GAP);
                        }
                        let picture = f.str("type").is_some_and(|t| t.starts_with("image/"));
                        chips.push(Chip { name, picture, path: f.str("path").unwrap_or_default().to_owned(), x, y, width: w, height: CHIP, ..Chip::default() });
                        x += w + CHIP_GAP;
                        widest = widest.max(x - CHIP_GAP);
                    }
                    let _ = (x, y);
                    let high = chips.iter().map(|c| c.y + c.height).fold(0., f64::max);
                    // Each line of chips ends at the right.
                    let mut lines: Vec<f64> = chips.iter().map(|c| c.y + c.height).collect();
                    lines.dedup();
                    for &line in &lines {
                        let end = chips.iter().filter(|c| c.y + c.height == line).map(|c| c.x + c.width).fold(0., f64::max);
                        for c in chips.iter_mut().filter(|c| c.y + c.height == line) {
                            c.x += widest - end;
                        }
                    }
                    self.push(item, 2, Kind::Files, high, width - widest, widest, Body::Files { chips }, None);
                }
                let most = (width * 0.8 - 28.).max(40.);
                let below = Below::of(self.c, item, most, width);
                if item.str("text").trim().is_empty() && !files.is_empty() {
                    self.below(item, below);
                    return;
                }
                // What it quotes, in a quiet line that opens to all of it.
                if let Some((quotes, _)) = quoted(item.str("text")) {
                    let key = format!("{}/quotes", item.id);
                    let open = self.opened.runs.contains(&key);
                    let more = if quotes.len() > 1 { format!(" and {} more", quotes.len() - 1) } else { String::new() };
                    let (from, first) = (format!("{}{more}", quotes[0].from), quotes[0].first());
                    let wide = (22. + text::wide(Style::Entry, &from) + 8. + text::wide(Style::Entry, &first) + 20.).min(most + 28.);
                    self.push(item, 14, Kind::By, 24., width - wide, wide, Body::Quoted { from, first, open }, Some(Act::Run(key)));
                    if open {
                        let laid = self.laid(item, 15, Lay::Quotes(most));
                        self.push(item, 15, Kind::By, laid.height + 4., width - 14. - laid.widest, laid.widest, Body::Thought { laid }, None);
                        self.laid_by(Lay::Quotes(most));
                    }
                }
                let laid = self.laid(item, 0, Lay::Said(most));
                let bubble = (laid.widest + 28.).min(width * 0.8);
                // A long message of one's own folds, with Show All.
                let long = laid.height > LONG_SAID;
                let whole = self.opened.whole.contains(&item.id);
                let high = if long && !whole { FOLDED_SAID } else { laid.height };
                // What can be done with it stands at its left.
                let actions = under::beside(&under::actions(self.c, item, Under::Said), width - bubble - under::ASIDE);
                self.push(item, 0, Kind::Bubble, high + 18., width - bubble, bubble, Body::Bubble { laid, actions }, None);
                self.laid_by(Lay::Said(most));
                if long {
                    let label = if whole { "Show Less" } else { "Show All" }.to_owned();
                    let wide = text::wide(Style::Fold, &label) + 20.;
                    self.y -= 12.;
                    self.push(item, 7, Kind::Fold, 28., width - wide, wide, Body::Fold { label, open: whole, warn: false }, Some(Act::Whole(item.id.clone())));
                }
                self.below(item, below);
            }
            "text" => {
                if item.str("text").trim().is_empty() {
                    return;
                }
                let room = width - indent;
                let laid = self.laid(item, 0, Lay::Markdown(room));
                // A long answer before the newest folds, with Show All.
                let long = depth == 0 && !item.open() && laid.folds(LONG_TEXT, FOLDED_TEXT) && self.newest != Some(item.id.as_str()) && !self.opened.waits(&item.id) && !self.opened.kept.contains(&item.id);
                let whole = self.opened.whole.contains(&item.id);
                let height = if long && !whole { FOLDED_TEXT } else { laid.height };
                self.push(item, 0, Kind::Text, height, indent, room, Body::Text { laid }, None);
                self.laid_by(Lay::Markdown(room));
                if long {
                    let label = if whole { "Show Less" } else { "Show All" }.to_owned();
                    self.push(item, 7, Kind::Fold, 28., indent, room, Body::Fold { label, open: whole, warn: false }, Some(Act::Whole(item.id.clone())));
                }
                // The pictures an answer names, as its chat tells them, from
                // wherever it is (0.31): as a step's are.
                let named = pictures(item);
                if !named.is_empty() && !item.open() {
                    let chips = tiles(&named, room, None);
                    let (wide, high) = reach(&chips);
                    self.y += 4.;
                    self.push(item, 9, Kind::Pictures, high, indent, wide, Body::Files { chips }, None);
                } else if self.cache.thumbs && !item.open() {
                    // The pictures an answer shows, of this computer: as tiles.
                    let folder = self.c.folder();
                    let shown = shown_pictures(item.str("text"), folder);
                    if !shown.is_empty() {
                        let mut chips = Vec::new();
                        let mut x = 0.;
                        for path in shown.into_iter().take(4) {
                            let w = THUMB.0.min(room - x);
                            if w < 60. {
                                break;
                            }
                            let name = path.rsplit('/').next().unwrap_or_default().to_owned();
                            chips.push(Chip { name, picture: true, path, x, y: 0., width: w, height: THUMB.1, thumb: true, ..Chip::default() });
                            x += w + CHIP_GAP;
                        }
                        self.y += 4.;
                        self.push(item, 9, Kind::Pictures, THUMB.1, indent, (x - CHIP_GAP).max(0.), Body::Files { chips }, None);
                    }
                }
            }
            // What is thought now is the line that says what the agent does:
            // what it is about, and its words under it for who opens them.
            "thought" => {
                let words = !item.str("text").trim().is_empty();
                let open = words && self.opened.thoughts.contains(&item.id);
                let body = if item.open() {
                    let now = self.c.state.get("now");
                    let told = now.filter(|_| self.c.does_now(&item.id));
                    if now.is_some() && told.is_none() && !open {
                        return;
                    }
                    let text = told.and_then(|now| now.str("text")).unwrap_or("Thinking").to_owned();
                    Body::Now { text, time: super::now::time(told.and_then(|now| now.num("since")), self.now), opens: words.then_some(open) }
                } else {
                    let right = item.j.num("ms").filter(|ms| *ms >= 1000.).map(|ms| vec![(format!("for {}", took(ms)), Ink::Tertiary)]).unwrap_or_default();
                    Body::Step { icon: Icon::Thought, ink: Ink::Tertiary, verb: "Thought".to_owned(), told: false, what: String::new(), letters: Style::Entry, right, depth, opens: true, open, spins: false, stop: false }
                };
                self.push(item, 0, Kind::Step, 28., indent, width - indent, body, words.then(|| Act::Thought(item.id.clone())));
                if open {
                    let room = width - indent - 25.;
                    let laid = self.laid(item, 1, Lay::Thought(room));
                    self.y += 2.;
                    self.push(item, 1, Kind::Box, laid.height + 8., indent + 25., room, Body::Thought { laid }, None);
                    self.laid_by(Lay::Thought(room));
                }
            }
            // A step an approval still asks for is the card itself.
            "step" if self.asked.as_deref() == Some(item.id.as_str()) => {}
            "step" => self.step(item, depth, indent),
            "ask" => {
                if item.str("state") == "open" {
                    return;
                }
                if item.str("of") == "choose" && item.str("state") != "gone" && !item.j.arr("questions").is_empty() {
                    let answer = item.j.get("answer").cloned().unwrap_or_default();
                    let by = self.signed(answer.str("by").unwrap_or_default());
                    let (laid, tops) = given(item, &answer, &by, width - indent - GIVEN_LEFT);
                    self.push(item, 0, Kind::Step, laid.height + 8., indent, width - indent, Body::Given { laid: Rc::new(laid), tops }, None);
                    return;
                }
                // The line may cut what was allowed; a press shows it whole.
                let whole = allowed(item);
                let change = change_allowed(item);
                let ran::Answer { said, code, by, yes } = self.answered(item);
                let open = !whole.is_empty() && self.opened.steps.contains(&item.id);
                let act = (!whole.is_empty()).then(|| Act::Step(item.id.clone()));
                self.push(item, 0, Kind::Step, 28., indent, width - indent, Body::Answered { said, code, by, yes }, act);
                if open {
                    let room = width - indent - 25.;
                    let (lines, height, path) = match change {
                        Some(diff) => {
                            let (lines, _) = diff_lines(diff, usize::MAX);
                            let height = lines.len() as f64 * 19. + 2.;
                            (lines, height, item.str("what").lines().next().unwrap_or_default().to_owned())
                        }
                        None => {
                            let lines: Vec<BoxLine> = text::wrap_code(&text::as_is(whole), Style::Mono, room - 26.).into_iter().map(|text| BoxLine { text, ..BoxLine::default() }).collect();
                            let height = 20. + lines.len() as f64 * 18.;
                            (lines, height, String::new())
                        }
                    };
                    self.y += 5.;
                    self.push(item, 1, Kind::Box, height, indent + 25., room, Body::Box { lines, more: None, framed: change.is_some(), path, out: None }, None);
                    self.y += 7.;
                }
            }
            // One line, which opens to its steps.
            "plan" if item.j.arr("steps").is_empty() => {}
            "plan" => {
                let steps: Vec<_> = item.j.arr("steps").iter().map(super::todos::step).collect();
                let done = steps.iter().filter(|(_, state)| *state == super::todos::State::Done).count();
                let open = self.opened.steps.contains(&item.id);
                let right = vec![(format!("{done}/{}", steps.len()), Ink::Tertiary)];
                let line = Body::Step { icon: Icon::Check, ink: Ink::Tertiary, verb: "To-dos".to_owned(), told: false, what: String::new(), letters: Style::Entry, right, depth, opens: true, open, spins: false, stop: false };
                self.push(item, 0, Kind::Step, 28., indent, width - indent, line, Some(Act::Step(item.id.clone())));
                for (n, (text, state)) in steps.into_iter().enumerate().filter(|_| open) {
                    self.push(item, (n + 1).min(250) as u8, Kind::Step, 26., indent + 25., width - indent - 25., Body::Plan { text, state }, None);
                }
            }
            // A compaction (0.29): a break, with the sizes it went between.
            "note" if item.str("of") == "compact" && depth == 0 => {
                let n = |k: &str| item.j.num(k).filter(|n| n.is_finite() && *n > 0.);
                let sizes = match (n("before"), n("after")) {
                    (Some(from), Some(to)) => format!("{} → {} tokens", tokens(from), tokens(to)),
                    _ => String::new(),
                };
                self.push(item, 0, Kind::Divider, DIVIDER, 0., width, Body::Divider { label: "Conversation compacted".into(), sizes, running: false }, None);
            }
            // The plan's own note while its stop stands (0.30): the line
            // over the field is the one card of it, the turn's fold its
            // record.
            "note" if plan_note(item) && self.c.state.get("planStop").is_some() => {}
            // That its repository was cloned, and what came with it (0.50).
            "note" if let Some(told) = super::arriving::noted(item, &self.c.host, width) => {
                self.push(item, 0, Kind::Told, told.high(), 0., width, Body::Told(told), None);
            }
            // Who sent a message stands close over it, at the right as it
            // is; of a part of Moonship's, that message's own line says it.
            "note" if let Some(of) = item.id.strip_suffix("-task").and_then(|of| self.c.get(of)).filter(|of| of.kind == "user") => {
                if crate::chat::part_of(&of.j).is_none() {
                    let most = (width * 0.8).max(40.);
                    let laid = self.laid(item, 0, Lay::By(most));
                    let wide = laid.widest;
                    self.push(item, 0, Kind::By, laid.height + 8., width - wide, wide, Body::Note { laid, tone: "plain".to_owned(), actions: Vec::new() }, None);
                    self.laid_by(Lay::By(most));
                }
            }
            "note" => {
                let room = width - indent - 24.;
                let mut laid = self.laid(item, 0, Lay::Note(room));
                let from = super::asking::where_again(self.c, item);
                if let Some(from) = &from {
                    let mut whole = (*laid).clone();
                    let look = text::Look { style: Style::Entry, line: 20., ink: Ink::Secondary };
                    whole.height += text::paragraph(&text::plain(from), look, room, 0., whole.height, &mut whole.lines);
                    laid = Rc::new(whole);
                }
                // Its buttons, or the one of a note that has one.
                let button = |a: &crate::chat::js::J| Some((a.str("id")?.to_owned(), a.str("name")?.to_owned()));
                let mut actions: Vec<(String, String)> = item.j.arr("actions").iter().filter_map(button).take(3).collect();
                if actions.is_empty() {
                    actions.extend(item.j.get("action").and_then(button));
                }
                // Going on at the reset is the line over the field's: the
                // note stays a record of when the plan ran out.
                actions.retain(|(id, _)| id != "continue-at-reset");
                let height = laid.height.max(20.) + 8. + if actions.is_empty() { 0. } else { 40. };
                let act = actions.first().map(|(id, _)| Act::Note(item.id.clone(), id.clone()));
                // Once the plan is back, a record in the quiet ink: a plan
                // that ran out was no failure to warn of.
                let tone = if plan_note(item) { "plain" } else { super::asleep::tone(item) };
                self.push(item, 0, Kind::Note, height, indent, width - indent, Body::Note { laid, tone: tone.to_owned(), actions }, act);
                if from.is_none() {
                    self.laid_by(Lay::Note(room));
                }
            }
            "turn" => {}
            _ => {
                if let Some(title) = item.j.str("title").filter(|t| !t.trim().is_empty()) {
                    self.push(item, 0, Kind::Step, 28., indent, width - indent, Body::Other { title: title.to_owned() }, None);
                }
            }
        }
    }

    fn step(&mut self, item: &'a Item, depth: usize, indent: f64) {
        let width = self.width;
        let j = &item.j;
        let verb = item.str("verb");
        let state = item.str("state");
        let spins = state == "doing";
        let icon = match verb {
            "read" => Icon::File,
            "search" => Icon::Search,
            "edit" => Icon::Pencil,
            "run" => Icon::Prompt,
            "fetch" => Icon::Browser,
            "agent" => Icon::Agent,
            "ask" => Icon::Question,
            _ => Icon::Settings,
        };
        let bad = matches!(state, "failed") || j.num("exit").is_some_and(|e| e != 0.);
        let ink = if bad { Ink::Red } else { Ink::Tertiary };
        let mut right = vec![];
        if let (Some(add), del) = (j.num("add"), j.num("del")) {
            if add > 0. || del.is_none_or(|d| d == 0.) {
                right.push((format!("+{add}"), Ink::Green));
            }
            if let Some(del) = del.filter(|d| *d > 0.) {
                right.push((format!("−{del}"), Ink::Red));
            }
        }
        let kids = self.children.get(item.id.as_str()).cloned().unwrap_or_default();
        match state {
            "doing" => right.extend(super::now::time(self.c.since(item, self.now), self.now).map(|time| (time, Ink::Tertiary))),
            "failed" if j.num("exit").is_none() => right.push(("failed".into(), Ink::Red)),
            "stopped" => right.push(("stopped".into(), Ink::Tertiary)),
            "refused" => right.push(("not allowed".into(), Ink::Tertiary)),
            _ => {}
        }
        if let Some(exit) = j.num("exit").filter(|e| *e != 0.) {
            right.push((format!("exit {exit}"), Ink::Red));
        } else if verb == "agent" {
            // How much it did, and for how long: so far, while it works.
            let steps = match kids.iter().filter(|k| k.kind == "step").count() {
                0 => None,
                1 => Some("1 step".to_owned()),
                n => Some(format!("{n} steps")),
            };
            let time = if spins { right.pop().map(|(said, _)| said) } else { j.num("ms").filter(|ms| *ms >= 1000.).map(took) };
            let said: Vec<String> = steps.into_iter().chain(time).collect();
            if !said.is_empty() {
                right.insert(0, (said.join(" · "), Ink::Tertiary));
            }
        } else if !spins && verb == "run" && let Some(ms) = j.num("ms").filter(|ms| *ms >= 1000.) {
            right.push((took(ms), Ink::Tertiary));
        } else if !spins && verb == "search" && !item.str("out").is_empty() {
            right.push((found(item.str("out")), Ink::Tertiary));
        }
        let has = |k: &str| !item.str(k).is_empty();
        let about = about(item);
        let verb_text = about.or(item.j.str("title")).unwrap_or("Step").to_owned();
        // One that goes on by itself may be stopped alone, where the agent
        // says it can be.
        let stop = spins && j.flag("stop");
        // In a narrow pane what a step is goes before how much it did and for
        // how long; its line in the agent's own words is cut itself.
        let over = |right: &[(String, Ink)]| {
            let (from, to) = step_room(width - indent, &verb_text, right, stop);
            about.is_none() && to + 12. < from
        };
        while over(&right)
            && let Some(at) = right.iter().position(|(_, ink)| *ink == Ink::Tertiary)
        {
            match right[at].0.split_once(" · ").map(|(_, time)| time.to_owned()) {
                Some(time) => right[at].0 = time,
                None => drop(right.remove(at)),
            }
        }
        // A command's line leaves out the `cd` into the chat's own folder,
        // names another repository by the way there, and has no room for
        // all: opened, the command stands whole over its output.
        let whole = copied(item).trim_end();
        let what = line_of(item).unwrap_or(whole).trim_end().lines().next().unwrap_or_default().to_owned();
        let (from, to) = step_room(width - indent, &verb_text, &right, stop);
        let across = || if what.is_ascii() { what.len() as f64 * text::wide(Style::Mono, "0") } else { text::wide(Style::Mono, &what) };
        let cut = verb == "run" && (about.is_some() || what != whole || across() > to - from);
        let opens = has("diff") || has("out") || has("why") || cut || !kids.is_empty();
        // A new workspace's setup shows what it says while it runs and
        // once it failed, as a Terminal would; a press closes it.
        let shown = is_setup(&item.id) && matches!(state, "doing" | "failed");
        let open = opens && self.opened.steps.contains(&item.id) != shown;
        self.push(
            item,
            0,
            Kind::Step,
            28.,
            indent,
            width - indent,
            Body::Step { icon, ink, verb: verb_text, told: about.is_some(), what, letters: letters(verb), right, depth, opens, open, spins, stop },
            opens.then(|| Act::Step(item.id.clone())),
        );
        // A command that runs writes as it runs: its last lines are under
        // it, until it ends or is opened.
        if spins && verb == "run" && !open && has("out") {
            let mut lines = printed_lines(item.str("out"), width - indent - 25.);
            lines.drain(..lines.len().saturating_sub(LIVE));
            let height = 20. + lines.len() as f64 * 18.;
            self.y += 4.;
            self.push(item, 8, Kind::Box, height, indent + 25., width - indent - 25., Body::Box { lines, more: None, framed: false, path: String::new(), out: None }, Some(Act::Step(item.id.clone())));
            self.y += 6.;
        }
        // What it looked at is in sight, opened or not.
        let seen = pictures(item);
        if !seen.is_empty() {
            let chips = tiles(&seen, width - indent - 25., None);
            let (wide, high) = reach(&chips);
            self.push(item, 4, Kind::Pictures, high, indent + 25., wide, Body::Files { chips }, None);
        }
        if open {
            let room = width - indent - 25.;
            if has("diff") {
                let (lines, more) = diff_lines(item.str("diff"), 12);
                let height = lines.len() as f64 * 19. + if more.is_some() { 26. } else { 0. } + 2.;
                self.y += 5.;
                self.push(item, 1, Kind::Box, height, indent + 25., room, Body::Box { lines, more, framed: true, path: item.str("what").lines().next().unwrap_or_default().to_owned(), out: None }, Some(Act::More(item.id.clone())));
                self.y += 7.;
            } else if cut || (has("out") && !kids.iter().any(|k| k.kind == "text")) {
                let mut lines = vec![];
                if cut {
                    let mut ran: Vec<String> = whole.lines().flat_map(|line| text::wrap_code(&text::as_is(line), Style::Mono, room - 26.)).collect();
                    let more = ran.len().saturating_sub(FIT);
                    let cut = more > 1 && !self.opened.whole.contains(&item.id);
                    if cut {
                        ran.truncate(FIT);
                    }
                    lines.extend(ran.into_iter().map(|text| BoxLine { text, sign: RAN, ..BoxLine::default() }));
                    if cut {
                        lines.push(BoxLine { text: format!("{more} more lines"), sign: CUT, ..BoxLine::default() });
                    }
                }
                let (mut more, mut act, mut side) = (None, None, None);
                let mut gap = 0.;
                if has("out") && !kids.iter().any(|k| k.kind == "text") {
                    gap = if cut { RAN_GAP } else { 0. };
                    let mut all = printed_lines(item.str("out"), room);
                    let dropped = j.num("cut").unwrap_or(0.) as u64;
                    let skipped = all.len().saturating_sub(self.opened.out.get(&item.id).copied().unwrap_or(FIT));
                    let of = if verb == "run" { Side::End } else { Side::Beginning };
                    if of == Side::End {
                        all.drain(..skipped);
                    } else {
                        all.truncate(all.len() - skipped);
                    }
                    lines.extend(all);
                    // What the program left out comes with a press, too;
                    // beyond what it keeps there is no more.
                    let asks = dropped > 0 && item.str("out").len() <= SENT;
                    more = match (of, skipped, dropped) {
                        (_, 0, 0) => None,
                        (Side::Beginning, 0, _) => None,
                        (Side::Beginning, n, _) => Some(format!("{n} more lines")),
                        (Side::End, _, dropped) if dropped > 0 && (asks || skipped == 0) => Some(format!("{} earlier", crate::app::attached::bytes(dropped))),
                        (Side::End, n, _) => Some(format!("{n} earlier lines")),
                    };
                    act = (skipped > 0 || asks).then(|| Act::Out(item.id.clone()));
                    side = Some(of);
                }
                let height = 20. + gap + lines.len() as f64 * 18. + if more.is_some() { 18. } else { 0. };
                self.y += 5.;
                self.push(item, 1, Kind::Box, height, indent + 25., room, Body::Box { lines, more, framed: false, path: String::new(), out: side }, act);
                self.y += 7.;
            }
            // What let it run without asking, in the quiet ink of a thought.
            if has("why") {
                let laid = self.laid(item, 9, Lay::Why(room));
                self.y += 2.;
                self.push(item, 9, Kind::Box, laid.height + 8., indent + 25., room, Body::Thought { laid }, None);
                self.laid_by(Lay::Why(room));
            }
        }
        // What a sub-agent does lies under its line once that is opened.
        // While it works, its last step is there: one sees that it does.
        if open {
            for kid in kids {
                self.item(kid, depth + 1);
            }
        } else if spins && let Some(last) = kids.iter().rev().find(|k| k.kind == "step" && self.asked.as_deref() != Some(k.id.as_str())) {
            self.item(last, depth + 1);
        } else if verb == "agent" && !kids.iter().any(|kid| kid.kind == "step") {
            // Of one whose steps are not told: what it does, then how what it
            // came back with begins.
            let says = if spins { j.get("does").and_then(|does| does.str("text")) } else { j.str("came") };
            if let Some(says) = says.map(str::trim).filter(|says| !says.is_empty()) {
                self.y -= 4.;
                self.push(item, 13, Kind::Step, 22., indent + TOLD, width - indent - TOLD, Body::Other { title: says.to_owned() }, None);
            }
        }
    }
}

/// The step an open approval asks for: the one it names, else the last
/// step its turn is doing.
fn asked_step(c: &Conversation) -> Option<String> {
    let ask = c.state.arr("asks").iter().filter_map(|id| c.get(id.as_str()?)).find(|a| a.str("state") == "open" && a.str("of") == "allow")?;
    if let Some(step) = ask.j.str("step").filter(|s| !s.is_empty()) {
        return Some(step.to_owned());
    }
    let turn = ask.turn.clone().or_else(|| c.running().map(|t| t.id.clone()))?;
    c.items.iter().rev().find(|i| i.kind == "step" && i.turn.as_deref() == Some(turn.as_str()) && i.str("state") == "doing").map(|i| i.id.clone())
}

/// What went wrong at last in `steps`, as the end of the line they fold into.
fn wrong<'b>(steps: impl DoubleEndedIterator<Item = &'b Item>) -> String {
    let n = failed(steps);
    if n > 0 { format!(" · {n} failed") } else { String::new() }
}

/// The step of a sub-agent.
fn is_agent(item: &Item) -> bool {
    item.kind == "step" && item.str("verb") == "agent"
}

/// How many sub-agents begun in a row are one line.
const GROUP: usize = 3;

/// The sub-agents of one line that begin at `k`, where not all of them ended
/// well, and where what comes after them begins.
fn group_at<'b>(inside: &[&'b Item], k: usize) -> Option<(Vec<&'b Item>, usize)> {
    let (row, after) = in_a_row(inside, k);
    (row.len() >= GROUP && row.iter().any(|agent| !worked(agent))).then_some((row, after))
}

/// The item at `k` and, where it is a sub-agent's, those begun right after
/// it; and where what comes next begins.
fn in_a_row<'b>(inside: &[&'b Item], k: usize) -> (Vec<&'b Item>, usize) {
    let mut row = vec![inside[k]];
    let mut after = k + 1;
    while is_agent(row[0]) && let Some(next) = inside.get(after) && (next.inside.is_some() || is_agent(next)) {
        if next.inside.is_none() {
            row.push(next);
        }
        after += 1;
    }
    (row, after)
}

/// The name of the file the edits of a turn went into, where it is one.
fn only_file(inside: &[&Item]) -> Option<String> {
    let edits = inside.iter().filter(|item| item.kind == "step" && item.str("verb") == "edit" && item.str("state") == "done");
    let files: HashSet<&str> = edits.flat_map(|edit| names(edit)).collect();
    let file = files.iter().next().filter(|_| files.len() == 1)?;
    Some(crate::app::text_field::visible(file.rsplit('/').next().unwrap_or(file)))
}

/// The files a step read or edited, each by its way there.
fn names(step: &Item) -> impl Iterator<Item = &str> {
    step.str("what").lines().flat_map(|line| line.split(", ")).map(str::trim).filter(|name| !name.is_empty())
}

fn is_step(item: &Item) -> bool {
    matches!(item.kind.as_str(), "step" | "thought")
}

fn doing(item: &Item) -> bool {
    item.str("state") == "doing" || item.open()
}

/// Whether `item` has a line in its finished turn once that is opened: what
/// the person hides of the work has none there either, nor has a text or a
/// plan with nothing in it.
fn lies(item: &Item, opened: &Opened) -> bool {
    let messages = opened.shows == Steps::Messages;
    item.inside.is_none()
        && match item.kind.as_str() {
            "text" => !item.str("text").trim().is_empty(),
            "thought" => opened.shows == Steps::Everything || !messages && item.open(),
            "step" => !messages || opened.steps.contains(&item.id),
            "plan" => !messages && !item.j.arr("steps").is_empty(),
            _ => true,
        }
}

/// Whether `item` leaves its turn one that only answered, or compacted.
fn answers_alone(item: &Item) -> bool {
    matches!(item.kind.as_str(), "text" | "user") || item.kind == "note" && item.str("of") == "compact" || brief(item) || decided(item)
}

/// A finished thought of under five seconds: no work of its own.
fn brief(item: &Item) -> bool {
    item.kind == "thought" && !item.open() && item.j.num("ms").unwrap_or(0.) < 5000.
}

/// What a run of steps did, in words: "Read 6 files, searched 2 times".
/// A file read or edited more than once is one file.
fn summary<'b>(steps: impl Iterator<Item = &'b Item>) -> String {
    let mut counts: Vec<(&str, usize)> = vec![];
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    for step in steps {
        let verb = if step.kind == "thought" { "thought" } else { step.str("verb") };
        let files: Vec<&str> = if matches!(verb, "read" | "edit") { names(step).collect() } else { Vec::new() };
        let n = if files.is_empty() { 1 } else { files.into_iter().filter(|file| seen.insert((verb, file))).count() };
        match counts.iter_mut().find(|(v, _)| *v == verb) {
            Some((_, all)) => *all += n,
            None => counts.push((verb, n)),
        }
    }
    let words: Vec<String> = counts
        .iter()
        .map(|&(verb, n)| {
            let s = if n == 1 { "" } else { "s" };
            match verb {
                "read" => format!("read {n} file{s}"),
                "search" => if n == 1 { "searched once".into() } else { format!("searched {n} times") },
                "edit" => format!("edited {n} file{s}"),
                "run" => format!("ran {n} command{s}"),
                "fetch" => format!("fetched {n} page{s}"),
                "agent" => format!("ran {n} agent{s}"),
                "thought" => if n == 1 { "thought once".into() } else { format!("thought {n} times") },
                _ => format!("{n} other step{s}"),
            }
        })
        .collect();
    let mut said = words.join(", ");
    if let Some(first) = said.get(..1) {
        said = first.to_uppercase() + &said[1..];
    }
    said
}

/// How many files a search's output names.
fn found(out: &str) -> String {
    let lines: Vec<&str> = out.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut files: Vec<&str> = lines.iter().filter_map(|l| l.split_once(':').map(|(f, _)| f)).collect();
    files.sort_unstable();
    files.dedup();
    match (files.len(), lines.len()) {
        (0, 1) => "1 found".into(),
        (0, n) => format!("{n} found"),
        (1, _) => "1 file".into(),
        (n, _) => format!("{n} files"),
    }
}

/// Where the words of questions answered start, right of their sign.
pub const GIVEN_LEFT: f64 = 23.;

/// The questions of a card that is over, each with its answer behind it,
/// and where each starts.
fn given(item: &Item, answer: &crate::chat::js::J, by: &str, room: f64) -> (Laid, Vec<f64>) {
    let (mut laid, mut tops) = (Laid::default(), Vec::new());
    let questions = item.j.arr("questions");
    for (n, question) in questions.iter().enumerate() {
        if n > 0 {
            laid.height += 8.;
        }
        tops.push(laid.height);
        let span = |text: String, style: u8| Span { text, style, ..Span::default() };
        // The marks in what was asked are read; where a link in it led is of
        // no use any more.
        let mut spans: Vec<Span> = super::question::in_a_run(question.str("title").unwrap_or_default()).into_iter().map(|s| Span { style: s.style | ASIDE, link: None, ..s }).collect();
        // After more than a line of it the answer has one of its own.
        let lines = spans.iter().any(|s| s.text.contains('\n'));
        spans.push(span(if lines { "\n" } else { "  " }.into(), ASIDE));
        spans.extend(answered(question, answer));
        if n + 1 == questions.len() && !by.is_empty() {
            spans.push(span(format!(" · {by}"), ASIDE));
        }
        laid.height += text::paragraph(&spans, text::Look { ink: Ink::Label, ..text::THOUGHT }, room, 0., laid.height, &mut laid.lines);
    }
    (laid, tops)
}

/// The agent's first words after each thing said into its turn: what was
/// asked there is answered there, and not in the turn's last words.
fn answers(inside: &[&Item]) -> Vec<usize> {
    let (mut asked, mut found) = (false, Vec::new());
    for (k, item) in inside.iter().enumerate().filter(|(_, item)| item.inside.is_none()) {
        match item.kind.as_str() {
            "user" => asked = true,
            "text" if std::mem::take(&mut asked) => found.push(k),
            _ => {}
        }
    }
    found
}

/// Questions the person answered: what they decided stays in sight.
fn decided(item: &Item) -> bool {
    item.kind == "ask" && item.str("of") == "choose" && item.str("state") == "answered" && item.j.get("answer").is_some_and(|a| a.get("answers").is_some())
}

/// What was answered to one question of a card, in words: the marks in a
/// choice's name are read, and a person's own words stand as they are.
fn answered(question: &crate::chat::js::J, answer: &crate::chat::js::J) -> Vec<Span> {
    let plain = |text: &str| Span { text: text::as_is(text), ..Span::default() };
    // Answered in the Terminal: what, is told once all it asks is answered.
    let Some(answers) = answer.get("answers") else { return vec![plain("Answered")] };
    let mut said: Vec<Span> = vec![];
    for chosen in answers.arr(question.str("id").unwrap_or_default()).iter().filter_map(crate::chat::js::J::as_str) {
        if !said.is_empty() {
            said.push(plain(", "));
        }
        match question.arr("choices").iter().find(|c| c.str("id") == Some(chosen)).and_then(|c| c.str("name")) {
            Some(name) => said.extend(super::markdown::words(&text::as_is(name)).into_iter().map(|s| Span { link: None, ..s })),
            None => said.push(plain(chosen)),
        }
    }
    if said.is_empty() { vec![plain("Skipped")] } else { said }
}

/// The first `most` lines of a unified diff, numbered, and how many more.
pub fn diff_lines(diff: &str, most: usize) -> (Vec<BoxLine>, Option<String>) {
    let mut out = vec![];
    let mut total = 0usize;
    for line in diff::read(diff) {
        let diff::Line::Of(sign, number, text) = line else { continue };
        total += 1;
        if out.len() >= most {
            continue;
        }
        let (sign, sign_char) = match sign {
            '+' => (1, "+"),
            '-' => (-1, "−"),
            _ => (0, " "),
        };
        out.push(BoxLine { number: number.to_string(), text: format!("{sign_char}   {text}"), sign, ..BoxLine::default() });
    }
    let more = total.saturating_sub(most);
    (out, (more > 0).then(|| format!("{more} more line{}", if more == 1 { "" } else { "s" })))
}

/// The words of a row, as they would be copied: for a row of text, its
/// lines; for another, what it says.
pub fn words(row: &Row) -> String {
    let of = |laid: &Laid| -> String { laid.lines.iter().map(line_text).collect::<Vec<_>>().join("\n") };
    match &row.body {
        Body::Bubble { laid, .. } | Body::Text { laid } | Body::Thought { laid } | Body::Note { laid, .. } => of(laid),
        Body::Below(below) => below.words(),
        Body::Fold { label, .. } => label.clone(),
        Body::Quoted { from, first, .. } => format!("{from} {first}"),
        Body::Step { verb, told, what, right, .. } => {
            let mut s = if *told { verb.clone() } else { format!("{verb} {what}") };
            for (r, _) in right {
                s += " ";
                s += r;
            }
            s.trim().to_owned()
        }
        Body::Box { lines, more, out, .. } => {
            let lines = lines.iter().map(|l| if l.number.is_empty() { l.text.clone() } else { format!("{} {}", l.number, l.text) });
            let (over, under) = if *out == Some(Side::End) { (more.clone(), None) } else { (None, more.clone().filter(|_| out.is_some())) };
            over.into_iter().chain(lines).chain(under).collect::<Vec<_>>().join("\n")
        }
        Body::Plan { text, .. } | Body::Other { title: text } => text.clone(),
        Body::Divider { label, sizes, .. } if !sizes.is_empty() => format!("{label} · {sizes}"),
        Body::Divider { label, .. } => label.clone(),
        Body::New => NEW.to_owned(),
        Body::Told(told) => told.words(),
        Body::Now { text, time, .. } => std::iter::once(text.as_str()).chain(time.as_deref()).collect::<Vec<_>>().join(" "),
        Body::Answered { said, code, by, .. } => format!("{said} {code} · {by}"),
        Body::Given { laid, .. } => laid.lines.iter().map(line_text).collect::<Vec<_>>().join("\n"),
        Body::Summary { files, file, place, add, del } => std::iter::once(changed(*files, file.as_deref(), place)).chain(counted(*add, *del).into_iter().map(|(words, _)| words)).collect::<Vec<_>>().join(" "),
        Body::Becomes { name } => format!("{name} {BECOMES}"),
        Body::Ran { words, .. } => words.join(" "),
        Body::WhatRan { lines } => lines.iter().map(|line| line.told(crate::chat::js::now_ms())).collect::<Vec<_>>().join("\n"),
        Body::Foot { .. } => String::new(),
        Body::Files { chips } => chips.iter().map(|c| if c.more > 0 { format!("+{}", c.more) } else { c.name.clone() }).collect::<Vec<_>>().join(", "),
    }
}

pub fn line_text(line: &Line) -> String {
    line.runs.iter().map(|r: &Run| r.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    /// An arrow stands over a finished turn only where a press on it brings
    /// something into sight, whatever of the work shows.
    #[test]
    fn the_arrow_over_a_turn_stands_only_where_a_press_opens_something() {
        let items = [
            ("a thought", r#"{"id":"h","kind":"thought","turn":"t","at":2,"text":"What to do","ms":9000,"open":false}"#),
            ("a brief thought", r#"{"id":"h","kind":"thought","turn":"t","at":2,"text":"Hm","ms":900,"open":false}"#),
            ("a plan", r#"{"id":"p","kind":"plan","turn":"t","at":2,"steps":[{"text":"One","state":"done"}]}"#),
            ("a plan with nothing in it", r#"{"id":"p","kind":"plan","turn":"t","at":2,"steps":[]}"#),
            ("a blank text", r#"{"id":"b","kind":"text","turn":"t","at":2,"text":"  "}"#),
            ("a step that goes on", r#"{"id":"s","kind":"step","turn":"t","at":2,"verb":"run","title":"Runs","what":"make","state":"doing"}"#),
            ("a step", r#"{"id":"s","kind":"step","turn":"t","at":2,"verb":"run","title":"Ran","what":"make","state":"done"}"#),
            ("a step that failed", r#"{"id":"s","kind":"step","turn":"t","at":2,"verb":"run","title":"Ran","what":"make","state":"failed"}"#),
            ("a note", r#"{"id":"n","kind":"note","turn":"t","at":2,"tone":"plain","text":"Set the model to Opus."}"#),
        ];
        let mut wrong = Vec::new();
        for shows in [Steps::Everything, Steps::HideWorked, Steps::Messages] {
            for (what, item) in items {
                for end in ["stopped", "failed"] {
                    let line = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0,"ms":12000,"end":"{end}"}},{item},{{"id":"x","kind":"text","turn":"t","at":3,"text":"Half an ans"}}]}}"#);
                    let c = conversation(&[&line]);
                    let laid = |turns: &[&str]| {
                        let opened = Opened { turns: turns.iter().map(|t| (*t).to_owned()).collect(), shows, ..Opened::default() };
                        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
                        let arrow = built.rows.iter().any(|row| matches!(row.act, Some(Act::Turn(_))) && row.part == 0);
                        (arrow, built.rows.iter().map(|row| row.id.clone()).collect::<HashSet<String>>())
                    };
                    let ((arrow, folded), (_, open)) = (laid(&[]), laid(&["t"]));
                    if arrow != (open.difference(&folded).count() > 0) {
                        wrong.push(format!("{shows:?}, {what} in a turn that {end}: arrow {arrow}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    fn conversation(lines: &[&str]) -> Conversation {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","name":"Claude Code"}"#).unwrap());
        for line in lines {
            c.apply(&J::parse(line).unwrap());
        }
        c
    }

    fn kinds(built: &Built) -> Vec<String> {
        built
            .rows
            .iter()
            .map(|r| match &r.body {
                Body::Bubble { .. } => "bubble".into(),
                Body::Quoted { open, .. } => format!("quoted{}", if *open { " open" } else { "" }),
                Body::Text { .. } => "text".into(),
                Body::Fold { label, open, warn } => format!("fold {label}{}{}", if *open { " open" } else { "" }, if *warn { " warn" } else { "" }),
                Body::Step { verb, what, .. } => format!("step {verb} {what}"),
                Body::Summary { files, .. } => format!("summary {files}"),
                Body::Ran { words, open, .. } => format!("ran {}{}", words.join(" / "), if *open { " open" } else { "" }),
                Body::WhatRan { lines } => format!("what ran {}", lines.len()),
                Body::Foot { .. } => "foot".into(),
                other => format!("{other:?}").split_whitespace().next().unwrap_or_default().to_owned(),
            })
            .collect()
    }

    #[test]
    fn pictures_stay_within_their_pane_however_narrow_and_small() {
        let of = |sizes: &[(f64, f64)]| -> Vec<Picture> {
            sizes.iter().enumerate().map(|(n, &(width, height))| Picture { id: "s".into(), n, name: "Picture".into(), width, height }).collect()
        };
        let many = of(&[(2560., 1600.), (1179., 2556.), (2560., 1600.), (20., 20.), (9000., 10.), (10., 9000.)]);
        let fold = Act::Turn("t".into());
        for room in (120..900).step_by(7).map(f64::from) {
            for fold in [None, Some(&fold)] {
                for count in 1..=many.len() {
                    let chips = tiles(&many[..count], room, fold);
                    let (end, _) = reach(&chips);
                    assert!(end <= room, "{count} in {room}: {end}");
                    // None is left out without being counted.
                    let hidden = chips.iter().map(|c| c.more).max().unwrap();
                    assert_eq!(chips.iter().filter(|c| c.more == 0).count() + hidden, count);
                    assert!(chips.windows(2).all(|two| two[0].x + two[0].width + CHIP_GAP <= two[1].x), "{count} in {room}");
                }
            }
        }
        // As they are where there is room: none larger than its own pixels.
        let chips = tiles(&of(&[(2560., 1600.), (60., 50.)]), 900., None);
        assert_eq!((chips[0].width, chips[0].height, chips[1].width, chips[1].height), (192., 120., 60., 50.));
    }

    const DONE: &str = r#"{"n":1,"set":[{"id":"u","kind":"user","at":1,"text":"Go","state":"sent"},{"id":"t","kind":"turn","at":2,"began":0,"ms":72000,"end":"done","files":4,"add":42,"del":7},{"id":"s1","kind":"step","turn":"t","at":3,"verb":"read","title":"Read","what":"a.rs","state":"done"},{"id":"x1","kind":"text","turn":"t","at":4,"text":"First."},{"id":"s2","kind":"step","turn":"t","at":5,"verb":"edit","title":"Edited","what":"a.rs","state":"done","add":3,"del":1},{"id":"x2","kind":"text","turn":"t","at":6,"text":"Done."}]}"#;

    /// With several repositories the button under an answer sums what each
    /// has, and names them as far as there is room.
    #[test]
    fn a_turn_in_several_repositories_is_one_button_that_names_them_where_there_is_room() {
        let turn = several::told::of("turn").text();
        let c = conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"i1","kind":"user","at":1,"text":"Keep the login","state":"sent"}},{turn},{{"id":"m1","kind":"text","turn":"i2","at":3,"text":"Done."}}]}}"#)]);
        let button = |room: f64| {
            let built = build(&c, &mut Cache::default(), &Opened::default(), room, 0.);
            let row = built.rows.iter().find(|row| matches!(row.body, Body::Summary { .. })).unwrap();
            assert!(row.width <= room, "{} in {room}", row.width);
            let Body::Summary { files, place, add, del, .. } = &row.body else { unreachable!() };
            (of_files(*files) + place, *add, *del)
        };
        assert_eq!(button(600.), ("6 files in web and server".into(), 51, 9));
        assert_eq!(button(190.).0, "6 files");
    }

    /// The folder its agent made in a turn stands under that with what a press
    /// does, once nothing is done in it any more; of a long name the end goes.
    #[test]
    fn a_folder_that_a_turn_made_can_become_a_project_under_it() {
        let turn = |name: &str| DONE.replace(r#""end":"done","files":4"#, &format!(r#""end":"done","made":{{"folder":"/home/ada/Developer/{name}","name":"{name}"}},"files":4"#));
        let row = |lines: &[&str], room: f64| {
            let built = build(&conversation(lines), &mut Cache::default(), &Opened::default(), room, 0.);
            let row = built.rows.into_iter().find(|row| matches!(row.body, Body::Becomes { .. }))?;
            assert!(row.x + row.width <= room, "{} in {room}", row.width);
            Some((words(&row), row.act))
        };
        let said = turn("photo-names");
        let told = Some(("photo-names Turn into Project…".to_owned(), Some(Act::Becomes("t".into()))));
        assert_eq!(row(&[&said], 700.), told);
        assert_eq!(row(&[&said, r#"{"state":{"phase":"idle"}}"#], 700.), told);
        for busy in [r#"{"state":{"phase":"working","turn":"t2"}}"#, r#"{"state":{"phase":"asking","turn":"t2"}}"#] {
            assert_eq!(row(&[&said, busy], 700.), None, "{busy}");
        }
        assert_eq!(row(&[DONE], 700.), None);
        let long = turn(&"photographs-of-the-summer-".repeat(6));
        for room in [220., 320., 700.] {
            let (words, _) = row(&[&long], room).unwrap();
            assert!(words.ends_with("… Turn into Project…"), "{words}");
        }
        // Beside the files it changed, and before what can be done with the
        // answer.
        let built = build(&conversation(&[&said]), &mut Cache::default(), &Opened::default(), 700., 0.);
        let line: Vec<f64> = built.rows.iter().filter(|row| matches!(row.body, Body::Summary { .. } | Body::Becomes { .. } | Body::Foot { .. })).map(|row| row.y).collect();
        assert!(line.len() == 3 && line.iter().all(|y| *y == line[0]), "{line:?}");
    }

    /// Each of several repositories has a setup with a step of its own.
    #[test]
    fn the_setup_of_every_repository_is_in_sight_while_it_runs_and_once_it_failed() {
        let step = |id: &str, title: &str, what: &str, state: &str| format!(r#"{{"id":"{id}","kind":"step","at":2,"verb":"run","title":"{title}","what":"{what}","state":"{state}","ms":1200,"out":"As it said"}}"#);
        let steps = [step("setup", "Set up web", "pnpm install", "done"), step("setup-2", "Set up server", "uv sync", "failed"), step("setup-3", "Setting up docs", "make", "doing"), step("setup-x", "Ran", "ls", "failed")];
        let c = conversation(&[&format!(r#"{{"n":1,"set":[{}]}}"#, steps.join(","))]);
        assert_eq!(kinds(&build(&c, &mut Cache::default(), &Opened::default(), 600., 0.)), ["step Set up web pnpm install", "step Set up server uv sync", "Box", "step Setting up docs make", "Box", "step Ran ls"]);
        let mut closed = Opened::default();
        closed.toggle(&Act::Step("setup-2".into()));
        assert_eq!(kinds(&build(&c, &mut Cache::default(), &closed, 600., 0.))[..3], ["step Set up web pnpm install", "step Set up server uv sync", "step Setting up docs make"]);
    }

    #[test]
    fn a_setup_is_a_step_before_the_first_turn_and_its_note_has_both_buttons() {
        let c = conversation(&[r#"{"n":1,"set":[{"id":"i1","kind":"user","at":1,"text":"Count the frames","state":"waiting"},{"id":"setup","kind":"step","at":2,"verb":"run","title":"Ran","what":"pnpm install --frozen-lockfile","state":"failed","ms":1200,"out":"ERR_PNPM_OUTDATED_LOCKFILE"},{"id":"setup-note","kind":"note","at":3,"tone":"bad","text":"Setup ended with 1.","action":{"id":"start","name":"Start Anyway"},"actions":[{"id":"start","name":"Start Anyway"},{"id":"again","name":"Run Again"}]}]}"#]);
        let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
        // What it said is in sight while it runs and once it failed, as in
        // a Terminal; a press closes it.
        assert_eq!(kinds(&built), ["step Ran pnpm install --frozen-lockfile", "Box", "Note"]);
        let mut closed = Opened::default();
        closed.toggle(&Act::Step("setup".into()));
        assert_eq!(kinds(&build(&c, &mut Cache::default(), &closed, 600., 0.)), ["step Ran pnpm install --frozen-lockfile", "Note"]);
        let done = conversation(&[r#"{"n":1,"set":[{"id":"setup","kind":"step","at":2,"verb":"run","title":"Ran","what":"pnpm install","state":"done","ms":1200,"out":"Done in 3.2s"}]}"#]);
        assert_eq!(kinds(&build(&done, &mut Cache::default(), &Opened::default(), 600., 0.)), ["step Ran pnpm install"]);
        let note = &built.rows[2];
        let both = [("start".to_owned(), "Start Anyway".to_owned()), ("again".to_owned(), "Run Again".to_owned())];
        assert!(matches!(&note.body, Body::Note { actions, .. } if actions[..] == both), "{:?}", note.body);
        assert_eq!(note.act, Some(Act::Note("setup-note".into(), "start".into())));
        // A note of before, with its one action, keeps it.
        let c = conversation(&[r#"{"n":1,"set":[{"id":"n","kind":"note","at":1,"text":"Signed out.","action":{"id":"signin","name":"Sign In"}}]}"#]);
        let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
        assert!(matches!(&built.rows[0].body, Body::Note { actions, .. } if actions[..] == [("signin".to_owned(), "Sign In".to_owned())]));
    }

    #[test]
    fn a_finished_turn_folds_to_its_time_and_its_last_words() {
        let c = conversation(&[DONE]);
        let mut opened = Opened::default();
        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["bubble", "fold Worked for 1 m 12 s · 2 steps", "text", "summary 4", "foot"]);
        // What it changed and what copies its words are one line.
        assert!(built.rows[3].y == built.rows[4].y && built.rows[4].x > built.rows[3].width && built.height == built.rows[3].y + 30.);
        // But in a column too narrow for both: the second goes under the
        // first, and neither past the column's end.
        for width in [150., 191., 240., 300.] {
            let built = build(&c, &mut Cache::default(), &opened, width, 0.);
            let [changed, foot] = &built.rows[3..] else { panic!("{:?}", kinds(&built)) };
            assert!(foot.x + foot.width <= width && (foot.y >= changed.y + changed.height || foot.x > changed.width), "{width}: {foot:?}");
            assert!(built.height == foot.y + foot.height, "{width}");
        }
        opened.toggle(&Act::Turn("t".into()));
        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["bubble", "fold Worked for 1 m 12 s · 2 steps open", "step Read a.rs", "text", "step Edited a.rs", "text", "summary 4", "foot"]);
    }

    /// One that was told folded says how many steps it has, and stands as it
    /// did until all of it is here; a compaction in it folds with it.
    #[test]
    fn a_turn_told_folded_counts_its_steps_and_opens_once_they_are_here() {
        let compacted = r#"{"id":"n","kind":"note","at":4,"turn":"t","tone":"plain","text":"Compacted.","of":"compact"}"#;
        let told = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"end":"done","ms":72000}},{compacted},{{"id":"b","kind":"text","at":9,"turn":"t","text":"Done."}}]}}"#);
        let mut c = conversation(&[r#"{"hello":1,"epoch":"f","part":{"from":1,"more":false,"left":{"t":243}}}"#, &told, r#"{"n":1,"ready":true}"#]);
        let mut opened = Opened::default();
        let seen = |c: &Conversation, opened: &Opened| kinds(&build(c, &mut Cache::default(), opened, 600., 0.));
        assert_eq!(seen(&c, &opened), ["fold Worked for 1 m 12 s · 243 steps", "text", "foot"]);
        opened.toggle(&Act::Turn("t".into()));
        assert_eq!(seen(&c, &opened), ["fold Worked for 1 m 12 s · 243 steps open", "text", "foot"]);
        opened.coming = Some("t".into());
        assert_eq!(seen(&c, &opened).len(), 4);
        assert!(c.whole_turn("t", &J::parse(r#"{"items":[{"id":"t","kind":"turn","at":1,"end":"done","ms":72000},{"id":"s","kind":"step","at":2,"turn":"t","verb":"run","title":"Ran","what":"make","state":"done"}],"more":false}"#).unwrap()));
        assert_eq!(seen(&c, &opened)[1..3], ["step Ran make", "Divider"]);
    }

    /// A plan the agent waits for an answer to is read whole where it stands:
    /// it does not fold, and its turn leaves it in sight.
    #[test]
    fn a_plan_that_waits_for_its_answer_is_in_sight_whole() {
        let steps = (1..90).map(|n| format!("{n}. Do it")).collect::<Vec<_>>().join("\\n");
        let c = conversation(&[&format!(
            r#"{{"n":1,"set":[{{"id":"u","kind":"user","at":1,"text":"Go","state":"sent"}},{{"id":"t","kind":"turn","at":2,"began":0,"ms":72000,"end":"done"}},{{"id":"s","kind":"step","turn":"t","at":2.5,"verb":"read","title":"Read","what":"a.rs","state":"done"}},{{"id":"p","kind":"text","turn":"t","at":3,"plan":true,"text":"{steps}"}},{{"id":"x","kind":"text","turn":"t","at":4,"text":"Done."}}]}}"#
        )]);
        let mut opened = Opened::default();
        assert_eq!(kinds(&build(&c, &mut Cache::default(), &opened, 600., 0.)), ["bubble", "fold Worked for 1 m 12 s · 1 step", "text", "foot"]);
        opened.noted.insert("p".into(), Noted { waits: true, rooms: vec![] });
        let mut cache = Cache::default();
        let waits = build(&c, &mut cache, &opened, 600., 0.);
        let plan = |built: &Built| built.rows.iter().find(|row| row.id == "p").map(|row| (row.height, super::super::view::laid_of(row).unwrap().height)).unwrap();
        let whole = plan(&waits);
        assert!(whole.0 > LONG_TEXT && whole.0 == whole.1, "{whole:?}");
        // The card of a note takes its room and gives it back.
        opened.noted.insert("p".into(), Noted { waits: true, rooms: vec![Room { id: 1, under: 3, height: 60. }] });
        assert_eq!(plan(&build(&c, &mut cache, &opened, 600., 0.)), (whole.0 + 60., whole.1 + 60.));
        opened.noted.insert("p".into(), Noted { waits: true, rooms: vec![] });
        assert_eq!(plan(&build(&c, &mut cache, &opened, 600., 0.)), whole);
        // Answered it folds as any long answer does, with the notes it has.
        opened.noted.insert("p".into(), Noted { waits: false, rooms: vec![Room { id: 1, under: 3, height: 60. }] });
        opened.toggle(&Act::Turn("t".into()));
        let folded = plan(&build(&c, &mut cache, &opened, 600., 0.));
        assert_eq!(folded, (FOLDED_TEXT, whole.1 + 60.));
    }

    /// A turn that ran tests, as its chat tells it.
    fn with_ran(line: &str, ran: &str) -> Conversation {
        let told = line.replacen(r#""end":"done""#, &format!(r#""end":"done","access":"full","ran":{ran}"#), 1);
        assert_ne!(told, line);
        conversation(&[&told])
    }

    const TESTED: &str = r#"{"line":"passed","about":"tests","n":42,"runs":[{"step":"s1","kind":"tests","what":"cargo test","how":"passed","passed":42,"exit":0,"ms":72000}],"others":1}"#;

    #[test]
    fn what_ran_stands_beside_what_changed_and_opens_under_that_line() {
        let c = with_ran(DONE, TESTED);
        let mut opened = Opened::default();
        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["bubble", "fold Worked for 1 m 12 s · 2 steps", "text", "summary 4", "ran 42 tests passed", "foot"]);
        let [changed, ran, foot] = &built.rows[3..] else { unreachable!() };
        assert_eq!((ran.y, foot.y, ran.height, foot.height), (changed.y, changed.y, LINE, LINE));
        assert_eq!((ran.x, foot.x), (changed.width + BESIDE, ran.x + ran.width + BESIDE));
        assert_eq!((built.height, ran.act.clone()), (changed.y + LINE, Some(Act::Ran("t".into()))));
        // Opened, the line stays as it is and what ran is under it, as wide
        // as the column.
        assert!(opened.toggle(&Act::Ran("t".into())));
        let open = build(&c, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&open)[3..], ["summary 4", "ran 42 tests passed open", "foot", "what ran 3"]);
        let what = &open.rows[6];
        assert_eq!((open.rows[4].y, open.rows[4].width, what.y, what.x, what.width), (ran.y, ran.width, ran.y + LINE + 9., 0., 600.));
        assert_eq!((words(what), open.height), ("[passed] cargo test 42 passed · 1 m 12 s\n1 other command\nRan with Full Access.".to_owned(), what.y + what.height));
        assert!(opened.toggle(&Act::Ran("t".into())) && build(&c, &mut Cache::default(), &opened, 600., 0.).height == built.height);
        // Where no files changed it is the first of its line; where nothing
        // was told, the line is as it was before a computer told any.
        let none = DONE.replacen(r#","files":4,"add":42,"del":7"#, "", 1);
        let built = build(&with_ran(&none, TESTED), &mut Cache::default(), &Opened::default(), 600., 0.);
        assert_eq!(kinds(&built)[2..], ["text", "ran 42 tests passed", "foot"]);
        assert_eq!((built.rows[3].x, built.rows[4].y == built.rows[3].y), (0., true));
        assert_eq!(kinds(&build(&conversation(&[&none]), &mut Cache::default(), &Opened::default(), 600., 0.))[2..], ["text", "foot"]);
    }

    /// As the column gets narrower Copy, Reply and Fork drop to their signs,
    /// then go under the others, and what ran goes under what changed: none
    /// past the end, none over another, and none is left out.
    #[test]
    fn the_line_under_a_turn_goes_on_under_itself_in_a_narrow_column() {
        let stale = TESTED.replace(r#""line":"passed""#, r#""line":"stale","was":"passed""#);
        let forks = r#"{"n":2,"state":{"can":["fork"]}}"#;
        let mut seen = HashSet::new();
        for ran in [TESTED, &stale] {
            for files in [true, false] {
                let line = if files { DONE.to_owned() } else { DONE.replacen(r#","files":4,"add":42,"del":7"#, "", 1) };
                let mut c = with_ran(&line, ran);
                c.apply(&J::parse(forks).unwrap());
                for width in (141..900).step_by(3).map(f64::from) {
                    let mut opened = Opened::default();
                    opened.toggle(&Act::Ran("t".into()));
                    let built = build(&c, &mut Cache::default(), &opened, width, 0.);
                    let line = &built.rows[3..];
                    assert_eq!(line.len(), 3 + usize::from(files), "{width}: {:?}", kinds(&built));
                    for (k, row) in line.iter().enumerate() {
                        assert!(row.x + row.width <= width + 0.01, "{width}: {row:?}");
                        assert!(line[..k].iter().all(|before| row.y >= before.y + before.height || row.y == before.y && row.height == before.height && row.x >= before.x + before.width + BESIDE), "{width}: {row:?}");
                    }
                    let Some(Body::Foot { actions }) = line.iter().map(|row| &row.body).find(|body| matches!(body, Body::Foot { .. })) else { panic!() };
                    let names: Vec<&str> = actions.iter().map(Action::title).collect();
                    assert_eq!(names, ["Copy", "Reply", "Fork"], "{width}");
                    let ys: HashSet<i64> = line[..line.len() - 1].iter().map(|row| row.y as i64).collect();
                    seen.insert((ys.len(), actions[0].words.is_some()));
                }
            }
        }
        // On one line with words and with signs; and on two and three.
        assert!([(1, true), (1, false), (2, true), (3, true)].iter().all(|shape| seen.contains(shape)), "{seen:?}");
    }

    /// What a message quotes is one line over it, which opens to all of it.
    #[test]
    fn what_a_message_quotes_is_a_line_over_its_words_until_it_is_opened() {
        let said = r"> **Claude Code’s answer**\n>\n> One **line** of it.\n> Two.\n\nWhy?";
        let c = conversation(&[&DONE.replacen(r#""text":"Go""#, &format!(r#""text":"{said}""#), 1)]);
        let mut opened = Opened::default();
        let shown = |opened: &Opened| build(&c, &mut Cache::default(), opened, 600., 0.).rows.into_iter().filter(|row| row.id == "u").map(|row| words(&row)).collect::<Vec<_>>();
        assert_eq!(shown(&opened), ["Claude Code’s answer One line of it.", "Why?"]);
        opened.toggle(&Act::Run("u/quotes".into()));
        assert_eq!(shown(&opened), ["Claude Code’s answer One line of it.", "One **line** of it.\nTwo.", "Why?"]);
    }

    /// Beside a message Copy, Reply and Edit from Here stay in the column,
    /// where a press finds them: with their words while there is room, else
    /// as signs, and in the narrowest as many as go there.
    #[test]
    fn what_can_be_done_with_a_message_stays_in_the_column_however_long_it_is() {
        let shown = |words: &str, width: f64| {
            let mut c = conversation(&[&DONE.replacen(r#""text":"Go""#, &format!(r#""text":"{words}""#), 1)]);
            c.apply(&J::parse(r#"{"n":2,"state":{"can":["rewind"]}}"#).unwrap());
            let built = build(&c, &mut Cache::default(), &Opened::default(), width, 0.);
            let row = built.rows.iter().find(|row| matches!(row.body, Body::Bubble { .. })).unwrap();
            let Body::Bubble { actions, .. } = &row.body else { unreachable!() };
            assert!(actions.is_empty() || under::width(actions) + under::ASIDE <= row.x, "{width}: {} beside {}", under::width(actions), row.x);
            (actions.iter().map(|a| a.title().to_owned()).collect::<Vec<_>>(), actions.iter().all(|a| a.words.is_some()))
        };
        let long = "Write both files again and keep what they had, as the next step needs it. ".repeat(4);
        let all = ["Copy", "Reply", "Edit from Here"].map(str::to_owned).to_vec();
        for width in (120..900).step_by(7).map(f64::from) {
            shown(&long, width);
            shown("Go", width);
        }
        assert_eq!(shown("Go", 630.), (all.clone(), true));
        assert_eq!(shown(&long, 630.), (all.clone(), false));
        assert_eq!(shown(&long, 400.), (all[..2].to_vec(), false));
    }

    #[test]
    fn an_answer_is_told_with_what_ran_as_its_card_says_it() {
        let ask = |id: &str, by: &str, choice: &str, rest: &str| format!(r#"{{"id":"{id}","kind":"ask","turn":"t","at":4,"of":"allow","state":"answered","answer":{{"by":"{by}","choice":"{choice}"}},"choices":[{{"id":"allow","name":"Allow","main":true}},{{"id":"always","name":"Always Allow npm test in This Chat"}},{{"id":"deny","name":"Don’t Allow","no":true}}],{rest}}}"#);
        let here = super::super::line::signed();
        let cards = [
            ask("a1", &here, "allow", r#""title":"Run this command?","code":"cd /w && git push","short":"git push""#),
            ask("a2", "Ada’s iPhone", "deny", r#""title":"Run this command?","code":"rm -rf target""#),
            ask("a3", "Ada’s iPhone", "always", r#""title":"Run this command?","code":"npm test""#),
            ask("a4", "", "allow", r#""title":"Allow Preview?""#),
        ];
        let told = |id: &str, said: &str, what: &str, by: &str| format!(r#"{{"ask":"{id}","said":"{said}","what":"{what}","by":"{by}"}}"#);
        let answers = [
            told("a1", "yes", "git push", &here),
            told("a2", "no", "rm -rf target", "Ada’s iPhone"),
            told("a3", "always", "Always Allow npm test in This Chat", "Ada’s iPhone"),
            told("a4", "yes", "Preview", ""),
            // One this window does not hold.
            told("gone", "no", "git fetch", "Ada’s iPhone"),
        ];
        let line = DONE.replacen(r#",{"id":"x2""#, &format!(r#",{},{{"id":"x2""#, cards.join(",")), 1);
        let c = with_ran(&line, &format!(r#"{{"line":"answers","allowed":3,"refused":2,"answers":[{}]}}"#, answers.join(",")));
        let mut opened = Opened::default();
        opened.toggle(&Act::Ran("t".into()));
        opened.toggle(&Act::Turn("t".into()));
        let built = build(&c, &mut Cache::default(), &opened, 700., 0.);
        let row = built.rows.iter().find(|row| matches!(row.body, Body::WhatRan { .. })).unwrap();
        assert_eq!(
            words(row).lines().collect::<Vec<_>>(),
            [
                "[allowed] Allowed git push · you, here",
                "[refused] Not allowed: rm -rf target · you, on Ada’s iPhone",
                "[allowed] Always Allow npm test in This Chat · you, on Ada’s iPhone",
                "[allowed] Allowed Preview",
                "[refused] Not allowed: git fetch · you, on Ada’s iPhone",
                "Ran with Full Access.",
            ]
        );
        let cards: Vec<String> = built.rows.iter().filter(|row| matches!(row.body, Body::Answered { .. })).map(words).collect();
        assert_eq!(cards[..2], ["Allowed git push · you, here", "Not allowed: rm -rf target · you, on Ada’s iPhone"]);
    }

    #[test]
    fn the_pictures_of_a_turn_are_tiles_in_what_ran_and_stay_in_it() {
        let shot = |id: &str, at: usize| format!(r#"{{"id":"{id}","kind":"step","turn":"t","at":{at},"verb":"run","title":"Ran","what":"shot","state":"done","pictures":[{{"file":"/w/{id}.png","type":"image/png","w":1200,"h":800}}]}}"#);
        let line = DONE.replacen(r#",{"id":"x2""#, &format!(r#",{},{{"id":"x2""#, (5..9).map(|n| shot(&format!("p{n}"), n)).collect::<Vec<_>>().join(",")), 1);
        let c = with_ran(&line, r#"{"line":"pictures","pictures":4}"#);
        let mut opened = Opened::default();
        opened.toggle(&Act::Ran("t".into()));
        for width in [150., 240., 300., 700.] {
            let built = build(&c, &mut Cache::default(), &opened, width, 0.);
            let row = built.rows.last().unwrap();
            let Body::WhatRan { lines } = &row.body else { panic!("{:?}", kinds(&built)) };
            let tiles = &lines[0].tiles;
            assert!(tiles.iter().all(|tile| tile.x + tile.width <= width && tile.y + tile.height < lines[0].height), "{width}: {tiles:?}");
            let hidden = tiles.iter().map(|tile| tile.more).max().unwrap();
            assert_eq!(tiles.iter().filter(|tile| tile.more == 0).count() + hidden, 4, "{width}");
            assert!(tiles.iter().filter(|tile| tile.more > 0).all(|tile| tile.act == Some(Act::Into("t".into(), None))));
        }
        // None where the turn counts none: its steps show theirs.
        let c = with_ran(&line, r#"{"line":"commands","n":4,"others":4}"#);
        let built = build(&c, &mut Cache::default(), &opened, 700., 0.);
        assert_eq!(words(built.rows.last().unwrap()), "4 commands\nRan with Full Access.");
    }

    #[test]
    fn what_was_laid_out_at_one_size_of_the_text_is_not_taken_for_another() {
        let c = conversation(&[DONE]);
        let mut cache = Cache::default();
        for points in [14, 20, 11, 14] {
            let _size = Size::of(points).hold();
            let built = build(&c, &mut cache, &Opened::default(), 600., 0.);
            let Body::Text { laid } = &built.rows[2].body else { panic!("{:?}", kinds(&built)) };
            let run = laid.lines.iter().flat_map(|line| &line.runs).next().unwrap();
            assert!((run.style.wide(&run.text) - run.width).abs() < 0.5, "{points}: {run:?}");
        }
    }

    #[test]
    fn what_was_asked_during_a_turn_keeps_its_answer_once_the_turn_folds() {
        let item = |id: &str, kind: &str, rest: &str| format!(r#"{{"id":"{id}","kind":"{kind}","turn":"t","at":3,{rest}}}"#);
        let step = |id: &str| item(id, "step", r#""verb":"run","title":"Ran","what":"make","state":"done""#);
        let said = |id: &str, text: &str| item(id, "text", &format!(r#""text":"{text}""#));
        let asked = |id: &str, text: &str| item(id, "user", &format!(r#""text":"{text}","state":"sent""#));
        let list = [
            r#"{"id":"u","kind":"user","at":1,"text":"Go","state":"sent"}"#.to_owned(),
            r#"{"id":"t","kind":"turn","at":2,"began":0,"ms":72000,"end":"done"}"#.to_owned(),
            said("a", "I look."), step("s1"), asked("q1", "When?"), step("s2"), said("b", "Tomorrow."), said("c", "I go on."), step("s3"),
            asked("q2", "Sure?"), asked("q3", "Really?"), said("d", "Yes."), step("s4"), said("e", "Done."),
        ];
        let c = conversation(&[&format!(r#"{{"n":1,"set":[{}]}}"#, list.join(","))]);
        let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
        let said: Vec<_> = built.rows.iter().filter(|row| ["b", "c", "d", "e", "a", "q1", "q2", "q3"].contains(&row.id.as_str()) && row.part == 0).map(|row| row.id.as_str()).collect();
        assert_eq!(said, ["q1", "b", "q2", "q3", "d", "e"], "{:?}", kinds(&built));
        // The answer stands apart from the last words, which would read as
        // a part of it: steps between them are out of sight.
        let row = |id: &str| built.rows.iter().find(|row| row.id == id && row.part == 0).unwrap();
        assert_eq!(row("e").y - row("d").y - row("d").height, 10. + APART);
    }

    #[test]
    fn a_trusted_folder_goes_by_its_name() {
        let ask = |choice: &str| format!(r#"{{"n":1,"set":[{{"id":"trust-1","kind":"ask","at":1,"of":"allow","trust":true,"title":"Do you trust this folder?","what":"/Users/ada/Developer/orbit","state":"answered","answer":{{"by":"Ada","choice":"{choice}"}},"choices":[{{"id":"trust","name":"Trust and Go On","main":true}},{{"id":"deny","name":"Don’t Trust","no":true}}]}}]}}"#);
        let said = |choice: &str| build(&conversation(&[&ask(choice)]), &mut Cache::default(), &Opened::default(), 600., 0.).rows.iter().map(words).collect::<Vec<_>>();
        assert_eq!((said("trust"), said("deny")), (vec!["Trusted orbit · you, on Ada".to_owned()], vec!["Not trusted: orbit · you, on Ada".to_owned()]));
        // Several by the names of all of them.
        let said = |choice: &str, folders: &[&str]| {
            let several = ask(choice).replace(r#""what":"/Users/ada/Developer/orbit""#, &format!(r#""what":"{}","folders":["{}"]"#, folders.join(", "), folders.join(r#"",""#)));
            build(&conversation(&[&several]), &mut Cache::default(), &Opened::default(), 600., 0.).rows.iter().map(words).collect::<Vec<_>>()
        };
        assert_eq!(said("trust", &["/dev/web", "/dev/server"]), ["Trusted web and server · you, on Ada"]);
        assert_eq!(said("deny", &["/dev/web", "/dev/server", "/dev/docs/"]), ["Not trusted: web, server and docs · you, on Ada"]);
    }

    #[test]
    fn a_turn_says_what_came_and_what_went_each_where_there_is_any() {
        let said = |add: u64, del: u64| {
            let turn = format!(r#"{{"n":1,"set":[{{"id":"t1","kind":"turn","at":1,"began":0,"ms":72000,"end":"done","files":1,"add":{add},"del":{del}}},{{"id":"a","kind":"text","turn":"t1","at":2,"text":"Done."}}]}}"#);
            let feed = build(&conversation(&[&turn]), &mut Cache::default(), &Opened::default(), 600., 0.);
            feed.rows.iter().find(|row| matches!(row.body, Body::Summary { .. })).map(|row| (words(row), row.width)).unwrap()
        };
        assert_eq!([said(42, 7).0, said(3, 0).0, said(0, 1).0, said(0, 0).0], ["1 file +42 −7", "1 file +3", "1 file −1", "1 file"]);
        // Its button is as wide as its words.
        assert!(said(0, 0).1 < said(3, 0).1 && said(3, 0).1 < said(42, 7).1);
        // A name longer than there is room for has its end.
        let named = |width: f64| {
            let turn = r#"{"n":1,"set":[{"id":"t1","kind":"turn","at":1,"began":0,"ms":72000,"end":"done","files":1,"add":14,"del":3,"checkpoint":{"before":"aa","file":"how_the_window_lays_out_what_is_long_in_a_narrow_pane.rs"}},{"id":"a","kind":"text","turn":"t1","at":2,"text":"Done."}]}"#;
            let feed = build(&conversation(&[turn]), &mut Cache::default(), &Opened::default(), width, 0.);
            feed.rows.iter().find(|row| matches!(row.body, Body::Summary { .. })).map(|row| (words(row), row.width)).unwrap()
        };
        for (width, most) in [(190., 190.), (600., 420.)] {
            let (words, wide) = named(width);
            assert!(words.starts_with('…') && words.ends_with("pane.rs +14 −3") && wide <= most, "{words} {wide}");
        }
    }

    #[test]
    fn a_command_refused_reads_as_one_that_was_not_allowed() {
        let said = |code: &str, name: &str| {
            let ask = format!(r#"{{"n":1,"set":[{{"id":"a","kind":"ask","at":1,"of":"allow","state":"answered","title":"Run this command?"{code},"answer":{{"by":"Ada","choice":"no"}},"choices":[{{"id":"yes","name":"Allow","main":true}},{{"id":"no","name":"{name}","no":true}}]}}]}}"#);
            build(&conversation(&[&ask]), &mut Cache::default(), &Opened::default(), 600., 0.).rows.iter().map(|row| words(row).replace("  ", " ")).collect::<Vec<_>>()
        };
        let command = r#","code":"rm -rf target""#;
        for name in ["Don’t Allow", "Don’t Allow…"] {
            assert_eq!(said(command, name), ["Not allowed: rm -rf target · you, on Ada"]);
            assert_eq!(said("", name), ["Not allowed · you, on Ada"]);
        }
        assert_eq!(said(command, "Keep It"), ["Keep It: rm -rf target · you, on Ada"]);
    }

    #[test]
    fn an_allowed_change_goes_by_its_files_name_and_opens_to_the_change() {
        let ask = |id: &str, rest: &str| format!(r#"{{"id":"{id}","kind":"ask","of":"allow","state":"answered","answer":{{"by":"Ada","choice":"allow"}},"choices":[{{"id":"allow","name":"Allow","main":true}}],{rest}}}"#);
        let diff = r#"--- /dev/null\n+++ b/notes.md\n@@ -0,0 +1,2 @@\n+One\n+Two\n"#;
        let file = ask("a1", &format!(r#""at":1,"title":"Write this file?","what":"notes.md","code":"{diff}","diff":"{diff}""#));
        let run = ask("a2", r#""at":2,"title":"Run this command?","code":"cd /tmp/orbit && cargo test","short":"cargo test""#);
        let c = conversation(&[&format!(r#"{{"n":1,"set":[{file},{run}]}}"#)]);
        let mut opened = Opened::default();
        let said = |built: &Built| built.rows.iter().map(words).collect::<Vec<_>>();
        assert_eq!(said(&build(&c, &mut Cache::default(), &opened, 600., 0.)), ["Allowed notes.md · you, on Ada", "Allowed cargo test · you, on Ada"]);
        opened.toggle(&Act::Step("a1".into()));
        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
        let Body::Box { lines, framed: true, path, .. } = &built.rows[1].body else { panic!("{:?}", built.rows[1].body) };
        assert_eq!((path.as_str(), lines.iter().map(|line| line.sign).collect::<Vec<_>>()), ("notes.md", vec![1, 1]));
    }

    #[test]
    fn a_running_turn_leaves_out_short_thoughts_times_under_a_second_and_the_step_a_card_asks_for() {
        let c = conversation(&[
            r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0},{"id":"h1","kind":"thought","turn":"t","at":2,"text":"Quick.","ms":1200},{"id":"r","kind":"step","turn":"t","at":3,"verb":"run","title":"Ran","what":"ls","state":"done","exit":0,"ms":400},{"id":"h2","kind":"thought","turn":"t","at":4,"text":"Long.","ms":6000},{"id":"e","kind":"step","turn":"t","at":5,"verb":"edit","title":"Editing","what":"a.rs","state":"doing"},{"id":"a","kind":"ask","turn":"t","at":6,"of":"allow","title":"Make this edit?","state":"open","choices":[]},{"id":"h3","kind":"thought","turn":"t","at":7,"text":"Now","open":true}]}"#,
            r#"{"n":2,"state":{"asks":["a"]}}"#,
        ]);
        let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
        // The live thought is one line, and has its words under it for who
        // opened that; they stay as it ends, however short it was and
        // whatever is hidden of what went well.
        assert_eq!(kinds(&built), ["step Ran ls", "step Thought ", "Now"]);
        let mut asked = Opened::default();
        asked.toggle(&Act::Thought("h3".into()));
        assert_eq!(kinds(&build(&c, &mut Cache::default(), &asked, 600., 0.)), ["step Ran ls", "step Thought ", "Now", "Thought"]);
        let ended = |shows: Steps| {
            let mut c = conversation(&[r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0},{"id":"h3","kind":"thought","turn":"t","at":7,"text":"Now","ms":900}]}"#]);
            c.apply(&J::parse(r#"{"n":2,"state":{"phase":"working"}}"#).unwrap());
            let mut opened = Opened { shows, ..Opened::default() };
            opened.toggle(&Act::Thought("h3".into()));
            kinds(&build(&c, &mut Cache::default(), &opened, 600., 0.))
        };
        assert_eq!((ended(Steps::Everything), ended(Steps::HideWorked)), (vec!["step Thought ".to_owned(), "Thought".into()], vec!["step Thought ".into(), "Thought".into()]));
        let Body::Step { right, .. } = &built.rows[0].body else { panic!() };
        assert!(right.is_empty(), "{right:?}");
        // What it thinks is written as an answer is, and reads as one.
        let written = conversation(&[r#"{"n":1,"set":[{"id":"h3","kind":"thought","at":1,"text":"**Look at `Target`**\n\n- one\n- two","open":true}]}"#]);
        let built = build(&written, &mut Cache::default(), &asked, 600., 0.);
        assert_eq!(built.rows.last().map(words).as_deref(), Some("Look at Target\none\ntwo"));
        // Opened, a finished turn shows every thought.
        let c = conversation(&[r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0,"ms":800,"end":"done"},{"id":"h1","kind":"thought","turn":"t","at":2,"text":"Quick.","ms":1200},{"id":"x","kind":"text","turn":"t","at":3,"text":"Done."}]}"#]);
        let mut opened = Opened::default();
        opened.toggle(&Act::Turn("t".into()));
        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["fold Worked open", "step Thought ", "text", "foot"]);
    }

    /// While a card asks, the turn waits for the person; and what is left of
    /// its list in a finished turn is a line that opens.
    #[test]
    fn a_turn_says_that_it_waits_for_the_person_and_its_list_is_one_line_later() {
        let turn = |end: &str, state: &str| {
            let c = conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1000{end}}},{{"id":"p","kind":"plan","turn":"t","at":2,"steps":[{{"text":"One","state":"done"}},{{"text":"Two","does":"Doing two","state":"doing"}}]}},{{"id":"r","kind":"step","turn":"t","at":3,"verb":"run","title":"Ran","what":"ls","state":"done"}},{{"id":"x","kind":"text","turn":"t","at":4,"text":"Done."}}],"state":{state}}}"#)]);
            let mut opened = Opened::default();
            opened.toggle(&Act::Turn("t".into()));
            let shown = |opened: &Opened| build(&c, &mut Cache::default(), opened, 600., 9000.).rows.iter().map(words).collect::<Vec<_>>();
            let folded = shown(&opened);
            opened.toggle(&Act::Step("p".into()));
            (folded, shown(&opened))
        };
        assert_eq!(turn("", r#"{"phase":"asking"}"#).0, ["Waiting for you", "Ran ls", "Done."]);
        assert_eq!(turn("", r#"{"phase":"working"}"#).0[0], "Working for 8 s");
        let (folded, open) = turn(r#","ms":8000,"end":"done""#, r#"{"phase":"quiet"}"#);
        assert_eq!(folded[1..3], ["To-dos  1/2", "Ran ls"]);
        assert_eq!(open[1..4], ["To-dos  1/2", "One", "Doing two"]);
    }

    #[test]
    fn a_command_line_says_it_short_and_opens_whole() {
        let c = conversation(&[r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0},{"id":"r","kind":"step","turn":"t","at":2,"verb":"run","title":"Ran","what":"cd \"/w/Moonship Workspaces/orbit\" && cargo test","short":"cargo test","state":"done","exit":0,"out":"ok"}]}"#]);
        let mut opened = Opened::default();
        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["step Ran cargo test"]);
        opened.toggle(&Act::Step("r".into()));
        let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built)[0], "step Ran cargo test");
    }

    /// A command that printed nothing opens all the same where something let
    /// it run without asking, which its line does not say.
    #[test]
    fn a_step_that_ran_without_asking_says_what_let_it_once_it_is_opened() {
        const WHY: &str = "Allowed without asking, by CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS.";
        let step = |more: &str| format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0}},{{"id":"r","kind":"step","turn":"t","at":2,"verb":"run","title":"Ran","what":"rm -rf x","state":"done","exit":0{more}}}]}}"#);
        for (more, under) in [("", vec![]), (r#","why":"@""#, vec![WHY]), (r#","out":"gone","why":"@""#, vec!["gone", WHY])] {
            let c = conversation(&[&step(more).replace('@', WHY)]);
            let mut opened = Opened::default();
            let said = |opened: &Opened| build(&c, &mut Cache::default(), opened, 900., 0.).rows.iter().map(words).collect::<Vec<_>>();
            assert_eq!(said(&opened), ["Ran rm -rf x"]);
            opened.toggle(&Act::Step("r".into()));
            assert_eq!(said(&opened)[1..], under, "{more}");
        }
    }

    /// The line of a command that goes into another repository says the way
    /// there. What ran, whole, is what opens under it and what is copied.
    #[test]
    fn a_command_in_another_repository_opens_whole_and_is_copied_whole() {
        let step = |more: &str| format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0}},{{"id":"r","kind":"step","turn":"t","at":2,"verb":"run","title":"Ran","what":"cd \"/w/Acme Work/server\" && npm test","short":"cd ../server && npm test","state":"done","exit":0{more}}}]}}"#);
        for (more, under) in [("", ""), (r#","out":"ok""#, "\nok")] {
            let c = conversation(&[&step(more)]);
            let mut opened = Opened::default();
            assert_eq!(kinds(&build(&c, &mut Cache::default(), &opened, 600., 0.)), ["step Ran cd ../server && npm test"]);
            opened.toggle(&Act::Step("r".into()));
            let built = build(&c, &mut Cache::default(), &opened, 600., 0.);
            assert_eq!(built.rows.iter().map(words).collect::<Vec<_>>(), ["Ran cd ../server && npm test".to_owned(), format!("cd \"/w/Acme Work/server\" && npm test{under}")]);
            assert_eq!(copied(c.get("r").unwrap()), "cd \"/w/Acme Work/server\" && npm test");
        }
        // Into the chat's own folder nothing of it is lost.
        let own = conversation(&[&step("").replace("cd ../server && npm test", "npm test")]);
        assert_eq!(copied(own.get("r").unwrap()), "npm test");
    }

    /// The real lab of 0.29 (C10): a message not sent says why, whatever
    /// the agent, over "Not sent."; one that only says it was not sent
    /// shows nothing more.
    #[test]
    fn a_message_not_sent_says_why_over_its_send_again() {
        let refused = |why: &str| {
            let line = format!(r#"{{"n":1,"set":[{{"id":"u","kind":"user","at":1,"text":"!ls","state":"failed","why":{}}}]}}"#, J::from(why).text());
            let built = build(&conversation(&[&line]), &mut Cache::default(), &Opened::default(), 600., 0.);
            built.rows.iter().find_map(|row| match &row.body {
                Body::Below(below) if below.of == "unsent" => Some(below.why.as_ref().map(|laid| laid.lines.iter().map(line_text).collect::<Vec<_>>().join(" "))),
                _ => None,
            })
        };
        let pi = "In its Terminal, Pi runs a message that begins with ! as a command. Type ! first in the empty field to run one, or begin the message with a word.";
        assert_eq!(refused(pi), Some(Some(pi.to_owned())));
        assert_eq!(refused("It was not sent: nobody had this chat open for a minute while it waited."), Some(Some("Nobody had this chat open for a minute while it waited.".to_owned())));
        assert_eq!(refused("It was not sent."), Some(None));
        assert_eq!(refused("  "), Some(None));
    }

    #[test]
    fn every_end_of_a_turn_can_be_told_apart_later() {
        let ends = |end: &str, ms: &str| {
            let line = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0{ms},"end":"{end}"}},{{"id":"x","kind":"text","turn":"t","at":2,"text":"Half an ans"}}]}}"#);
            kinds(&build(&conversation(&[&line]), &mut Cache::default(), &Opened::default(), 600., 0.))
        };
        assert_eq!(ends("done", r#","ms":8000"#), ["text", "foot"]);
        assert_eq!(ends("stopped", r#","ms":8000"#), ["fold Stopped after 8 s", "text", "foot"]);
        assert_eq!(ends("failed", r#","ms":8000"#), ["fold Failed after 8 s", "text", "foot"]);
        assert_eq!(ends("unknown", ""), ["fold Cut off", "text", "foot"]);
        // One its plan stopped waits for its plan, in the warning tone; one
        // that failed for anything else says so as before.
        assert_eq!(ends("failed", r#","ms":312000,"by":"plan""#), ["fold Plan ran out after 5 m 12 s warn", "text", "foot"]);
        assert_eq!(ends("failed", r#","by":"plan""#), ["fold Plan ran out warn", "text", "foot"]);
        assert_eq!(ends("failed", ""), ["fold Failed", "text", "foot"]);
        // With all of it in sight there is nothing to open; a step under it
        // is.
        let opens = |step: &str| {
            let line = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0,"end":"stopped"}}{step},{{"id":"x","kind":"text","turn":"t","at":3,"text":"Half an ans"}}]}}"#);
            build(&conversation(&[&line]), &mut Cache::default(), &Opened::default(), 600., 0.).rows[0].act.is_some()
        };
        assert!(!opens("") && opens(r#",{"id":"s","kind":"step","turn":"t","at":2,"verb":"run","title":"Ran","what":"make","state":"done"}"#));
        // One a message sent into it cut short says so under what it said
        // (0.29); a reader of before sees it stopped.
        let cut = r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0,"ms":18000,"end":"stopped","by":"message"},{"id":"x","kind":"text","turn":"t","at":2,"text":"counting 1 2"},{"id":"cut-t","kind":"note","turn":"t","at":3,"tone":"plain","of":"cut","text":"Cut short by the message you sent."}]}"#;
        assert_eq!(kinds(&build(&conversation(&[cut]), &mut Cache::default(), &Opened::default(), 600., 0.)), ["fold Cut short after 18 s", "text", "Note", "foot"]);
    }

    #[test]
    fn a_message_that_waits_between_a_turns_items_keeps_the_turn_whole() {
        let c = conversation(&[r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0,"ms":5000,"end":"done"},{"id":"s1","kind":"step","turn":"t","at":2,"verb":"read","title":"Read","what":"a.rs","state":"done"},{"id":"w","kind":"user","at":3,"text":"Later","state":"waiting"},{"id":"s2","kind":"step","turn":"t","at":4,"verb":"read","title":"Read","what":"b.rs","state":"done"},{"id":"x","kind":"text","turn":"t","at":5,"text":"Done."}]}"#]);
        let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
        assert_eq!(kinds(&built), ["fold Worked for 5 s · 2 steps", "text", "foot"]);
    }

    #[test]
    fn a_sub_agents_steps_lie_under_its_line_and_open_with_it() {
        let set = |state: &str, title: &str, rest: &str| {
            format!(
                r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0}},{{"id":"a","kind":"step","turn":"t","at":2,"verb":"agent","title":"{title}","what":"Find the callers","state":"{state}"{rest}}},{{"id":"s1","kind":"step","in":"a","at":3,"verb":"run","title":"Ran","what":"ls","state":"done"}},{{"id":"m","kind":"step","turn":"t","at":4,"verb":"run","title":"Running","what":"make","state":"doing"}},{{"id":"s2","kind":"step","in":"a","at":5,"verb":"read","title":"Read","what":"a.rs","state":"done"}},{{"id":"x","kind":"text","in":"a","at":6,"text":"Two callers."}}]}}"#
            )
        };
        let right = |built: &Built| match &built.rows[0].body {
            Body::Step { right, .. } => right.iter().map(|(said, _)| said.clone()).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        let mut opened = Opened::default();
        let working = conversation(&[&set("doing", "Asking a sub-agent", "")]);
        let built = build(&working, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["step Asking a sub-agent Find the callers", "step Read a.rs", "step Running make"]);
        assert_eq!(right(&built), ["2 steps"]);
        // Its report is told once: as its own words.
        let done = conversation(&[&set("done", "Asked a sub-agent", r#","ms":72000,"out":"Two callers.""#)]);
        let built = build(&done, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["step Asked a sub-agent Find the callers", "step Running make"]);
        assert_eq!(right(&built), ["2 steps · 1 m 12 s"]);
        // Nothing stands over its title in a narrow pane.
        assert_eq!([230., 170.].map(|width| right(&build(&done, &mut Cache::default(), &opened, width, 0.))), [vec!["1 m 12 s"], vec![]]);
        opened.toggle(&Act::Step("a".into()));
        let built = build(&done, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["step Asked a sub-agent Find the callers", "step Ran ls", "step Read a.rs", "text", "step Running make"]);
    }

    #[test]
    fn what_goes_on_in_the_background_stays_in_sight_under_a_folded_turn() {
        let line = |state: &str| {
            format!(
                r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0,"ms":11000,"end":"done"}},{{"id":"a","kind":"step","turn":"t","at":2,"verb":"agent","title":"Asking a sub-agent","what":"Look around","state":"{state}"}},{{"id":"r","kind":"step","turn":"t","at":3,"verb":"run","title":"Ran","what":"ls","state":"done"}},{{"id":"x","kind":"text","turn":"t","at":4,"text":"It runs."}}]}}"#
            )
        };
        let rows = |state: &str| kinds(&build(&conversation(&[&line(state)]), &mut Cache::default(), &Opened::default(), 600., 0.));
        assert_eq!(rows("doing"), ["fold Worked for 11 s · 2 steps", "text", "step Asking a sub-agent Look around"]);
        assert_eq!(rows("done"), ["fold Worked for 11 s · 2 steps", "text", "foot"]);
        // What the sub-agent says afterwards is never the turn's last word.
        let later = r#"{"n":2,"set":[{"id":"y","kind":"text","turn":"t","in":"a","at":9,"text":"Two callers."}]}"#;
        let built = build(&conversation(&[&line("done"), later]), &mut Cache::default(), &Opened::default(), 600., 0.);
        assert_eq!(built.rows.iter().map(words).collect::<Vec<_>>(), ["Worked for 11 s · 2 steps", "It runs.", ""]);
    }

    /// The rows of one turn with `steps` in it, opened as `opened` says.
    fn rows_of(steps: &[&str], end: &str, opened: &Opened) -> Vec<String> {
        let steps: Vec<String> = steps.iter().enumerate().map(|(k, step)| format!(r#"{{"id":"s{k}","kind":"step","turn":"t","at":{},{step}}}"#, k + 2)).collect();
        let set = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1{end}}},{}]}}"#, steps.join(","));
        let built = build(&conversation(&[&set]), &mut Cache::default(), opened, 600., 2e12);
        built.rows.iter().filter(|row| !matches!(row.body, Body::Now { .. })).map(|row| words(row).replace('\n', " / ")).collect()
    }

    #[test]
    fn a_folded_line_counts_a_file_once_and_says_what_was_not_mended_since() {
        let edit = r#""verb":"edit","title":"Edited","what":"src/render.rs","state":"done""#;
        let run = |what: &str, exit: u8| format!(r#""verb":"run","title":"Ran","what":"{what}","state":"done","exit":{exit}"#);
        let (failed, went) = (run("cargo test", 101), run("cargo test", 0));
        let folded = |steps: &[&str]| rows_of(steps, r#","ms":72000,"end":"done""#, &Opened::default())[0].clone();
        assert_eq!(folded(&[edit, edit, &failed, &went]), "Worked for 1 m 12 s · 4 steps");
        assert_eq!(folded(&[edit, &went, &failed, &failed]), "Worked for 1 m 12 s · 4 steps · 2 failed");
        // While it runs, over the last three.
        let runs = |steps: &[&str]| rows_of(steps, "", &Opened::default()).iter().find(|said| said.starts_with("Edited")).cloned().unwrap();
        assert_eq!(runs(&[edit, edit, &failed, &went, &went, &went]), "Edited 1 file, ran 1 command · 1 failed");
        assert_eq!((failing("Edited 1 file · 1 failed"), failing("Worked for 2 s · 1 step")), (17, 24));
    }

    #[test]
    fn three_sub_agents_begun_in_a_row_are_one_line_that_opens_to_them() {
        let agent = |state: &str| format!(r#""verb":"agent","title":"Asked a sub-agent","what":"Look","began":1999999940000,"ms":30000,"state":"{state}","came":"It is in place.rs.""#);
        let (works, done, failed) = (agent("doing"), agent("done"), agent("failed"));
        let all = [works.as_str(), &done, &failed];
        let mut opened = Opened::default();
        assert_eq!(rows_of(&all, "", &opened).iter().filter(|said| said.contains("sub-agent")).collect::<Vec<_>>(), ["3 sub-agents 1 working, 1 failed 1 m"]);
        opened.runs.insert("s0/agents".into());
        let open = rows_of(&all, "", &opened);
        assert_eq!(open.iter().filter(|said| said.starts_with("Asked a sub-agent")).count(), 3, "{open:?}");
        // One that ended does not leave the others where what worked folds,
        // until all of them ended well.
        let hides = Opened { shows: Steps::HideWorked, ..Opened::default() };
        let lines = |steps: &[&str]| rows_of(steps, "", &hides).into_iter().filter(|said| said.contains("agent")).collect::<Vec<_>>();
        assert_eq!(lines(&[&works, &done, &works]), ["3 sub-agents 2 working 1 m"]);
        assert_eq!(lines(&[&done, &done, &done]), ["Ran 3 agents"]);
        // Of two each has its own; under one that ended, what it came to.
        let two = rows_of(&all[..2], "", &Opened::default());
        assert!(!two.iter().any(|said| said.contains("sub-agents")) && two.contains(&"It is in place.rs.".to_owned()), "{two:?}");
    }

    #[test]
    fn all_a_step_printed_can_be_read_and_what_was_found_shows_from_its_beginning() {
        let lines: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
        let step = |verb: &str, more: &str| format!(r#""verb":"{verb}","title":"Did","what":"x","state":"done","out":"{}"{more}"#, lines.join("\\n"));
        let mut opened = Opened::default();
        opened.steps.insert("s0".into());
        opened.turns.insert("t".into());
        let end = r#","ms":72000,"end":"done""#;
        let said = |step: &str, opened: &Opened| rows_of(&[step], end, opened)[2].split(" / ").map(str::to_owned).collect::<Vec<_>>();
        let (ran, found) = (step("run", ""), step("search", ""));
        let shown = said(&ran, &opened);
        assert_eq!((shown[0].as_str(), shown[1].as_str(), shown.len()), ("18 earlier lines", "19", 13));
        let shown = said(&found, &opened);
        assert_eq!((shown[0].as_str(), shown[12].as_str()), ("1", "18 more lines"));
        assert_eq!(said(&step("run", r#","cut":90000"#), &opened)[0], format!("{} earlier", crate::app::attached::bytes(90000)));
        opened.out.insert("s0".into(), FIT + FIT_MORE);
        assert_eq!(said(&ran, &opened).len(), 30);
    }

    /// A bar that redraws itself is one line, no code stands there as
    /// letters, and the colours are the program's: at work and once opened.
    #[test]
    fn what_a_command_printed_stands_there_as_a_terminal_shows_it() {
        let out = r"\u001b[32m   Compiling\u001b[0m orbit\r\n 10%\r 60%\r100% done\n\u001b[?25l\u001b[1;31merror\u001b[0m: no `main`\n";
        let step = |state: &str| format!(r#""verb":"run","title":"Ran","what":"cargo run","state":"{state}","out":"{out}""#);
        let boxes = |step: &str, opened: &Opened, end: &str| {
            let built = build(&conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0{end}}},{{"id":"s0","kind":"step","turn":"t","at":2,{step}}}]}}"#)]), &mut Cache::default(), opened, 600., 0.);
            built.rows.iter().filter_map(|row| if let Body::Box { lines, .. } = &row.body { Some(lines.clone()) } else { None }).next().expect("a box")
        };
        let mut opened = Opened::default();
        opened.turns.insert("t".into());
        let live = boxes(&step("doing"), &opened, "");
        opened.steps.insert("s0".into());
        for lines in [live, boxes(&step("done"), &opened, r#","ms":72000,"end":"done""#)] {
            assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["   Compiling orbit", "100% done", "error: no `main`"]);
            let error = &lines[2].look[0];
            assert!(error.0 == "error" && error.1.bold && error.1.ink == Some(crate::chat::printed::Tint::Named(1)), "{error:?}");
        }
        // A line longer than the box goes on in the next row.
        let long = format!(r#""verb":"run","title":"Ran","what":"make","state":"done","out":"{}""#, "word ".repeat(60));
        let lines = boxes(&long, &opened, r#","ms":72000,"end":"done""#);
        assert!(lines.len() > 3 && lines.iter().all(|line| text::wide(Style::Mono, line.text.trim_end()) <= 600. - 25. - 26.), "{lines:?}");
        assert_eq!(lines.iter().map(|line| line.text.trim_start()).collect::<String>(), "word ".repeat(60));
    }

    #[test]
    fn one_file_a_turn_changed_is_named_under_its_answer() {
        let edit = r#""verb":"edit","title":"Edited","what":"src/render.rs","state":"done""#;
        let end = |more: &str| format!(r#","ms":72000,"end":"done","files":1,"add":12,"del":4{more}"#);
        let said = |more: &str, steps: &[&str]| rows_of(steps, &end(more), &Opened::default()).pop().unwrap();
        assert_eq!(said("", &[edit, edit]), "render.rs +12 −4");
        // As the program names it, also where a command changed it.
        assert_eq!(said(r#","checkpoint":{"file":"docs/guide.md"}"#, &[r#""verb":"run","title":"Ran","what":"x","state":"done""#]), "guide.md +12 −4");
        assert_eq!(said("", &[r#""verb":"run","title":"Ran","what":"x","state":"done""#]), "1 file +12 −4");
    }

    #[test]
    fn a_command_its_line_cuts_stands_whole_over_what_it_printed() {
        let build_of = |what: &str, out: &str, width: f64| {
            let item = J::obj().with("id", "s").with("kind", "step").with("verb", "run").with("title", "Ran").with("what", what).with("state", "done").with("out", out);
            let mut opened = Opened::default();
            opened.steps.insert("s".into());
            let set = J::obj().with("n", 1.).with("set", J::Arr(vec![item])).text();
            let built = build(&conversation(&[&set]), &mut Cache::default(), &opened, width, 0.);
            built.rows.iter().filter_map(|row| if let Body::Box { lines, .. } = &row.body { Some((row.height, lines.iter().map(|l| (l.sign, l.text.clone())).collect::<Vec<_>>())) } else { None }).next()
        };
        let line = |sign: i8, text: &str| (sign, text.to_owned());
        // Its line says it all: opened, there is what it printed.
        assert_eq!(build_of("cargo test", "ok\n", 600.), Some((38., vec![line(0, "ok")])));
        assert_eq!(build_of("cargo test", "", 600.), None);
        // More lines than one, or a longer one than has room.
        assert_eq!(build_of("cargo test\ncargo bench", "ok\n", 600.), Some((74. + RAN_GAP, vec![line(RAN, "cargo test"), line(RAN, "cargo bench"), line(0, "ok")])));
        assert_eq!(build_of("cargo test\ncargo bench\n", "", 600.), Some((56., vec![line(RAN, "cargo test"), line(RAN, "cargo bench")])));
        let (_, lines) = build_of(&"word ".repeat(40), "ok\n", 300.).unwrap();
        assert!(lines.len() > 3 && lines[0].0 == RAN && lines.last() == Some(&line(0, "ok")), "{lines:?}");
        // A script's beginning, and how much more there is.
        let script = (1..=40).map(|n| format!("echo {n}")).collect::<Vec<_>>().join("\n");
        let (_, lines) = build_of(&script, "", 600.).unwrap();
        assert_eq!((lines.len(), lines[12].clone()), (13, line(CUT, "28 more lines")));
    }

    #[test]
    fn what_went_wrong_and_what_was_asked_stay_in_sight_however_little_shows() {
        let c = conversation(&[
            r#"{"n":1,"set":[{"id":"u","kind":"user","at":1,"text":"Fix it","state":"sent"},{"id":"t","kind":"turn","at":2,"began":0},{"id":"h","kind":"thought","turn":"t","at":3,"text":"Hm.","ms":9000},{"id":"r1","kind":"step","turn":"t","at":4,"verb":"read","title":"Read","what":"a.rs","state":"done"},{"id":"r2","kind":"step","turn":"t","at":5,"verb":"read","title":"Read","what":"b.rs","state":"done"},{"id":"x","kind":"step","turn":"t","at":6,"verb":"run","title":"Ran","what":"make","state":"done","exit":2},{"id":"a","kind":"ask","turn":"t","at":7,"of":"allow","title":"Run this command?","state":"answered","answer":{"choice":"allow"},"choices":[{"id":"allow","name":"Allow"}]},{"id":"e","kind":"step","turn":"t","at":8,"verb":"edit","title":"Editing","what":"a.rs","state":"doing"}]}"#,
        ]);
        let shown = |shows: Steps| {
            let opened = Opened { shows, ..Opened::default() };
            build(&c, &mut Cache::default(), &opened, 600., 0.).rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>()
        };
        let worked = shown(Steps::HideWorked);
        // Two reads that went well are one line; the thought goes; the
        // failed command, the question and the step under way stay.
        assert!(!worked.contains(&"h".to_owned()) && !worked.contains(&"r2".to_owned()), "{worked:?}");
        for id in ["u", "r1", "x", "a", "e"] {
            assert!(worked.contains(&id.to_owned()), "{id} {worked:?}");
        }
        let messages = shown(Steps::Messages);
        assert!(messages.contains(&"u".to_owned()) && messages.contains(&"a".to_owned()) && !messages.contains(&"x".to_owned()), "{messages:?}");
    }

    /// The marks in what was asked and in the names of its choices are read;
    /// a person's own words stand as they were written.
    #[test]
    fn a_question_that_was_answered_has_its_marks_read() {
        let ask = r#"{"id":"a","kind":"ask","of":"choose","state":"answered","questions":[{"id":"q1","title":"Which `parts` count?","choices":[{"id":"h","name":"The **head**"}]}],"answer":{"answers":{"q1":["h","and `mine`"]}}}"#;
        let item = Item::of(crate::chat::js::J::parse(ask).unwrap(), 1).unwrap();
        let (laid, _) = given(&item, item.j.get("answer").unwrap(), "you, here", 700.);
        assert_eq!(laid.lines.iter().map(line_text).collect::<String>(), "Which parts count?  The head, and `mine` · you, here");
    }

    #[test]
    fn a_turn_that_only_answered_has_no_line_of_its_own() {
        let turn = |ms: u32, end: &str| {
            let set = format!(
                r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0,"ms":4000,"end":"{end}"}},{{"id":"h","kind":"thought","turn":"t","at":2,"text":"Hm.","ms":{ms}}},{{"id":"x","kind":"text","turn":"t","at":3,"text":"Both are back."}}]}}"#
            );
            kinds(&build(&conversation(&[&set]), &mut Cache::default(), &Opened::default(), 600., 0.))
        };
        assert_eq!(turn(1200, "done"), ["text", "foot"]);
        assert_eq!(turn(9000, "done"), ["fold Worked for 4 s", "text", "foot"]);
        assert_eq!(turn(1200, "stopped"), ["fold Stopped after 4 s", "text", "foot"]);
    }

    #[test]
    fn steps_beyond_the_last_three_fold_while_the_turn_runs() {
        let mut steps = String::new();
        for k in 0..8 {
            steps += &format!(r#",{{"id":"s{k}","kind":"step","turn":"t","at":{},"verb":"{}","title":"Read","what":"f{k}","state":"done"}}"#, 3 + k, if k < 6 { "read" } else { "search" });
        }
        steps += r#",{"id":"run","kind":"step","turn":"t","at":20,"verb":"run","title":"Running","what":"cargo test","state":"doing"}"#;
        let line = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":2,"began":0}}{steps}]}}"#);
        let c = conversation(&[&line]);
        let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
        assert_eq!(kinds(&built), ["fold Read 5 files", "step Read f5", "step Read f6", "step Read f7", "step Running cargo test"]);
    }

    #[test]
    fn the_folded_line_of_a_turn_that_runs_changes_no_quicker_than_it_is_read() {
        let mut cache = Cache::default();
        let mut line = |steps: usize, now: f64| {
            let steps: String = (0..steps).map(|k| format!(r#",{{"id":"s{k}","kind":"step","turn":"t","at":{},"verb":"read","title":"Read","what":"f{k}","state":"done"}}"#, 3 + k)).collect();
            let c = conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":2,"began":0}}{steps}]}}"#)]);
            kinds(&build(&c, &mut cache, &Opened::default(), 600., now)).remove(0)
        };
        assert_eq!([line(8, 10_000.), line(9, 10_100.), line(12, 11_400.)], ["fold Read 5 files"; 3]);
        // Then it says the newest, and stands as long again.
        assert_eq!([line(12, 11_500.), line(13, 12_900.), line(13, 13_000.)], ["fold Read 9 files", "fold Read 9 files", "fold Read 10 files"]);
    }

    /// Codex names the place of a change by the line over it, where it was
    /// refused one: "@@ ## Özet".
    #[test]
    fn a_change_whose_place_is_named_in_words_is_read_too() {
        let (lines, more) = diff_lines("--- a/x\n+++ b/x\n@@ ## 🚀 Kurulum\n-eski\n+yeni\n@@ çiz() Özet\n satır", 12);
        assert_eq!(lines.iter().map(|line| (line.sign, line.text.as_str())).collect::<Vec<_>>(), [(-1, "−   eski"), (1, "+   yeni"), (0, "    satır")]);
        assert!(more.is_none());
    }

    #[test]
    fn no_line_of_a_change_is_left_out_whatever_it_begins_with() {
        let (lines, _) = diff_lines("--- a/q.sql\n+++ b/q.sql\n@@ -1,2 +1,2 @@\n--- DROP TABLE x;\n+++i;\n b\n--- a/a.yml\n+++ b/a.yml\n@@ -1 +0,0 @@\n----\n", 12);
        let read: Vec<_> = lines.iter().map(|line| (line.sign, line.number.as_str(), line.text.as_str())).collect();
        assert_eq!(read, [(-1, "1", "−   -- DROP TABLE x;"), (1, "1", "+   ++i;"), (0, "2", "    b"), (-1, "1", "−   ---")]);
    }

    #[test]
    fn a_diff_opens_to_twelve_lines_and_says_how_many_more() {
        let diff: String = (0..20).map(|k| format!("+line {k}\n")).collect();
        let (lines, more) = diff_lines(&format!("--- a/x\n+++ b/x\n@@ -1,0 +1,20 @@\n{diff}"), 12);
        assert_eq!(lines.len(), 12);
        assert_eq!(lines[0].number, "1");
        assert_eq!(more.as_deref(), Some("8 more lines"));
    }

    #[test]
    fn times_read_as_the_drawings_say_them() {
        assert_eq!(took(72_000.), "1 m 12 s");
        assert_eq!(took(48_000.), "48 s");
        assert_eq!(took(3_720_000.), "1 h 2 m");
    }

    #[test]
    fn a_compaction_is_a_break_with_its_sizes_and_pictures_of_an_answer_are_its_folders() {
        let c = conversation(&[r#"{"n":1,"set":[{"id":"n","kind":"note","at":1,"tone":"plain","text":"Context compacted.","of":"compact","before":152000,"after":9800}]}"#]);
        let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
        assert_eq!(built.rows.iter().map(words).collect::<Vec<_>>(), ["Conversation compacted · 152K → 9.8K tokens"]);
        let text = "![shot](shots/a.png) ![b](/w/b.JPG) ![c](../c.png) ![d](https://x/d.png) ![e](notes.txt) ![a again](./shots/a.png)";
        assert_eq!(shown_pictures(text, "/w/orbit/"), ["/w/orbit/shots/a.png", "/w/b.JPG"]);
        assert!(shown_pictures(text.split(' ').next().unwrap(), "").is_empty());
    }
}
