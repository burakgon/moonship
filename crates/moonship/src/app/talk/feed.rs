//! The stream of a chat, as rows in a column: what the person said in its
//! bubble, the agent's words, its steps folded in runs, finished turns
//! folded to one line and their last words. Built from the items, laid out
//! to the column's width, and kept until either changes.

mod agents;
pub mod changed;
mod hidden;
mod in_box;
mod output;
mod stretch;
mod turn;

pub use agents::{halts, is_agent, member, task};
pub use hidden::kind_at;
pub use in_box::{LEFT as IN_BOX, carried, chosen as chosen_of};
pub use output::{Tops, as_run, in_box, lacks, rows_of, said};
pub use stretch::{Joined, lines_near, row_of};
pub use turn::together;

use super::asking::{folders_of, of_trust};
use super::below::Below;
use super::change;
use super::chips::quoted;
use super::drawing;
use super::under::{self, Action, Under};
use crate::chat::mended;
use crate::settings::Steps;
use super::markdown::{self, ASIDE, Span};
use super::model::{Conversation, Item};
use super::parts::Parts;
use super::plan_lines::{self, Room, Strip};
use super::printed;
use super::ran::{self, Sign};
use super::several;
use super::text::{self, Ink, Laid, Line, Run};
use crate::app::{glyphs::{Size, Style}, icons::Icon, page, text_field::visible};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

mod pieces;
#[cfg(test)]
pub(super) use pieces::ROWS;
pub use pieces::{Anew, build};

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
    /// What helps a turn that failed: a button and the dots for the rest, each
    /// by what it does and its name; and what is said beside or under them.
    Ways { ways: Vec<(String, String)>, says: Vec<String>, under: bool },
    /// The agent's words.
    Text { laid: Rc<Laid> },
    /// A finished turn folded, or a run of steps: its words, open or not;
    /// in the warning tone, of a turn its plan stopped.
    Fold { label: String, open: bool, warn: bool },
    /// A step: what it did, to what, and what it came to; and a Stop of its
    /// own at its end, where the agent lets it be stopped alone. Where the
    /// agent says what it is for, that is its words (`told`), and what it did
    /// is for the one who opens or copies it. `letters` are those of `what`.
    Step { icon: Icon, ink: Ink, verb: String, told: bool, what: String, letters: Style, right: Vec<(String, Ink)>, depth: usize, opens: bool, open: bool, spins: bool, stop: bool, talks: bool },
    /// What an opened step shows: lines in a box.
    /// `out` is what a step printed, by the side of it that shows, which can
    /// be copied whole; `more` says what is left out of it there. `laid` has
    /// its words, to be chosen.
    Box { lines: Rc<[BoxLine]>, more: Option<String>, out: Option<Side>, laid: Rc<Laid> },
    /// What an edit changed; `more` brings what is not there of it.
    Change { laid: Rc<Laid>, more: Option<String> },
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
    Summary {
        files: u64,
        file: Option<String>,
        place: String,
        add: u64,
        del: u64,
        /// Whether what changed in that one stands open under it, where a press
        /// opens it there.
        open: Option<bool>,
    },
    /// One of the files it changed, by its name, and where that is where it has
    /// to be said; or the way to those that have no room there.
    Named { words: String, place: String, add: u64, del: u64, open: bool },
    /// The folder its agent made in it, of a conversation without a project: a
    /// button that turns it into one.
    Becomes { name: String },
    /// What ran in it and how that ended, in few words, a line each: a
    /// button that opens What Ran under it.
    Ran { sign: Sign, words: Vec<String>, open: bool },
    /// What Ran, opened.
    WhatRan { lines: Vec<ran::Line> },
    /// The pull requests a turn opened, and how many of them are left out.
    Pulls { lines: Vec<super::pulls::Line>, left: usize },
    /// The buttons under what a turn came to: Copy, and the actions of
    /// other parts (`under`).
    Foot { actions: Vec<Action> },
    /// An item of a kind this window does not know, by its title.
    Other { title: String },
    /// A break in the conversation, as Orca's NativeChatCompactionRow draws
    /// one: its words between two short rules, and the sizes it went
    /// between; turning while it is under way.
    Divider { label: String, sizes: String, running: bool },
    /// Where what a copy took over ends (0.52): the conversation it is of,
    /// which a press leads to; one that is gone has no `name`.
    From { before: String, name: String },
    /// The steps of the turn it is of could not be loaded.
    Unloaded,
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
    /// A film or a sound that plays there (0.54).
    Film(Rc<super::films::Film>),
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

/// What the break in a conversation says that was compacted.
pub(super) const COMPACTED: &str = "Conversation compacted";

/// Whether a note is Claude Code's word that its plan stopped the turn:
/// the one with its Go On.
pub(super) fn plan_note(item: &Item) -> bool {
    item.j.get("action").and_then(|a| a.str("id")) == Some("continue-at-reset") || super::failure::kind(item) == Some("limit")
}

/// A file sent with a message, as a chip; or a picture, as itself.
#[derive(Debug, Clone, Default)]
pub struct Chip {
    pub name: String,
    /// What it is and how large, "PDF · 2.4 MB", behind its name.
    pub about: String,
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

/// What a file sent is, by the end of its name, and how large it is, as far
/// as that was told.
fn what_it_is(name: &str, bytes: Option<f64>) -> String {
    let end = std::path::Path::new(name).extension().and_then(|end| end.to_str()).filter(|end| (1..=5).contains(&end.len()) && end.bytes().all(|b| b.is_ascii_alphanumeric()));
    let size = bytes.filter(|bytes| *bytes >= 1.).map(|bytes| crate::app::attached::bytes(bytes as u64));
    end.map(str::to_ascii_uppercase).into_iter().chain(size).collect::<Vec<_>>().join(" · ")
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

/// The parts of an item's rows that are its films and sounds, from this one on.
const FILMS: u8 = 60;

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
pub fn copied(item: &Item) -> Cow<'_, str> {
    match item.kind.as_str() {
        "step" => {
            let what = item.str("what");
            line_of(item).filter(|line| what.is_empty() || what.ends_with(line)).unwrap_or(what).into()
        }
        _ => super::visual::said(item),
    }
}

/// What the words of a row were written as: what was said, or what a sub-agent
/// came back with, which its step has as a command has what that printed.
pub fn written(item: &Item) -> &str {
    if item.kind == "step" { said(item) } else { item.str("text") }
}

/// The page of Moonship's browser that a step which ended worked with, by the
/// number its agent knows it by (0.53).
pub fn page_of(item: &Item) -> Option<u32> {
    let ended = item.kind == "step" && item.str("verb") == "run" && item.str("state") == "done";
    ended.then(|| crate::chat::ran::page_of(item.str("what"), item.str("out"))).flatten()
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

/// What a step ran or looked at, as its line says it: the first of its lines.
pub(super) fn line(item: &Item) -> &str {
    line_of(item).unwrap_or(item.str("what")).trim_end().lines().next().unwrap_or_default()
}

/// "+42" and "−7", and whether it says what came: the lines of a change, each
/// side where it is not nought, as Changes says them.
pub fn counted(add: u64, del: u64) -> Vec<(String, bool)> {
    [(add, '+', true), (del, '−', false)].into_iter().filter(|(lines, ..)| *lines > 0).map(|(lines, sign, came)| (format!("{sign}{}", of_lines(lines)), came)).collect()
}

/// So many lines, short where a lock file or written code changed: "48k".
fn of_lines(n: u64) -> String {
    match n {
        0..10_000 => n.to_string(),
        10_000..1_000_000 => format!("{}k", n / 1000),
        _ => format!("{}.{}M", n / 1_000_000, n % 1_000_000 / 100_000),
    }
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

/// How many steps are wrong still, as the end of the line they fold into.
fn of_wrong(n: usize) -> String {
    if n > 0 { format!(" · {n} failed") } else { String::new() }
}

/// How far chips reach to the right and down.
pub(super) fn reach(chips: &[Chip]) -> (f64, f64) {
    (chips.iter().map(|c| c.x + c.width).fold(0., f64::max), chips.iter().map(|c| c.y + c.height).fold(0., f64::max))
}

/// A line of a box: a command's output, what was found.
#[derive(Debug, Clone, Default)]
pub struct BoxLine {
    pub text: String,
    /// Of what a command printed, the same in its colours.
    pub look: printed::Row,
    /// Of the command itself, the same in the shell's.
    pub inks: text::Pieces,
    /// 0 of what came of a step; `RAN` what it ran, over that, and `CUT` how
    /// much of what it ran is left out.
    pub sign: i8,
    /// Where its letters begin in all that was run, printed or asked for,
    /// behind so many that set it in.
    pub at: usize,
    pub set_in: usize,
}

impl BoxLine {
    /// Its letters among those of all of that.
    pub fn own(&self) -> std::ops::Range<usize> {
        self.at..self.at + self.text.len().saturating_sub(self.set_in)
    }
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

/// How much is left out between the lines that say why a command failed and
/// the end of what it printed; that its agent kept the whole in a file; that
/// it printed nothing.
pub const BETWEEN: i8 = 4;
pub const CUT_SHORT: i8 = 5;
pub const NOTHING: i8 = 6;

/// How many lines a box shows at first of what a step ran or printed, and
/// how many more with each press.
pub const FIT: usize = 12;
pub const FIT_MORE: usize = 400;
/// The most the chat's program sends of what a step printed by itself; more
/// than that is all of it, as it was asked for.
pub const SENT: usize = 4 << 10;

/// What stands between a command and what it printed.
pub const RAN_GAP: f64 = 13.;
/// The note that the chat's folder is gone, and the button on it that has the
/// chat go on in another.
pub(super) const NO_FOLDER: &str = "no-folder";
pub(super) const CHOOSE_FOLDER: &str = "folder";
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

/// Leaves out of what stands at the end of a step's line what a narrow pane
/// has no room for: how much it did and for how long, before what it is.
fn fit(room: f64, verb: &str, right: &mut Vec<(String, Ink)>, stop: bool) {
    let over = |right: &[(String, Ink)]| {
        let (from, to) = step_room(room, verb, right, stop);
        to + 12. < from
    };
    while over(right)
        && let Some(at) = right.iter().position(|(_, ink)| *ink == Ink::Tertiary)
    {
        match right[at].0.split_once(" · ").map(|(_, time)| time.to_owned()) {
            Some(time) => right[at].0 = time,
            None => drop(right.remove(at)),
        }
    }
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

/// Lines of code as they stand in a box `room` points wide: one longer than
/// that goes on in the next, two letters in.
fn code_lines(code: &str, room: f64) -> Vec<BoxLine> {
    let (mut rows, mut from) = (vec![], 0);
    for line in code.split('\n') {
        for (k, text) in text::wrap_code(line, Style::Printed, room - 26.).into_iter().enumerate() {
            let row = BoxLine { text, at: from, set_in: if k > 0 { 2 } else { 0 }, ..BoxLine::default() };
            from = row.own().end;
            rows.push(row);
        }
        from += 1;
    }
    rows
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
pub(super) fn change_allowed(item: &Item) -> Option<&str> {
    item.j.str("diff").filter(|diff| !diff.is_empty() && !allowed(item).is_empty())
}

/// What an approval asked for as its line says it, answered: the first line
/// of a command, or a change by its file's name.
fn asked_for(item: &Item) -> String {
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
    // Of several lines the first: all of it opens with a press.
    let line = text::as_is(line);
    let mut lines = line.lines();
    let first = lines.next().unwrap_or_default().trim_end_matches('␊').trim_end();
    // What a tool is given begins with a bracket, which says nothing: the
    // tool is what was allowed.
    if matches!(first, "{" | "[" | "{}")
        && let Some(tool) = item.str("title").strip_prefix("Allow ").and_then(|title| title.strip_suffix('?'))
    {
        return text::as_is(tool);
    }
    if lines.any(|more| !more.trim().is_empty()) { format!("{first} …") } else { first.to_owned() }
}

/// What the row of a card that is over says of what it asked, opened: the
/// questions with their answers, a command whole. Of one still open its card
/// says it.
pub(super) fn settled(item: &Item) -> String {
    if item.str("state") == "open" {
        return String::new();
    }
    if is_given(item) {
        let answer = item.j.get("answer").cloned().unwrap_or_default();
        return super::find::read(&given(item, &answer, "", 1e6).0).0;
    }
    let whole = allowed(item);
    if whole.is_empty() || change_allowed(item).is_some() { asked_for(item) } else { text::as_is(whole) }
}

/// Whether a card that is over shows its questions, each with what was
/// answered.
fn is_given(item: &Item) -> bool {
    item.str("of") == "choose" && item.str("state") != "gone" && !item.j.arr("questions").is_empty()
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
    /// Why a turn failed, in a sentence, and when that was in seconds, none
    /// where nobody knows; and the agent's own words of it.
    Sentence(f64, u64),
    Words(f64),
    /// Who sent a message the person did not, against the right over it.
    By(f64),
    /// What let a step run without asking.
    Why(f64),
    /// Why a card had asked, under the line it left: its first lines, or all
    /// of it.
    Reason(f64, bool),
    /// What a message quotes, whole.
    Quotes(f64),
    /// What an edit changed: as much as is read at once, or all of it.
    Change(f64, bool),
    /// What a sub-agent came back with.
    Report(f64),
    /// What a tool was given; and the pages a search found.
    Given(f64),
    Links(f64),
}

/// The words of a note with `more` under them, quieter.
fn below(laid: &Laid, more: &str, room: f64) -> Rc<Laid> {
    let mut whole = laid.clone();
    let look = text::Look { style: Style::Entry, line: 20., ink: Ink::Secondary };
    whole.height += text::paragraph(&text::plain(more), look, room, 0., whole.height, &mut whole.lines);
    Rc::new(whole)
}

/// An item's words laid out as a row shows them, their parts seen as `parts`
/// says.
pub fn lay(item: &Item, how: Lay, parts: &Parts) -> Laid {
    match how {
        Lay::Said(most) => {
            // What it quotes has a line of its own.
            let words = item.str("text");
            let own = quoted(words).map_or(0, |(_, at)| at);
            let mut blocks = markdown::typed(words, own);
            super::keyed::drawn(&mut blocks, item);
            drawing::said(&blocks, most, parts)
        }
        Lay::Markdown(room) | Lay::Report(room) => {
            let mut blocks = super::visual::blocks(written(item), item.open());
            let super::shown::Stand { pictures: stands, films: plays } = super::shown::place(&mut blocks, item);
            super::paths::link(&mut blocks, item);
            super::pulls::numbers::link(&mut blocks, item);
            super::two_named::told(&mut blocks);
            let mut laid = drawing::laid(&blocks, room, Ink::Label, parts);
            laid.drawings.taller += super::shown::higher(&laid);
            Laid { told: super::paths::told(item), stands, plays, ..laid }
        }
        // Agents write a thought as they write an answer: it reads as one,
        // in quieter letters.
        Lay::Thought(room) => drawing::laid(&markdown::parse(item.str("text"), item.open()), room, Ink::Secondary, parts),
        Lay::Note(room) => {
            let mut lines = vec![];
            let look = text::Look { style: Style::Entry, line: 20., ink: Ink::Label };
            let words = super::pulls::news::words(item).unwrap_or_else(|| text::plain(item.str("text")));
            let mut height = text::paragraph(&words, look, room, 0., 0., &mut lines);
            // What a hook said begins in the words themselves.
            let more = item.str("more");
            let more = more.split_once('\n').filter(|(first, _)| item.str("of") == "hook" && item.str("text").ends_with(first.trim_end())).map_or(more, |(_, rest)| rest.trim());
            if !more.is_empty() {
                height += text::paragraph(&text::plain(more), text::Look { ink: Ink::Secondary, ..look }, room, 0., height, &mut lines);
            }
            let widest = lines.iter().filter_map(|line| line.runs.last()).map(|run| run.x + run.width).fold(0., f64::max);
            Laid { lines, height, widest, ..Laid::default() }
        }
        Lay::Sentence(room, told) => super::failure::lay_sentence(item, told, room),
        Lay::Words(room) => super::failure::lay_words(item, room),
        Lay::Why(room) => {
            let mut lines = vec![];
            let why = if item.str("why").is_empty() { item.str("error") } else { item.str("why") };
            let height = text::paragraph(&text::plain(why), text::THOUGHT, room, 0., 0., &mut lines);
            Laid { lines, height, widest: room, ..Laid::default() }
        }
        Lay::Reason(room, whole) => super::reason::laid(item, room, whole),
        Lay::Quotes(room) => {
            let quotes = quoted(item.str("text")).unwrap_or_default().0;
            let mut laid = Laid::default();
            for (n, quote) in quotes.iter().enumerate() {
                laid.height += if n > 0 { 10. } else { 0. };
                let Some(kind) = &quote.code else {
                    laid.height += text::paragraph(&text::plain(&quote.text), text::THOUGHT, room, 0., laid.height, &mut laid.lines);
                    continue;
                };
                // Lines of a file, of a change or of a Terminal read as they
                // do in an answer, and say which they are (0.53).
                let lines = vec![0; quote.text.split('\n').count()];
                let code = markdown::Block::Code { lang: kind.clone(), text: quote.text.clone(), lines, name: String::new(), open: false, closed: false };
                laid.height += text::paragraph(&text::plain(&quote.from), text::Look { ink: Ink::Secondary, ..text::THOUGHT }, room, 0., laid.height, &mut laid.lines) + 4.;
                let mut y = laid.height;
                text::put(&[code], room, 0., &mut y, Ink::Label, &mut laid);
                laid.height = y;
            }
            laid.widest = laid.lines.iter().filter_map(|line| Some(line.x + line.runs.last().map(|run| run.x + run.width)?)).fold(0., f64::max);
            if quotes.iter().any(|quote| quote.code.is_some()) {
                laid.widest = room;
            }
            laid
        }
        Lay::Given(room) => drawing::laid(&markdown::parse(&super::given::input(item), false), room, Ink::Label, parts),
        Lay::Links(room) => drawing::laid(&markdown::parse(&super::given::links(item), false), room, Ink::Label, parts),
        Lay::Change(room, whole) if super::given::read(item) => change::first(item.str("diff"), item.str("what").lines().next().unwrap_or_default(), room, if whole { change::MOST } else { super::given::FIRST }),
        Lay::Change(room, whole) => change::laid(item.str("diff"), item.str("what").lines().next().unwrap_or_default(), room, whole),
        Lay::By(most) => against_right(item.str("text"), text::Look { style: Style::Entry, line: 20., ink: Ink::Label }, most),
    }
}

/// What a press on a row does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Act {
    Turn(String),
    /// What followed a message that was sent into a turn: the turn, by the
    /// first of those it is shown as one with, and the message.
    Part(String, String),
    /// What changed in a file of a turn, right there or in Changes: the turn,
    /// by the first of those it is shown as one with, and which file.
    File(String, usize),
    FileThere(String, usize),
    /// All the files of a turn by name, or as many as have room in a line.
    Named(String),
    Run(String),
    /// All the lines over steps of a turn that runs.
    All(String),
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
    /// The conversation of a sub-agent, by its step, beside the chat.
    Aside(String),
    /// A long message shown whole, or folded again; a step's command.
    Whole(String),
    /// More of what a step printed.
    Out(String),
    /// What a step printed into the clipboard, all of it.
    CopyOut(String),
    /// Where its agent keeps all of that, where that is not all here.
    CopyLog(String),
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
    /// A pull request, by its address, and what is done with it.
    Pull(String, super::pulls::Does),
    /// What could not be loaded asked for again: the steps of a turn, or the
    /// messages before those held.
    Again(Option<String>),
    /// The conversation this one is a copy of comes in front.
    First,
    /// The steps of a turn that are of a kind that no chat shows, in sight
    /// there, or no more (0.54).
    Hidden(String),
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

impl Row {
    /// Whether it is what a sub-agent came back with.
    pub fn reports(&self) -> bool {
        matches!(self.lay, Some(Lay::Report(_)))
    }

    /// Whether it says why something was asked for, or was not.
    pub fn says_why(&self) -> bool {
        matches!(self.lay, Some(Lay::Why(_) | Lay::Reason(..)))
    }
}

/// What the person opened or closed: turns, runs of steps, steps,
/// thoughts, long messages, what ran; and how much of the work shows.
#[derive(Debug, Default, Clone)]
pub struct Opened {
    pub turns: HashSet<String>,
    /// Messages sent into a turn under which it stands otherwise than on top:
    /// open where that is shut, or shut where that is open; each with its turn.
    pub followed: HashMap<String, String>,
    /// Turns all of whose files are named, and the file of a turn that was
    /// pressed, by the first of those the turn is shown as one with.
    pub named: HashSet<String>,
    pub file: HashMap<String, changed::Shown>,
    pub runs: HashSet<String>,
    /// The turns all of whose lines over steps were opened with one press
    /// while they ran: a line of `runs` stands otherwise than those.
    pub all: HashSet<String>,
    pub steps: HashSet<String>,
    pub thoughts: HashSet<String>,
    pub whole: HashSet<String>,
    /// How many lines show of what a step printed, where more were asked for.
    pub out: HashMap<String, usize>,
    /// The turns under which What Ran is open.
    pub ran: HashSet<String>,
    /// How the parts of each item's text are seen, where something of it was
    /// chosen; and whether lines of code stay whole where nothing was: from
    /// which item on, the last said last.
    pub parts: HashMap<String, Parts>,
    pub code_whole: Vec<(f64, bool)>,
    /// The plans whose lines take notes or have some, by their text's id.
    pub noted: HashMap<String, Noted>,
    /// What was asked of pull requests, by their addresses; and whose line was
    /// pressed last, and when.
    pub pulls: HashMap<String, super::pulls::Doing>,
    pub pull_pressed: Option<(String, std::time::Instant)>,
    /// The turn opened last whose steps are still on their way, and those
    /// whose steps could not be loaded.
    pub coming: Option<String>,
    pub unloaded: HashSet<String>,
    /// The card that stands over the field, where a person went to it: the
    /// oldest that waits stands there else.
    pub front: Option<String>,
    /// The cards of what its Helpers ask stand among those that wait: until a
    /// person asked for them, and once they folded one, a line says so.
    pub helpers: bool,
    /// Answers in view as a newer one came: they stay whole.
    pub kept: HashSet<String>,
    /// What can be done here about a turn that failed.
    pub helps: super::failure::Helps,
    pub shows: Steps,
    /// The kinds of rows no chat shows, and the turns in which they stand all
    /// the same (0.54).
    pub hides: crate::settings::hides::Hides,
    pub revealed: HashSet<String>,
    /// Words of turns that show, though only the last answers do: what a find
    /// or a press led to.
    pub read: HashSet<String>,
    /// The conversation this one is a copy of, as it is called now.
    pub origin: Option<super::kin::Origin>,
    /// No line stands over a turn: what holds the conversation says how long
    /// that took.
    pub plain: bool,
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

    /// Whether lines of code of an item stay whole where nothing was chosen.
    fn whole_code(&self, item: &Item) -> bool {
        self.code_whole.iter().rev().find(|(from, _)| item.at > *from).is_some_and(|(_, whole)| *whole)
    }

    /// How the parts of an item are seen.
    pub(super) fn parts_of(&self, item: &Item) -> &Parts {
        static NONE: std::sync::LazyLock<[Parts; 2]> = std::sync::LazyLock::new(|| [false, true].map(|whole| Parts { whole, ..Parts::default() }));
        self.parts.get(&item.id).unwrap_or_else(|| &NONE[usize::from(self.whole_code(item))])
    }

    /// The same, to be chosen otherwise.
    pub fn parts_mut(&mut self, item: &Item) -> &mut Parts {
        let whole = self.whole_code(item);
        self.parts.entry(item.id.clone()).or_insert_with(|| Parts { whole, ..Parts::default() })
    }

    /// Whether what followed `message` stands open, of a turn that itself is
    /// `opened` or not.
    fn opens(&self, opened: bool, message: &str) -> bool {
        opened != self.followed.contains_key(message)
    }

    /// Whether anything stands otherwise than it does by itself.
    pub fn any(&self) -> bool {
        [&self.turns, &self.runs, &self.all, &self.steps, &self.thoughts, &self.whole].iter().any(|set| !set.is_empty()) || !self.followed.is_empty() || self.parts.values().any(Parts::any)
    }

    pub fn toggle(&mut self, act: &Act) -> bool {
        let (set, id) = match act {
            Act::Part(turn, message) => {
                if self.followed.remove(message).is_none() {
                    self.followed.insert(message.clone(), turn.clone());
                }
                self.rev += 1;
                return true;
            }
            Act::Turn(id) => (&mut self.turns, id),
            Act::Run(id) => (&mut self.runs, id),
            Act::All(id) => (&mut self.all, id),
            Act::Step(id) => (&mut self.steps, id),
            Act::Thought(id) => (&mut self.thoughts, id),
            Act::Whole(id) => (&mut self.whole, id),
            Act::Ran(id) => (&mut self.ran, id),
            Act::Named(id) => (&mut self.named, id),
            _ => return false,
        };
        if !set.remove(id) {
            set.insert(id.clone());
        }
        self.rev += 1;
        true
    }
}

/// An item laid out, with its change, and the width, the text's size and how
/// much of it that was laid out for.
type Kept = (u64, (i64, Size, bool), Rc<Laid>);

/// Items laid out, kept by id until they change or the column does.
#[derive(Debug, Default)]
pub struct Cache {
    /// By item and part; or only how high it is, far from the view.
    laid: HashMap<(String, u8), Kept>,
    /// The boxes under steps, by the same.
    boxes: HashMap<(String, u8), output::Kept>,
    /// Plans with room under their lines, by their text's id, and what each
    /// was made of.
    noted: HashMap<String, Spread>,
    /// The words of the folded lines of the turn that runs, and since when
    /// each stands there.
    calm: HashMap<String, (String, f64)>,
    /// Where those begin that its agent began last, in each stretch of steps
    /// of that turn, and the last that was there then.
    latest: HashMap<String, (String, String)>,
    /// Whether pictures sent can be read here, to be shown as themselves.
    pub thumbs: bool,
    /// The answers that are being written, as far as they are finished, and
    /// how far they are shown.
    growing: super::growing::Growing,
    pub pace: super::pace::Pace,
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
        let (w, parts) = (laid_for(how), opened.parts_of(item));
        if let Some((rev, at, laid)) = self.laid.get(&key)
            && *rev == item.rev
            && *at == w
            && laid.drawings.stands(parts)
        {
            return laid.clone();
        }
        let shown = self.pace.shown(&item.id, item.str("text"));
        let laid = Rc::new(match how {
            Lay::Markdown(room) if item.open() && !super::paths::named(item) && (super::visual::among(shown) || super::shown::among(item)) => {
                let mut blocks = super::visual::blocks(shown, true);
                super::shown::place(&mut blocks, item);
                drawing::laid(&blocks, room, Ink::Label, parts)
            }
            Lay::Markdown(room) if item.open() && !super::paths::named(item) => self.growing.laid(&key, shown, room, Ink::Label, parts),
            Lay::Thought(room) if item.open() => self.growing.laid(&key, shown, room, Ink::Secondary, parts),
            _ => {
                self.growing.done(&key);
                lay(item, how, parts)
            }
        });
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

    /// A picture of the web came, or is asked for: what shows such a one is
    /// laid out again.
    pub fn web_came(&mut self) {
        let shows = |laid: &Laid| laid.shown.iter().any(|one| one.web.is_some());
        self.laid.retain(|_, (_, _, laid)| !shows(laid));
        self.noted.retain(|_, spread| !shows(&spread.alone));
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
        let change = laid.change.as_ref().map(|change| Box::new(change.far()));
        *laid = Rc::new(Laid { height: laid.height, widest: laid.widest, stub: true, drawings: laid.drawings.far(), change, stands: laid.stands.clone(), plays: laid.plays.clone(), ..Laid::default() });
        Some(laid.clone())
    }

    /// Forgets what no row uses now.
    fn keep(&mut self, used: &HashSet<(String, u8)>) {
        if self.laid.len() > used.len() * 2 + 64 {
            self.laid.retain(|key, _| used.contains(key));
        }
        self.noted.retain(|id, _| used.contains(&(id.clone(), 0)));
        self.growing.keep(used);
        self.boxes.retain(|key, _| used.contains(key));
    }
}

fn laid_for(how: Lay) -> (i64, Size, bool) {
    let (Lay::Said(w) | Lay::Markdown(w) | Lay::Thought(w) | Lay::Note(w) | Lay::Sentence(w, _) | Lay::Words(w) | Lay::By(w) | Lay::Why(w) | Lay::Reason(w, _) | Lay::Quotes(w) | Lay::Change(w, _) | Lay::Report(w) | Lay::Given(w) | Lay::Links(w)) = how;
    ((w * 4.).round() as i64, Size::now(), matches!(how, Lay::Change(_, true) | Lay::Reason(_, true)))
}

/// The words a row holds, laid out, to be put in place of others.
pub fn laid_slot(body: &mut Body) -> Option<&mut Rc<Laid>> {
    match body {
        Body::Bubble { laid, .. } | Body::Text { laid } | Body::Thought { laid } | Body::Note { laid, .. } | Body::Given { laid, .. } | Body::Change { laid, .. } => Some(laid),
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
    /// Whether something in them says for how long it has gone on, also after
    /// the turn that began it.
    pub ticks: bool,
    /// The room between what is said of how the folder came to be and the
    /// rest of a short conversation (`arriving`), a part of the height.
    pub gap: f64,
    /// The last line under which another conversation began, by its item, and
    /// the room left under what followed it (`anew`), a part of the height.
    pub begun: Option<String>,
    pub foot: f64,
    pieces: pieces::Pieces,
    /// Where the line over what is new stands, and how far it moved what is
    /// under it (`left_off`).
    pub line: Option<(usize, f64)>,
    /// The rows whose words may be laid out, as those near the view are, and
    /// those built since it was looked at: the words of the rest are let go.
    pub near: std::ops::Range<usize>,
    pub fresh: std::ops::Range<usize>,
    /// The sub-agents each line over several of them stands for, by the first.
    pub groups: HashMap<String, Vec<String>>,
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
    /// The step the card over the field asks for, and those that wait for one
    /// behind it.
    asked: Option<String>,
    waits: HashSet<&'a str>,
    /// The sub-agents an open card asks for.
    asking: HashSet<&'a str>,
    /// Whether what is laid out next is one of several sub-agents that have a
    /// line over them.
    grouped: bool,
    /// The lines over steps of the turn that is laid out are open.
    all: bool,
    /// The steps that failed and were not put right since, of the turn that is
    /// laid out.
    wrong: HashSet<&'a str>,
    /// The agent's newest words: never folded for being long.
    newest: Option<&'a str>,
    /// The lines under which another conversation began, once one is drawn.
    lines: std::cell::OnceCell<Vec<&'a str>>,
    going: Vec<pieces::Going>,
    /// See `Built`.
    groups: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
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
            // Several sent one after the other are one group.
            (Bubble, By | Bubble | Files) => 5.,
            (Below, By | Bubble | Files) => 8.,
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

    /// Why a turn failed: the sentence with its sign, the agent's own words
    /// small under it, and what helps.
    fn failed(&mut self, item: &Item, kind: &str, x: f64, width: f64) {
        use super::failure;
        let plan = kind == "limit";
        let room = width - 24.;
        let how = Lay::Sentence(room, super::failure::told(item, self.c));
        let laid = self.laid(item, 0, how);
        // Once a turn or a message came after it, it is a record.
        let last = self.c.items.iter().rev().take_while(|other| other.id != item.id).all(|other| !matches!(other.kind.as_str(), "user" | "turn"));
        let tone = if plan { "plain" } else if last { failure::tone(kind) } else { "past" };
        self.push(item, 0, Kind::Note, laid.height.max(20.) + 8., x, width, Body::Note { laid, tone: tone.to_owned(), actions: Vec::new() }, None);
        self.laid_by(how);
        if !item.str("more").trim().is_empty() {
            let left = if plan { 0. } else { 24. };
            let laid = self.laid(item, 1, Lay::Words(room));
            let whole = self.opened.whole.contains(&item.id);
            let short = failure::shortened(&laid);
            let long = short.is_some();
            let shown = short.filter(|_| !whole).map_or(laid, Rc::new);
            self.push(item, 1, Kind::Below, shown.height + 4., x + left, room, Body::Note { laid: shown, tone: "plain".to_owned(), actions: Vec::new() }, None);
            if long {
                let label = if whole { "Show Less" } else { "Show All" }.to_owned();
                self.push(item, 7, Kind::Below, 28., x + left, room, Body::Fold { label, open: whole, warn: false }, Some(Act::Whole(item.id.clone())));
            }
        }
        let ways = failure::ways(item, self.c, &self.opened.helps);
        if let Some((row, high)) = failure::row(&ways, self.opened.helps.says(&item.id), width) {
            self.push(item, 8, Kind::Below, high, x, width, row, None);
        }
        self.last = Some(Kind::Note);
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

    /// The films and sounds of an item, each under the other from `left` on, but
    /// for those that stand somewhere already; what a person sent, against the
    /// right.
    fn films(&mut self, item: &Item, (left, room): (f64, f64), sent: bool, leaves: &[usize]) {
        for film in super::films::of(item).into_iter().filter(|film| !leaves.contains(&film.n)) {
            let (wide, high) = film.size(room);
            let (kind, x) = if sent { (Kind::Files, left + room - wide) } else { (Kind::Pictures, left) };
            if sent && self.rows.last().is_some_and(|row| row.id == item.id) {
                self.y -= self.space(kind) - CHIP_GAP;
            }
            self.push(item, FILMS + film.n.min(38) as u8, kind, high, x, wide, Body::Film(Rc::new(film)), None);
        }
    }

    /// Says how the last row's words are laid out.
    fn laid_by(&mut self, how: Lay) {
        if let Some(row) = self.rows.last_mut() {
            row.lay = Some(how);
        }
    }

    /// An answer that What Ran tells, in the words of its card's own line: of
    /// one not held here, or with a standing yes, as the turn tells it.
    fn answer_of(&self, told: &crate::chat::js::J) -> ran::Answer {
        let what = told.str("what").unwrap_or_default();
        let said = told.str("said").unwrap_or_default();
        let held = told.str("ask").and_then(|id| self.c.get(id)).filter(|item| item.kind == "ask");
        let why = held.map(super::reason::of).unwrap_or_default();
        let card = held.filter(|_| said != "always");
        let line = text::as_is(what).lines().next().unwrap_or_default().to_owned();
        if let Some(card) = card {
            let answer = self.answered(card);
            // A card may name in its question alone what it is about.
            return if answer.code.is_empty() { ran::Answer { code: line, ..answer } } else { answer };
        }
        let by = self.signed(told.str("by").unwrap_or_default());
        match said {
            "always" => ran::Answer { said: super::standing::given(&line), code: String::new(), by, yes: true, why },
            "yes" => ran::Answer { said: "Allowed".into(), code: line, by, yes: true, why },
            "no" => ran::Answer { said: "Not allowed:".into(), code: line, by, yes: false, why },
            _ => ran::Answer { said: "Answered".into(), code: line, by, yes: false, why },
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
        } else if let Some(said) = super::server_asks::said(item, yes) {
            said
        } else {
            match named.as_ref().and_then(|c| c.str("name")) {
                Some(name) if yes && name.starts_with("Allow") && !name.contains(' ') => "Allowed".into(),
                Some(name) if !yes && name.starts_with("Don’t Allow") => if item.str("code").is_empty() { "Not allowed" } else { "Not allowed:" }.into(),
                Some(name) if !yes && !item.str("code").is_empty() => format!("{name}:"),
                Some(name) if yes => super::standing::given(name),
                Some(name) => name.to_owned(),
                None => "Answered".into(),
            }
        };
        // Whose it was, where a sub-agent asked.
        let whose = item.inside.as_ref().and_then(|step| self.c.get(step)).filter(|step| is_agent(step)).map(|step| text::as_is(step.str("what"))).filter(|whose| !whose.is_empty());
        let by = [whose, Some(self.signed(answer.str("by").unwrap_or_default())).filter(|by| !by.is_empty())].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        ran::Answer { said, code: asked_for(item), by, yes, why: super::reason::of(item) }
    }

    /// The items of a turn that runs, or of one opened: what was said and asked
    /// in it, each as it is, and what was done between in stretches.
    fn run_of(&mut self, inside: &[&'a Item], live: bool) {
        let opened = self.opened;
        let hides = opened.shows == Steps::HideWorked;
        // Of a turn at work the line that says what it does is enough, with
        // what asks for a hand, where only the last answers show.
        if opened.shows == Steps::Answers && live {
            let stays = |i: &Item| match i.kind.as_str() {
                _ if refused(i) => true,
                _ if i.inside.is_some() => false,
                "user" | "note" => true,
                "ask" => decided(i),
                "text" => opened.read.contains(&i.id) || opened.waits(&i.id),
                "step" => opened.steps.contains(&i.id),
                "thought" => i.open() || opened.thoughts.contains(&i.id),
                _ => false,
            };
            for item in inside.iter().copied().filter(|i| stays(i)).collect::<Vec<&'a Item>>() {
                self.item(item, 0);
            }
            return;
        }
        // Only what was said: no step, no thought, no plan; but a step the
        // person opened, from the strip of what goes on by itself, and what a
        // find leads to.
        if opened.shows.said_only() {
            let known = |i: &Item| if i.kind == "step" { opened.steps.contains(&i.id) } else { i.kind == "thought" && opened.thoughts.contains(&i.id) };
            let shown = inside.iter().copied().filter(|i| refused(i) || i.inside.is_none() && (!is_step(i) && i.kind != "plan" || known(i)));
            for item in shown.collect::<Vec<&'a Item>>() {
                self.item(item, 0);
            }
            return;
        }
        let drawn = |item: &&'a Item| match item.kind.as_str() {
            // What was not allowed was the person's, whoever asked for it.
            _ if item.inside.is_some() => refused(item),
            // While it runs, its list is over the field.
            "plan" => !live,
            // A finished thought of under five seconds is no line of its own
            // while it runs, nor later where it has no words; the live one
            // is. Thoughts that ended are of what went well.
            "thought" if !item.open() && !opened.thoughts.contains(&item.id) => !hides && !(brief(item) && (live || silent(item))),
            // Those have no row here.
            "text" => !silent(item),
            "ask" => item.str("state") != "open",
            "user" => item.str("state") != "waiting",
            _ => true,
        };
        let (inside, hidden) = self.without_hidden(inside);
        let own = self.under_its_line(inside.iter().copied().filter(drawn));
        let last = own.iter().rposition(|item| item.inside.is_none()).map_or(0, |k| k + 1);
        let goes_on: Vec<bool> = own.iter().map(|item| self.goes_on(item)).collect();
        let stretches = (0..own.len()).filter(|&k| goes_on[k] && (k == 0 || !goes_on[k - 1])).count();
        let mut k = 0;
        while k < own.len() {
            let end = k + goes_on[k..].iter().take_while(|goes_on| **goes_on).count();
            if end > k {
                self.stretch(&own[k..end], live && end == last, !live && stretches == 1);
                k = end;
                continue;
            }
            let end = k + own[k..].iter().take_while(|item| is_agent(item)).count();
            if end > k {
                self.each(&own[k..end]);
                k = end;
                continue;
            }
            self.item(own[k], 0);
            k += 1;
        }
        self.say_hidden(&hidden);
    }

    /// The rows of a turn in their order, but what the person did not allow a
    /// sub-agent stands under what that is a line of, whose other steps are
    /// inside it, and parts no steps or sub-agents that stand together.
    fn under_its_line(&self, rows: impl Iterator<Item = &'a Item>) -> Vec<&'a Item> {
        let mut own: Vec<&'a Item> = Vec::new();
        let mut theirs: Vec<&'a Item> = Vec::new();
        for item in rows {
            if item.inside.is_some() {
                theirs.push(item);
                continue;
            }
            let together = |was: &&'a Item| is_agent(was) && is_agent(item) || self.goes_on(was) && self.goes_on(item);
            if !own.last().is_some_and(together) {
                own.append(&mut theirs);
            }
            own.push(item);
        }
        own.append(&mut theirs);
        own
    }

    fn item_rows(&mut self, item: &'a Item, depth: usize) {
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
                    self.push(item, 0, Kind::Step, 28., indent, width - indent, Body::Step { icon: Icon::PullRequest, ink: Ink::Accent, verb, told: false, what: String::new(), letters: Style::Entry, right: Vec::new(), depth, opens: false, open: false, spins: false, stop: false, talks: false }, None);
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
                    // What plays has a row of its own, under these.
                    let plays = |f: &crate::chat::js::J| item.j.arr("media").iter().any(|film| film.str("file").is_some() && film.str("file") == f.str("path"));
                    for f in files.iter().filter(|f| !readable(f) && !is_told(f) && !plays(f)) {
                        let name = f.str("name").unwrap_or("file").to_owned();
                        let about = what_it_is(&name, f.num("bytes"));
                        let behind = if about.is_empty() { 0. } else { 8. + text::wide(Style::Entry, &about) };
                        let full = 11. + 15. + 8. + text::wide(Style::Entry, &name) + 12.;
                        // Its name first, where there is no room for both.
                        let (about, w) = if full + behind <= room { (about, full + behind) } else { (String::new(), full.min(room)) };
                        if x > 0. && x + w > room {
                            (x, y) = (0., y + CHIP + CHIP_GAP);
                        }
                        let picture = f.str("type").is_some_and(|t| t.starts_with("image/"));
                        chips.push(Chip { name, about, picture, path: f.str("path").unwrap_or_default().to_owned(), x, y, width: w, height: CHIP, ..Chip::default() });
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
                    if !chips.is_empty() {
                        self.push(item, 2, Kind::Files, high, width - widest, widest, Body::Files { chips }, None);
                    }
                    self.films(item, (width - room, room), true, &[]);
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
                // What a scheduled task says is known: its first lines stand
                // for it (0.53).
                let (most_high, folded) = if item.j.get("task").is_some() { (CARD_LONG, CARD_FOLDED) } else { (LONG_SAID, FOLDED_SAID) };
                let long = laid.folds(most_high, folded);
                let whole = self.opened.whole.contains(&item.id);
                let high = if long && !whole { folded } else { laid.height };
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
                // A plan that was answered is told by its first lines, as a
                // message of one's own is (0.53).
                let (most_high, folded) = if item.j.flag("plan") { (LONG_SAID, FOLDED_SAID) } else { (LONG_TEXT, FOLDED_TEXT) };
                let long = depth == 0 && !item.open() && laid.folds(most_high, folded) && self.newest != Some(item.id.as_str()) && !self.opened.waits(&item.id) && !self.opened.kept.contains(&item.id);
                let whole = self.opened.whole.contains(&item.id);
                let height = if long && !whole { folded } else { laid.height };
                let (there, plays) = (laid.stands.clone(), laid.plays.clone());
                self.push(item, 0, Kind::Text, height, indent, room, Body::Text { laid }, None);
                self.laid_by(Lay::Markdown(room));
                if long {
                    let label = if whole { "Show Less" } else { "Show All" }.to_owned();
                    self.push(item, 7, Kind::Fold, 28., indent, room, Body::Fold { label, open: whole, warn: false }, Some(Act::Whole(item.id.clone())));
                }
                // The pictures an answer names, as its chat tells them, from
                // wherever it is (0.31): as a step's are. Not those that
                // stand in it.
                let mut named = pictures(item);
                named.retain(|picture| !there.contains(&picture.n));
                if !named.is_empty() && !item.open() {
                    let chips = tiles(&named, room, None);
                    let (wide, high) = reach(&chips);
                    self.y += 4.;
                    self.push(item, 9, Kind::Pictures, high, indent, wide, Body::Files { chips }, None);
                } else if self.cache.thumbs && !item.open() && item.j.get("pictures").is_none() {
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
                if !item.open() {
                    self.films(item, (indent, room), false, &plays);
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
                    Body::Step { icon: Icon::Thought, ink: Ink::Tertiary, verb: "Thought".to_owned(), told: false, what: String::new(), letters: Style::Entry, right, depth, opens: true, open, spins: false, stop: false, talks: false }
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
            // A step an approval still asks for is the card itself; a sub-agent
            // that asks stays in sight, and says so.
            "step" if self.asked.as_deref() == Some(item.id.as_str()) && !is_agent(item) => {}
            "step" => self.step(item, depth, indent),
            "ask" => {
                if item.str("state") == "open" {
                    return;
                }
                if super::secret::is(item) {
                    let (said, yes) = super::secret::stays(item);
                    let by = item.j.get("answer").and_then(|answer| answer.str("by")).map_or_else(String::new, |by| self.signed(by));
                    self.push(item, 0, Kind::Step, 28., indent, width - indent, Body::Answered { said, code: String::new(), by, yes }, None);
                    return;
                }
                if is_given(item) {
                    let answer = item.j.get("answer").cloned().unwrap_or_default();
                    let by = self.signed(answer.str("by").unwrap_or_default());
                    let (laid, tops) = given(item, &answer, &by, width - indent - GIVEN_LEFT);
                    self.push(item, 0, Kind::Step, laid.height + 8., indent, width - indent, Body::Given { laid: Rc::new(laid), tops }, None);
                    return;
                }
                // The line may cut what was allowed, and what is under it why
                // that was asked for; a press shows both whole.
                let whole = allowed(item);
                let ran::Answer { said, code, by, yes, why } = self.answered(item);
                let under = width - indent - super::reason::LEFT;
                let opens = !whole.is_empty() || super::reason::begins(&why, text::THOUGHT.style, under).is_some();
                let open = opens && self.opened.steps.contains(&item.id);
                let act = opens.then(|| Act::Step(item.id.clone()));
                self.push(item, 0, Kind::Step, 28., indent, width - indent, Body::Answered { said, code, by, yes }, act);
                if !why.is_empty() {
                    let how = Lay::Reason(under, open);
                    let laid = self.laid(item, 9, how);
                    self.push(item, 9, Kind::Box, laid.height + 6., indent + super::reason::LEFT, under, Body::Thought { laid }, None);
                    self.laid_by(how);
                }
                if open && change_allowed(item).is_some() {
                    self.change(item, indent);
                } else if open && !whole.is_empty() {
                    let room = width - indent - 25.;
                    let lines: Rc<[BoxLine]> = code_lines(&text::as_is(whole), room).into();
                    let height = 20. + lines.len() as f64 * printed::row();
                    self.y += 5.;
                    let laid = Rc::new(in_box::words_of(&lines, &Tops::of(&lines, false, None), 0));
                    self.push(item, 1, Kind::Box, height, indent + 25., room, Body::Box { lines, more: None, out: None, laid }, None);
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
                let line = Body::Step { icon: Icon::Check, ink: Ink::Tertiary, verb: "To-dos".to_owned(), told: false, what: String::new(), letters: Style::Entry, right, depth, opens: true, open, spins: false, stop: false, talks: false };
                self.push(item, 0, Kind::Step, 28., indent, width - indent, line, Some(Act::Step(item.id.clone())));
                for (n, (text, state)) in steps.into_iter().enumerate().filter(|_| open) {
                    self.push(item, (n + 1).min(250) as u8, Kind::Step, 26., indent + 25., width - indent - 25., Body::Plan { text, state }, None);
                }
            }
            // Another conversation begins (0.51), or, with nothing said over
            // it, just the one there is.
            "note" if depth == 0 && crate::chat::begins(&item.j) => {
                if self.lines.get_or_init(|| super::anew::lines(self.c)).contains(&item.id.as_str()) {
                    let (kind, line) = super::anew::line(item);
                    self.push(item, 0, kind, DIVIDER, 0., width, line, None);
                }
            }
            // What stands over it was said in another conversation (0.52).
            "note" if depth == 0 && super::kin::begins(self.c, item) => {
                let body = super::kin::line(self.c, item, self.opened.origin.as_ref());
                let (x, wide, high) = super::kin::place(width, &body);
                let act = matches!(&body, Body::From { name, .. } if !name.is_empty()).then_some(Act::First);
                self.push(item, 0, Kind::Divider, high, x, wide, body, act);
            }
            // A compaction (0.29): a break, with the sizes it went between.
            "note" if item.str("of") == "compact" && depth == 0 => {
                let n = |k: &str| item.j.num(k).filter(|n| n.is_finite() && *n > 0.);
                let sizes = match (n("before"), n("after")) {
                    (Some(from), Some(to)) => format!("{} → {} tokens", tokens(from), tokens(to)),
                    _ => String::new(),
                };
                self.push(item, 0, Kind::Divider, DIVIDER, 0., width, Body::Divider { label: COMPACTED.into(), sizes, running: false }, None);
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
            "note" if let Some(kind) = super::failure::kind(item) => self.failed(item, kind, indent, width - indent),
            "note" => {
                let room = width - indent - 24.;
                let mut laid = self.laid(item, 0, Lay::Note(room));
                let from = super::asking::where_again(self.c, item);
                if let Some(from) = &from {
                    laid = below(&laid, from, room);
                }
                // Its buttons, or the one of a note that has one.
                let button = |a: &crate::chat::js::J| Some((a.str("id")?.to_owned(), a.str("name")?.to_owned()));
                let mut actions: Vec<(String, String)> = item.j.arr("actions").iter().filter_map(button).take(3).collect();
                if actions.is_empty() {
                    actions.extend(item.j.get("action").and_then(button));
                }
                // Where its folder is gone it goes on in another one: in its
                // Terminal it does that itself.
                if item.id == NO_FOLDER && !actions.is_empty() && !self.c.state.flag("follows") {
                    actions.push((CHOOSE_FOLDER.to_owned(), "Choose Folder…".to_owned()));
                }
                // Going on at the reset is the line over the field's: the
                // note stays a record of when the plan ran out.
                actions.retain(|(id, _)| id != "continue-at-reset");
                // What helps where the checks of a pull request failed.
                let (step, why) = super::pulls::news::step(item, &self.c.state, &self.opened.pulls);
                actions.extend(step);
                if let Some(why) = &why {
                    laid = below(&laid, why, room);
                }
                let height = laid.height.max(20.) + 8. + if actions.is_empty() { 0. } else { 40. };
                let act = actions.first().map(|(id, _)| Act::Note(item.id.clone(), id.clone()));
                // Once the plan is back, a record in the quiet ink: a plan
                // that ran out was no failure to warn of.
                let tone = if plan_note(item) { "plain" } else { super::pulls::news::tone(item).unwrap_or_else(|| super::asleep::tone(item)) };
                self.push(item, 0, Kind::Note, height, indent, width - indent, Body::Note { laid, tone: tone.to_owned(), actions }, act);
                if from.is_none() && why.is_none() {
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

    /// What an edit changed, under its line: all of it, as long as that is
    /// read at once.
    fn change(&mut self, item: &Item, indent: f64) {
        let room = self.width - indent - 25.;
        let whole = self.opened.whole.contains(&item.id);
        let how = Lay::Change(room, whole);
        let laid = self.laid(item, 1, how);
        let (more, act) = change::rest(item, &laid, whole).unzip();
        let height = laid.height + if more.is_some() { change::REST } else { 0. };
        self.y += 5.;
        self.push(item, 1, Kind::Box, height, indent + 25., room, Body::Change { laid, more }, act);
        self.laid_by(how);
        self.y += 7.;
    }

    /// What a tool was given, and the pages a search found, over what came of
    /// it.
    fn given(&mut self, item: &Item, indent: f64) {
        let room = self.width - indent - 25.;
        let input = item.j.get("input").is_some_and(|input| !matches!(input, crate::chat::js::J::Bool(_)));
        for (part, how) in [input.then_some((10, Lay::Given(room))), (!item.j.arr("links").is_empty()).then_some((11, Lay::Links(room)))].into_iter().flatten() {
            let laid = self.laid(item, part, how);
            self.y += 2.;
            self.push(item, part, Kind::Box, laid.height + 8., indent + 25., room, Body::Thought { laid }, None);
            self.laid_by(how);
        }
    }

    fn step(&mut self, item: &'a Item, depth: usize, indent: f64) {
        let width = self.width;
        let j = &item.j;
        let verb = item.str("verb");
        let state = item.str("state");
        let spins = state == "doing";
        let alone = !std::mem::take(&mut self.grouped);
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
        // One that was put right since says how it ended, and no more.
        let ink = if mended::bad(j) && !self.put_right(item) { Ink::Red } else { Ink::Tertiary };
        let agent = is_agent(item).then(|| self.of_agent(item, alone));
        let (icon, ink) = agent.as_ref().map_or((icon, ink), |(icon, ink, ..)| (*icon, *ink));
        // What waits for an answer goes on with nothing: a press shows its card.
        let waits = self.waits.contains(item.id.as_str());
        let (icon, ink, spins) = if waits { (Icon::Question, Ink::Amber, false) } else { (icon, ink, spins) };
        let mut right = vec![];
        if let (Some(add), del) = (j.num("add"), j.num("del")) {
            if add > 0. || del.is_none_or(|d| d == 0.) {
                right.push((format!("+{}", of_lines(add.max(0.) as u64)), Ink::Green));
            }
            if let Some(del) = del.filter(|d| *d > 0.) {
                right.push((format!("−{}", of_lines(del as u64)), Ink::Red));
            }
        }
        let mut kids = self.children.get(item.id.as_str()).cloned().unwrap_or_default();
        // The members of a workflow stand by their phases.
        if agents::phases(item).is_some() {
            kids.retain(|kid| !is_agent(kid));
        }
        match state {
            "doing" if waits => right.push(("waits for you".to_owned(), Ink::Amber)),
            "doing" => right.extend(super::now::time(self.c.since(item, self.now), self.now).map(|time| (time, Ink::Tertiary))),
            // Its name may say so already.
            "failed" if j.num("exit").is_none() && !item.str("title").starts_with("Tried to ") => right.push(("failed".into(), ink)),
            "stopped" => right.push(("stopped".into(), Ink::Tertiary)),
            // Nobody said no: Claude Code could not check what it deletes.
            "refused" if item.str("by") == "settings" => right.push(("refused · could not be checked".into(), Ink::Tertiary)),
            // Its automatic mode did, and why stands in the step.
            "refused" if item.str("by") == "auto" => right.push(("refused by auto mode".into(), Ink::Tertiary)),
            "refused" => right.push(("not allowed".into(), Ink::Tertiary)),
            _ => {}
        }
        if let Some(exit) = j.num("exit").filter(|e| *e != 0.) {
            right.push((format!("exit {exit}"), ink));
        } else if verb == "agent" {
            // How much it did, and for how long: so far, while it works.
            let told = j.get("agent").and_then(|agent| agent.num("uses")).map_or(0, |uses| uses.max(0.) as usize);
            let steps = Some(kids.iter().filter(|k| k.kind == "step").count().max(told)).filter(|n| *n > 0).map(of_steps);
            let time = if spins { right.pop().map(|(said, _)| said) } else { j.num("ms").filter(|ms| *ms >= 1000.).map(took) };
            let said: Vec<String> = steps.into_iter().chain(time).collect();
            if !said.is_empty() {
                right.insert(0, (said.join(" · "), Ink::Tertiary));
            }
            if self.asks_for(item) {
                right.insert(0, ("asks you".into(), Ink::Amber));
            }
        } else if !spins && verb == "run" && let Some(ms) = j.num("ms").filter(|ms| *ms >= 1000.) {
            right.push((took(ms), Ink::Tertiary));
        } else if !spins && verb == "search" && !item.str("out").is_empty() {
            right.push((found(item.str("out")), Ink::Tertiary));
        }
        let has = |k: &str| !item.str(k).is_empty();
        let about = about(item);
        let mut verb_text = about.or(item.j.str("title")).unwrap_or("Step").to_owned();
        // One that goes on by itself may be stopped alone, where the agent
        // says it can be.
        let stop = spins && j.flag("stop");
        // Its line in the agent's own words is cut itself.
        if let Some((_, _, task, _)) = &agent {
            // What it was given is cut where there is no room for all of it.
            fit(width - indent, &page::cut(Style::Tab, task, 120, 1.), &mut right, stop);
            let (_, to) = step_room(width - indent, "", &right, stop);
            verb_text = page::cut(Style::Tab, task, (to - TOLD).max(24.) as i32, 1.);
        } else if about.is_none() {
            fit(width - indent, &verb_text, &mut right, stop);
        }
        // A command's line leaves out the `cd` into the chat's own folder,
        // names another repository by the way there, and has no room for
        // all: opened, the command stands whole over its output.
        let whole = copied(item);
        let whole = whole.trim_end();
        let what = line(item).to_owned();
        let (from, to) = step_room(width - indent, &verb_text, &right, stop);
        let across = || if what.is_ascii() { what.len() as f64 * text::wide(Style::Mono, "0") } else { text::wide(Style::Mono, &what) };
        let cut = verb == "run" && (about.is_some() || what != whole || across() > to - from);
        // What it does now, where a few words of it can be read.
        let what = agent.map_or(what, |(.., says)| if to - from < 48. { String::new() } else { says });
        let opens = has("diff") || has("out") || has("why") || cut || !kids.is_empty() || output::silent(item) || agents::phases(item).is_some() || super::given::has(item);
        // A sub-agent's report stands among what it did, where that is told.
        let prints = !output::said(item).trim().is_empty() && !kids.iter().any(|kid| kid.kind == "text");
        // A new workspace's setup shows what it says while it runs and
        // once it failed, as a Terminal would; a press closes it.
        // All it said and did can be opened as a conversation of its own.
        let page = page_of(item).is_some();
        let talks = page || verb == "agent" && j.get("agent").is_some_and(|agent| agent.flag("opens"));
        let shown = is_setup(&item.id) && matches!(state, "doing" | "failed");
        let open = opens && self.opened.steps.contains(&item.id) != shown;
        self.push(
            item,
            0,
            Kind::Step,
            28.,
            indent,
            width - indent,
            Body::Step { icon, ink, verb: verb_text, told: about.is_some() && verb != "agent", what, letters: letters(verb), right, depth, opens, open, spins, stop, talks },
            if opens || waits { Some(Act::Step(item.id.clone())) } else { talks.then(|| Act::Aside(item.id.clone())) },
        );
        // A command that runs writes as it runs: its last lines are under
        // it, until it ends or is opened.
        if spins && verb == "run" && !open && prints {
            let lines = self.last_printed(item, width - indent - 51.);
            let height = 20. + lines.len() as f64 * printed::row();
            self.y += 4.;
            // It is a button, which opens all of it.
            self.push(item, 8, Kind::Box, height, indent + 25., width - indent - 25., Body::Box { lines, more: None, out: None, laid: Rc::default() }, Some(Act::Step(item.id.clone())));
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
            self.given(item, indent);
            if has("diff") {
                self.change(item, indent);
            } else if agents::is_data(item) {
                // Each of its members has its own words below.
            } else if verb == "agent" && prints {
                self.report(item, indent);
            } else if cut || prints || output::silent(item) {
                self.output(item, indent, cut.then_some(whole), prints);
            }
            // What let it run without asking, in the quiet ink of a thought.
            if has("why") || has("error") {
                let laid = self.laid(item, 9, Lay::Why(room));
                self.y += 2.;
                self.push(item, 9, Kind::Box, laid.height + 8., indent + 25., room, Body::Thought { laid }, None);
                self.laid_by(Lay::Why(room));
            }
        }
        // What a sub-agent does lies under its line once that is opened.
        if open {
            self.members(item, depth, indent);
            let wrong = self.wrong_in(kids.iter());
            self.wrong.extend(wrong);
            for kid in kids {
                self.item(kid, depth + 1);
            }
            if talks && !page {
                let left = indent + 25.;
                self.push(item, 21, Kind::Fold, 28., left, width - left, Body::Fold { label: "Open Conversation".into(), open: false, warn: false }, Some(Act::Aside(item.id.clone())));
            }
        }
    }
}

/// The step the approval over the field asks for, `front` or the oldest that
/// is open: the one it names, else the last step its turn is doing, of the
/// sub-agent's own where that asks. And the steps that the others which wait
/// behind it name, all of them where a Helper's card is in front.
fn asked_steps<'a>(c: &'a Conversation, front: Option<&str>) -> (Option<String>, HashSet<&'a str>) {
    let open: Vec<&Item> = c.state.arr("asks").iter().filter_map(|id| c.get(id.as_str()?)).filter(|a| a.str("state") == "open").collect();
    let Some(at) = open.iter().position(|a| Some(a.id.as_str()) == front).or(open.first().map(|_| 0)) else { return (None, HashSet::new()) };
    let step = |ask: &&'a Item| ask.j.str("step").filter(|s| !s.is_empty());
    if c.helper_asks.iter().any(|ask| Some(ask.id.as_str()) == front) {
        return (None, open.iter().filter_map(step).collect());
    }
    let shown = open[at];
    let asked = || {
        // The step of a server that asks stays in sight: what it asks is not
        // whether it may.
        if shown.str("of") != "allow" || super::server_asks::is(&shown.j) {
            return None;
        }
        if let Some(step) = step(&shown) {
            return Some(step.to_owned());
        }
        let turn = shown.turn.clone().or_else(|| c.running().map(|t| t.id.clone()))?;
        let theirs = |step: &&Item| step.inside == shown.inside && !(is_agent(step) && shown.inside.is_none());
        c.items.iter().rev().find(|i| i.kind == "step" && i.turn.as_deref() == Some(turn.as_str()) && i.str("state") == "doing" && theirs(i)).map(|i| i.id.clone())
    };
    let waits = open.iter().enumerate().filter(|(n, _)| *n != at).filter_map(|(_, ask)| step(ask)).collect();
    (asked(), waits)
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
    let messages = opened.shows.said_only();
    item.inside.is_none()
        && match item.kind.as_str() {
            "text" => !silent(item),
            "thought" => opened.shows == Steps::Everything && !(brief(item) && silent(item)) || !messages && item.open(),
            "step" => !messages || opened.steps.contains(&item.id),
            "plan" => !messages && !item.j.arr("steps").is_empty(),
            _ => true,
        }
}

/// Whether `item` leaves its turn one that only answered, or compacted.
fn answers_alone(item: &Item) -> bool {
    matches!(item.kind.as_str(), "text" | "user") || item.kind == "note" && item.str("of") == "compact" || brief(item) || decided(item)
}

/// Whether an item has no words.
fn silent(item: &Item) -> bool {
    item.str("text").trim().is_empty()
}

/// A finished thought of under five seconds: no work of its own.
fn brief(item: &Item) -> bool {
    item.kind == "thought" && !item.open() && item.j.num("ms").unwrap_or(0.) < 5000.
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
/// and where each starts that has a sign of its own: a form's fields stand
/// together under what it was for.
fn given(item: &Item, answer: &crate::chat::js::J, by: &str, room: f64) -> (Laid, Vec<f64>) {
    let (mut laid, mut tops) = (Laid::default(), Vec::new());
    let span = |text: String, style: markdown::Flags| Span { text, style, ..Span::default() };
    let look = text::Look { ink: Ink::Label, ..text::THOUGHT };
    let form = super::server_asks::over(item);
    if let Some(form) = &form {
        tops.push(0.);
        let form = if by.is_empty() { text::as_is(form) } else { format!("{} · {by}", text::as_is(form)) };
        laid.height = text::paragraph(&[span(form, ASIDE)], look, room, 0., 0., &mut laid.lines);
    }
    let questions = item.j.arr("questions");
    for (n, question) in questions.iter().enumerate() {
        if form.is_some() {
            laid.height += 2.;
        } else {
            laid.height += if n > 0 { 8. } else { 0. };
            tops.push(laid.height);
        }
        // The marks in what was asked are read; where a link in it led is of
        // no use any more.
        let mut spans: Vec<Span> = super::question::in_a_run(question.str("title").unwrap_or_default()).into_iter().map(|s| Span { style: s.style | ASIDE, link: None, ..s }).collect();
        // After more than a line of it the answer has one of its own.
        let lines = spans.iter().any(|s| s.text.contains('\n'));
        spans.push(span(if lines { "\n" } else { "  " }.into(), ASIDE));
        spans.extend(answered(question, answer));
        if n + 1 == questions.len() && !by.is_empty() && form.is_none() {
            spans.push(span(format!(" · {by}"), ASIDE));
        }
        laid.height += text::paragraph(&spans, look, room, 0., laid.height, &mut laid.lines);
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

/// Questions the person answered, the agent's or an MCP server's: what they
/// decided stays in sight.
fn decided(item: &Item) -> bool {
    let answered = item.kind == "ask" && item.str("state") == "answered";
    answered && (super::server_asks::is(&item.j) || item.str("of") == "choose" && item.j.get("answer").is_some_and(|a| a.get("answers").is_some()))
}

/// What the person did not allow: it stays in sight as well, also what a
/// sub-agent asked for. A no to a plan, or to trust in a folder, is said by
/// what comes of it.
fn refused(item: &Item) -> bool {
    let no = |chosen: &str| item.j.arr("choices").iter().any(|choice| choice.str("id") == Some(chosen) && choice.flag("no"));
    item.kind == "ask" && item.str("of") == "allow" && item.str("state") == "answered" && item.str("plan").is_empty() && !of_trust(item) && item.j.get("answer").and_then(|answer| answer.str("choice")).is_some_and(no)
}

/// What was answered to one question of a card, in words: the marks in a
/// choice's name are read, that its agent recommended it is left out, and a
/// person's own words stand as they are, in quotes where they went along as a
/// note to the choice. After them the names of the files that went with it.
fn answered(question: &crate::chat::js::J, answer: &crate::chat::js::J) -> Vec<Span> {
    let plain = |text: &str| Span { text: text::as_is(text), ..Span::default() };
    // Answered in the Terminal: what, is told once all it asks is answered.
    let Some(answers) = answer.get("answers") else { return vec![plain("Answered")] };
    let id = question.str("id").unwrap_or_default();
    let mut said: Vec<Span> = vec![];
    for chosen in answers.arr(id).iter().filter_map(crate::chat::js::J::as_str) {
        if !said.is_empty() {
            said.push(plain(", "));
        }
        match question.arr("choices").iter().find(|c| c.str("id") == Some(chosen)).and_then(|c| c.str("name")) {
            Some(name) => said.extend(super::markdown::words(&text::as_is(super::question::recommended(name).0)).into_iter().map(|s| Span { link: None, ..s })),
            None => said.push(plain(chosen)),
        }
    }
    let note = answer.get("notes").and_then(|notes| notes.str(id)).map(str::trim).filter(|note| !note.is_empty()).map(|note| format!("“{note}”"));
    let files = answer.get("files").map_or(&[][..], |files| files.arr(id)).iter().filter_map(|file| file.str("name")).map(str::to_owned);
    for more in note.into_iter().chain(files) {
        if !said.is_empty() {
            said.push(plain(" · "));
        }
        said.push(plain(&more));
    }
    if said.is_empty() { vec![plain("Skipped")] } else { said }
}

/// The words of a row, as they would be copied: for a row of text, its
/// lines; for another, what it says.
pub fn words(row: &Row) -> String {
    let of = |laid: &Laid| -> String { laid.lines.iter().map(line_text).collect::<Vec<_>>().join("\n") };
    match &row.body {
        Body::Bubble { laid, .. } | Body::Text { laid } | Body::Thought { laid } | Body::Note { laid, .. } => of(laid),
        Body::Below(below) => below.words(),
        Body::Ways { ways, says, .. } => ways.iter().map(|(_, name)| name.as_str()).filter(|name| !name.is_empty()).chain(says.iter().map(String::as_str)).collect::<Vec<_>>().join(" "),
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
            let lines = lines.iter().map(|l| l.text.clone());
            let (over, under) = if *out == Some(Side::End) { (more.clone(), None) } else { (None, more.clone().filter(|_| out.is_some())) };
            over.into_iter().chain(lines).chain(under).collect::<Vec<_>>().join("\n")
        }
        Body::Change { laid, more } => std::iter::once(change::words(laid)).chain(more.clone()).collect::<Vec<_>>().join("\n"),
        Body::Plan { text, .. } | Body::Other { title: text } => text.clone(),
        Body::Divider { label, sizes, .. } if !sizes.is_empty() => format!("{label} · {sizes}"),
        Body::Divider { label, .. } => label.clone(),
        Body::Unloaded => "Could not load the steps.".to_owned(),
        Body::New => NEW.to_owned(),
        Body::From { before, name } => format!("{before} {name}").trim_end().to_owned(),
        Body::Told(told) => told.words(),
        Body::Now { text, time, .. } => std::iter::once(text.as_str()).chain(time.as_deref()).collect::<Vec<_>>().join(" "),
        Body::Answered { said, code, by, .. } => format!("{said} {code} · {by}"),
        Body::Given { laid, .. } => laid.lines.iter().map(line_text).collect::<Vec<_>>().join("\n"),
        Body::Summary { files, file, place, add, del, .. } => std::iter::once(changed(*files, file.as_deref(), place)).chain(counted(*add, *del).into_iter().map(|(words, _)| words)).collect::<Vec<_>>().join(" "),
        Body::Named { words, place, add, del, .. } => [words.clone(), place.clone()].into_iter().filter(|part| !part.is_empty()).chain(counted(*add, *del).into_iter().map(|(words, _)| words)).collect::<Vec<_>>().join(" "),
        Body::Becomes { name } => format!("{name} {BECOMES}"),
        Body::Ran { words, .. } => words.join(" "),
        Body::WhatRan { lines } => lines.iter().map(|line| line.told(crate::chat::js::now_ms())).collect::<Vec<_>>().join("\n"),
        Body::Pulls { lines, .. } => lines.iter().map(super::pulls::Line::told).collect::<Vec<_>>().join("\n"),
        Body::Foot { .. } => String::new(),
        Body::Files { chips } => chips.iter().map(|c| if c.more > 0 { format!("+{}", c.more) } else { c.name.clone() }).collect::<Vec<_>>().join(", "),
        Body::Film(film) => film.words(),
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
    fn a_step_in_the_browser_knows_its_page_and_large_changes_are_counted_in_short() {
        use crate::chat::ran::page_of;
        assert_eq!(page_of("moonship browser open http://localhost:3000", "4\nOrbit\n"), Some(4));
        assert_eq!(page_of("cd /orbit && moonship browser click 6 '#save'", ""), Some(6));
        for (line, out) in [("moonship browser close 6", ""), ("moonship browser list", "4 Orbit"), ("echo moonship browser click 6", ""), ("open browser", "4")] {
            assert_eq!(page_of(line, out), None, "{line}");
        }
        assert_eq!([9_999, 48_213, 1_260_000].map(of_lines), ["9999", "48k", "1.2M"]);
    }

    #[test]
    fn a_turn_that_ended_well_with_nothing_says_that_no_answer_came() {
        let said = |text: &str, more: &str| {
            let set = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1,"ms":9000,"end":"done"}},{{"id":"u","kind":"user","turn":"t","at":2,"state":"sent","text":"{text}"}}{more}]}}"#);
            let built = build(&conversation(&[&set]), &mut Cache::default(), &Opened::default(), 700., 2e12);
            built.rows.iter().any(|row| matches!(&row.body, Body::Fold { label, .. } if label == "No answer came"))
        };
        assert!(said("Hello", ""));
        assert!(!said("/tidy", "") && !said("Hello", r#",{"id":"x","kind":"text","turn":"t","at":3,"text":"Hi."}"#));
    }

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

    pub(super) fn conversation(lines: &[&str]) -> Conversation {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","name":"Claude Code"}"#).unwrap());
        for line in lines {
            c.apply(&J::parse(line).unwrap());
        }
        c
    }

    pub(super) fn kinds(built: &Built) -> Vec<String> {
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
                Body::Pulls { lines, left } => format!("pulls {} of {}", lines.len(), lines.len() + left),
                Body::Foot { .. } => "foot".into(),
                Body::Film(film) => format!("film {}", film.name),
                other => format!("{other:?}").split_whitespace().next().unwrap_or_default().to_owned(),
            })
            .collect()
    }

    #[test]
    fn a_file_sent_says_what_it_is_and_how_large() {
        for (name, bytes, says) in [("Plan.pdf", Some(2_400_000.), "PDF · 2.4 MB"), ("notes", Some(900.), "900 bytes"), ("a.md", None, "MD"), (".env", None, ""), ("x.some-thing", None, "")] {
            assert_eq!(what_it_is(name, bytes), says, "{name}");
        }
    }

    /// One that is followed goes on in its Terminal, which looks for its folder
    /// itself.
    #[test]
    fn a_chat_whose_folder_is_gone_offers_to_choose_another() {
        let offers = |state: &str| {
            let c = conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"no-folder","kind":"note","at":1,"tone":"warn","text":"The folder /work/orbit is no longer there.","folder":"/work/orbit","action":{{"id":"look-again","name":"Look Again"}}}}],"state":{state}}}"#)]);
            let built = build(&c, &mut Cache::default(), &Opened::default(), 600., 0.);
            built.rows.iter().find_map(|row| if let Body::Note { actions, .. } = &row.body { Some(actions.iter().map(|(_, name)| name.clone()).collect::<Vec<_>>()) } else { None }).unwrap()
        };
        assert_eq!(offers("{}"), ["Look Again", "Choose Folder…"]);
        assert_eq!(offers(r#"{"follows":true}"#), ["Look Again"]);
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
        // Answered it folds to its first lines, with the notes it has.
        opened.noted.insert("p".into(), Noted { waits: false, rooms: vec![Room { id: 1, under: 3, height: 60. }] });
        opened.toggle(&Act::Turn("t".into()));
        let folded = plan(&build(&c, &mut cache, &opened, 600., 0.));
        assert_eq!(folded, (FOLDED_SAID, whole.1 + 60.));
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
            c.apply(&J::parse(r#"{"n":2,"state":{"can":["rewind","typed"]}}"#).unwrap());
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
                "[allowed] Allowed npm test in this chat · you, on Ada’s iPhone",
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

    /// What the person answered to an MCP server is no yes to a step: it stays
    /// in sight once the turn is over, as what they chose of a question does.
    #[test]
    fn what_was_answered_to_a_server_stays_in_sight() {
        let rows = |ask: &str| {
            let asks = format!(r#"{{"id":"q","kind":"ask","turn":"t","at":3,"server":"notes",{ask},"state":"answered"}}"#);
            let turn = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1000,"ms":72000,"end":"done","steps":1}},{{"id":"s","kind":"step","turn":"t","at":2,"verb":"mcp","title":"Used notes","what":"publish","state":"done"}},{asks},{{"id":"x","kind":"text","turn":"t","at":4,"text":"So it is."}}]}}"#);
            build(&conversation(&[&turn]), &mut Cache::default(), &Opened::default(), 600., 0.).rows.iter().map(words).collect::<Vec<_>>()[..3].to_vec()
        };
        let form = |choice: &str| format!(r#""of":"form","title":"Publish it now?","fields":[],"choices":[{{"id":"accept","name":"Accept","main":true}},{{"id":"decline","name":"Decline","no":true}}],"answer":{{"by":"Ada","choice":"{choice}"}}"#);
        let page = r#""of":"link","title":"Sign in to go on.","url":"https://notes.example/in","choices":[{"id":"done","name":"Done","main":true},{"id":"decline","name":"Decline","no":true}],"answer":{"by":"Ada","choice":"done"}"#;
        for (ask, said) in [(form("accept"), "Accepted: Publish it now?"), (form("decline"), "Declined: Publish it now?"), (page.to_owned(), "Opened: https://notes.example/in")] {
            let rows = rows(&ask);
            assert_eq!((rows[0].as_str(), rows[2].as_str()), ("Worked for 1 m 12 s · 1 step", "So it is."), "{rows:?}");
            assert!(rows[1].starts_with(said) && rows[1].ends_with("you, on Ada"), "{rows:?}");
        }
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

    /// What the person did not allow stays in sight, whatever is shown of the
    /// steps, while the turn runs as once it is folded: also what a sub-agent
    /// asked for, whose other steps are inside it, right under its line.
    #[test]
    fn what_was_not_allowed_stays_in_sight() {
        let step = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t",{more}}}"#);
        let ask = |id: &str, at: usize, of: &str, choice: &str| format!(r#"{{"id":"{id}","kind":"ask","turn":"t","at":{at},{of}"of":"allow","state":"answered","title":"Run this command?","code":"make {id}","answer":{{"by":"Ada","choice":"{choice}"}},"choices":[{{"id":"yes","name":"Allow","main":true}},{{"id":"no","name":"Don’t Allow","no":true}}]}}"#);
        let told = |ends: &str| {
            let agents = ["s1", "s2", "s3"].map(|id| step(id, &format!(r#""at":3,"verb":"agent","title":"Asked a sub-agent","what":"Look at {id}","state":"done""#))).join(",");
            let asks = [ask("a1", 4, r#""in":"s1","#, "no"), ask("a2", 5, r#""in":"s2","#, "yes"), ask("a3", 7, "", "no"), ask("a4", 8, "", "yes")].join(",");
            let run = step("r1", r#""at":6,"verb":"run","title":"Ran","what":"ls","state":"done""#);
            format!(r#"{{"n":1,"set":[{{"id":"u","kind":"user","at":1,"text":"Go","state":"sent"}},{{"id":"t","kind":"turn","at":2,"began":0{ends}}},{agents},{asks},{run},{{"id":"x","kind":"text","turn":"t","at":9,"text":"Done."}}]}}"#)
        };
        for shows in [Steps::Everything, Steps::HideWorked, Steps::Messages] {
            for ends in ["", r#","ms":9000,"end":"done""#] {
                let opened = Opened { shows, ..Opened::default() };
                let built = build(&conversation(&[&told(ends)]), &mut Cache::default(), &opened, 700., 0.);
                let said: Vec<String> = built.rows.iter().filter(|row| matches!(row.body, Body::Answered { .. })).map(words).collect();
                let stays = ["Not allowed: make a1 · Look at s1 · you, on Ada", "Not allowed: make a3 · you, on Ada"];
                assert_eq!(said.iter().filter(|said| said.starts_with("Not")).collect::<Vec<_>>(), stays, "{shows:?} {ends}");
                assert!(!said.iter().any(|said| said.contains("make a2")), "{said:?}");
            }
        }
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
        assert!(matches!(built.rows[1].body, Body::Change { more: None, .. }), "{:?}", built.rows[1].body);
        assert_eq!(words(&built.rows[1]), "1 + One\n2 + Two");
    }

    /// A card once answered left its command alone: who read it later saw
    /// what was allowed, and nowhere what for (envelope, 30 December 2026).
    #[test]
    fn why_an_approval_was_asked_for_stays_under_its_line_and_in_what_ran() {
        const WHY: &str = "The sandbox blocked the comparison. May I run it outside?";
        let ask = |id: &str, at: usize, why: &str, rest: &str| format!(r#"{{"id":"{id}","kind":"ask","turn":"t","at":{at},"of":"allow","state":"answered","answer":{{"by":"Ada","choice":"yes"}},"choices":[{{"id":"yes","name":"Allow","main":true}},{{"id":"no","name":"Don’t Allow","no":true}}],"why":"{why}",{rest}}}"#);
        let run = r#""title":"Run this command?","code":"node -e '\ncompare()\n'""#;
        let long = "It tells all that it does. ".repeat(40);
        let cards = [
            ask("a1", 5, WHY, run),
            ask("a2", 6, &format!("For a sub-agent: Planner\\n{WHY}"), run),
            // Nothing else would say what this one was about.
            ask("a3", 7, "It may then write in /srv.", r#""title":"Allow more access?""#),
            ask("a4", 8, long.trim(), r#""title":"Allow orbit › map?""#),
            ask("a5", 9, "It can change files here.", r#""title":"Do you trust this folder?","what":"/w/orbit","trust":true"#),
        ];
        let line = DONE.replacen(r#",{"id":"x2","kind":"text","turn":"t","at":6"#, &format!(r#",{},{{"id":"x2","kind":"text","turn":"t","at":10"#, cards.join(",")), 1);
        let answers = [r#"{"ask":"a1","said":"yes","what":"node -e '"}"#, r#"{"ask":"a4","said":"yes","what":"orbit › map"}"#].join(",");
        let c = with_ran(&line, &format!(r#"{{"line":"answers","allowed":2,"answers":[{answers}]}}"#));
        let mut opened = Opened::default();
        for act in [Act::Ran("t".into()), Act::Turn("t".into()), Act::Run("s2".into())] {
            opened.toggle(&act);
        }
        let under = |opened: &Opened, id: &str| -> Vec<String> {
            let built = build(&c, &mut Cache::default(), opened, 700., 0.);
            let over = built.rows.windows(2).find(|two| two[0].y != two[1].y && two[0].y + two[0].height > two[1].y);
            assert!(over.is_none(), "one stands over the next: {over:?}");
            built.rows.iter().filter(|row| row.id == id && !matches!(row.body, Body::Answered { .. })).map(words).collect()
        };
        assert_eq!([under(&opened, "a1"), under(&opened, "a2")], [[WHY], [WHY]]);
        assert_eq!((under(&opened, "a3"), under(&opened, "a5")), (vec!["It may then write in /srv.".to_owned()], vec![]));
        let first = under(&opened, "a4").remove(0);
        assert!(first.lines().count() == 3 && first.ends_with('…') && first.len() < long.len(), "{first}");
        for id in ["a1", "a4"] {
            opened.toggle(&Act::Step(id.into()));
        }
        // Opened all of both is there, the reason where it stood.
        assert_eq!(under(&opened, "a1"), [WHY, "node -e '␊\ncompare()␊\n'"]);
        assert_eq!(under(&opened, "a4").remove(0).replace('\n', " "), long.trim());
        let built = build(&c, &mut Cache::default(), &opened, 700., 0.);
        let told = words(built.rows.iter().find(|row| matches!(row.body, Body::WhatRan { .. })).unwrap());
        assert!(told.starts_with(&format!("[allowed] Allowed node -e ' … · you, on Ada {WHY}\n[allowed] Allowed orbit › map · you, on Ada It tells")), "{told}");
        assert!(told.contains('…') && told.len() < long.len(), "{told}");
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
        assert_eq!(kinds(&built), ["fold Ran ls", "Now"]);
        let mut asked = Opened::default();
        asked.toggle(&Act::Thought("h3".into()));
        assert_eq!(kinds(&build(&c, &mut Cache::default(), &asked, 600., 0.)), ["fold Ran ls", "Now", "Thought"]);
        let ended = |shows: Steps| {
            let mut c = conversation(&[r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0},{"id":"h3","kind":"thought","turn":"t","at":7,"text":"Now","ms":900}]}"#]);
            c.apply(&J::parse(r#"{"n":2,"state":{"phase":"working"}}"#).unwrap());
            let mut opened = Opened { shows, ..Opened::default() };
            opened.toggle(&Act::Thought("h3".into()));
            kinds(&build(&c, &mut Cache::default(), &opened, 600., 0.))
        };
        assert_eq!((ended(Steps::Everything), ended(Steps::HideWorked)), (vec!["step Thought ".to_owned(), "Thought".into()], vec!["step Thought ".into(), "Thought".into()]));
        asked.toggle(&Act::Run("r".into()));
        let built = build(&c, &mut Cache::default(), &asked, 600., 0.);
        assert_eq!(kinds(&built), ["fold Ran ls open", "step Ran ls", "step Thought ", "Now", "Thought"]);
        let Body::Step { right, .. } = &built.rows[1].body else { panic!() };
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

    /// Refused as nobody could check what it deletes, it says so at its end,
    /// and not that somebody did not allow it. Where there is no room for
    /// all of that the reason stays; opened, it shows what its line cut off and
    /// says whose word it was.
    #[test]
    fn a_step_nobody_could_check_says_that_and_not_that_it_was_not_allowed() {
        let step = |more: &str| format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0}},{{"id":"r","kind":"step","turn":"t","at":2,"verb":"run","title":"Not run","what":"rm -rf \"$DIR\"/*","state":"refused"{more}}}]}}"#);
        const OURS: &str = r#","by":"settings","why":"Claude Code could not check it.""#;
        for (more, width, said, under) in [
            ("", 900., "not allowed", vec![]),
            (OURS, 900., "refused · could not be checked", vec!["Claude Code could not check it."]),
            (OURS, 230., "could not be checked", vec!["$ rm -rf \"$DIR\"/*", "Claude Code could not check it."]),
        ] {
            let c = conversation(&[&step(more)]);
            let mut opened = Opened::default();
            let built = build(&c, &mut Cache::default(), &opened, width, 0.);
            let Body::Step { right, .. } = &built.rows[0].body else { panic!("{more}") };
            assert_eq!(right.iter().map(|(said, _)| said.as_str()).collect::<Vec<_>>(), [said], "{width}");
            opened.toggle(&Act::Step("r".into()));
            let rows: Vec<_> = build(&c, &mut Cache::default(), &opened, width, 0.).rows.iter().skip(1).map(words).collect();
            assert_eq!(rows, under, "{more} {width}");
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
            assert_eq!(built.rows.iter().map(words).collect::<Vec<_>>(), ["Ran cd ../server && npm test".to_owned(), format!("$ cd \"/w/Acme Work/server\" && npm test{under}")]);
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
        // By a program it says by which.
        assert_eq!(ends("stopped", r#","ms":8000,"stopper":{"as":"agent","terminal":7}"#), ["fold Stopped by Terminal 7 after 8 s", "text", "foot"]);
        assert_eq!(ends("stopped", r#","stopper":{"as":"agent","name":"Codex"}"#), ["fold Stopped by Codex", "text", "foot"]);
        assert_eq!(ends("stopped", r#","ms":8000,"stopper":{"as":"agent"}"#), ["fold Stopped by an agent after 8 s", "text", "foot"]);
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
        assert_eq!(kinds(&built), ["step Find the callers Sub-agent · Read a.rs", "step Running make"]);
        assert_eq!(right(&built), ["2 steps"]);
        // Its report is told once: as its own words.
        let done = conversation(&[&set("done", "Asked a sub-agent", r#","ms":72000,"out":"Two callers.""#)]);
        let built = build(&done, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["step Find the callers Sub-agent", "step Running make"]);
        assert_eq!(right(&built), ["2 steps · 1 m 12 s"]);
        // Nothing stands over its title in a narrow pane: how much it did goes
        // first, then for how long.
        let mut said: Vec<Vec<String>> = (12..30).rev().map(|n| right(&build(&done, &mut Cache::default(), &opened, f64::from(n) * 10., 0.))).collect();
        said.dedup();
        assert_eq!(said, [vec!["2 steps · 1 m 12 s"], vec!["1 m 12 s"], vec![]]);
        opened.toggle(&Act::Step("a".into()));
        let built = build(&done, &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(kinds(&built), ["step Find the callers Sub-agent", "step Ran ls", "step Read a.rs", "text", "step Running make"]);
    }

    #[test]
    fn what_goes_on_in_the_background_stays_in_sight_under_a_folded_turn() {
        let line = |state: &str| {
            format!(
                r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0,"ms":11000,"end":"done"}},{{"id":"a","kind":"step","turn":"t","at":2,"verb":"agent","title":"Asking a sub-agent","what":"Look around","state":"{state}"}},{{"id":"r","kind":"step","turn":"t","at":3,"verb":"run","title":"Ran","what":"ls","state":"done"}},{{"id":"x","kind":"text","turn":"t","at":4,"text":"It runs."}}]}}"#
            )
        };
        let rows = |state: &str| kinds(&build(&conversation(&[&line(state)]), &mut Cache::default(), &Opened::default(), 600., 0.));
        assert_eq!(rows("doing"), ["fold Worked for 11 s · 2 steps", "text", "foot", "step Look around Sub-agent"]);
        assert_eq!(rows("done"), ["fold Worked for 11 s · 2 steps", "text", "foot"]);
        // What the sub-agent says afterwards is never the turn's last word.
        let later = r#"{"n":2,"set":[{"id":"y","kind":"text","turn":"t","in":"a","at":9,"text":"Two callers."}]}"#;
        let built = build(&conversation(&[&line("done"), later]), &mut Cache::default(), &Opened::default(), 600., 0.);
        assert_eq!(built.rows.iter().map(words).collect::<Vec<_>>(), ["Worked for 11 s · 2 steps", "It runs.", ""]);
    }

    /// The rows of one turn with `steps` in it, opened as `opened` says.
    pub(super) fn rows_of(steps: &[&str], end: &str, opened: &Opened) -> Vec<String> {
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
        assert_eq!(folded(&[edit, &went, &failed, &failed]), "Worked for 1 m 12 s · 4 steps · 1 failed");
        // While it runs, over what it did last.
        let runs = |steps: &[&str]| rows_of(steps, "", &Opened::default()).iter().find(|said| said.starts_with("Edited")).cloned().unwrap();
        assert_eq!(runs(&[edit, edit, &failed, &run("make", 0)]), "Edited render.rs, ran 1 command · 1 failed");
        assert_eq!(runs(&[edit, edit, &failed, &went, &went]), "Edited render.rs, ran 2 commands");
        assert_eq!((failing("Edited 1 file · 1 failed"), failing("Worked for 2 s · 1 step")), (17, 24));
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

    /// The line of a page is a card as soon as it is whole, and none of it is
    /// read as words before that, while the answer goes on being written.
    #[test]
    fn a_page_is_a_card_in_an_answer_that_is_still_written() {
        let of = |text: &str| {
            let item = Item::of(J::obj().with("id", "x").with("kind", "text").with("at", 1.).with("open", true).with("text", text), 1).unwrap();
            let laid = Cache::default().get(&item, 0, Lay::Markdown(600.), &Opened::default());
            let pages = laid.decos.iter().filter(|deco| matches!(deco, text::Deco::Page { .. })).count();
            (pages, laid.lines.iter().map(line_text).collect::<Vec<_>>())
        };
        let line = r#"::moonship-visual{file="latency.html" title="Latency"}"#;
        assert_eq!(of(&format!("Look here:\n\n{}", &line[..30])), (0, vec!["Look here:".into()]));
        // Its title is a line of the card.
        assert_eq!(of(&format!("Look here:\n\n{line}\n\nIt fell")), (1, vec!["Look here:".into(), "Latency".into(), "It fell".into()]));
        assert_eq!(of("Look here:\n\n:: is no page"), (0, vec!["Look here:".into(), ":: is no page".into()]));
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
        // Its line says it all: opened, there is what it printed, or that it
        // printed nothing.
        assert_eq!(build_of("cargo test", "ok\n", 600.), Some((38., vec![line(0, "ok")])));
        assert_eq!(build_of("cargo test", "", 600.), Some((38., vec![line(NOTHING, "No output.")])));
        // More lines than one, or a longer one than has room.
        assert_eq!(build_of("cargo test\ncargo bench", "ok\n", 600.), Some((74. + RAN_GAP, vec![line(RAN, "$ cargo test"), line(RAN, "  cargo bench"), line(0, "ok")])));
        assert_eq!(build_of("cargo test\ncargo bench\n", "", 600.), Some((74. + RAN_GAP, vec![line(RAN, "$ cargo test"), line(RAN, "  cargo bench"), line(NOTHING, "No output.")])));
        let (_, lines) = build_of(&"word ".repeat(40), "ok\n", 300.).unwrap();
        assert!(lines.len() > 3 && lines[0].0 == RAN && lines.last() == Some(&line(0, "ok")), "{lines:?}");
        // A script's beginning, and how much more there is.
        let script = (1..=40).map(|n| format!("echo {n}")).collect::<Vec<_>>().join("\n");
        let (_, lines) = build_of(&script, "", 600.).unwrap();
        assert_eq!((lines.len(), lines[4].clone()), (6, line(CUT, "36 more lines")));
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
        let ask = r#"{"id":"a","kind":"ask","of":"choose","state":"answered","questions":[{"id":"q1","title":"Which `parts` count?","choices":[{"id":"h","name":"The **head** (Recommended)"}]}],"answer":{"answers":{"q1":["h","and `mine`"]}}}"#;
        let item = Item::of(crate::chat::js::J::parse(ask).unwrap(), 1).unwrap();
        let (laid, _) = given(&item, item.j.get("answer").unwrap(), "you, here", 700.);
        assert_eq!(laid.lines.iter().map(line_text).collect::<String>(), "Which parts count?  The head, and `mine` · you, here");
    }

    /// What went beside a choice stands after it: the note in quotes, then
    /// each file by its name; files alone are an answer too.
    #[test]
    fn the_note_and_the_files_that_went_with_an_answer_stand_after_it() {
        let said = |answer: &str| {
            let ask = format!(r#"{{"id":"a","kind":"ask","of":"choose","state":"answered","questions":[{{"id":"q1","title":"Where do they go?","choices":[{{"id":"p","name":"Files in the project"}}]}},{{"id":"q2","title":"How often?","choices":[]}}],"answer":{{"by":"here",{answer}}}}}"#);
            let item = Item::of(crate::chat::js::J::parse(&ask).unwrap(), 1).unwrap();
            given(&item, item.j.get("answer").unwrap(), "", 900.).0.lines.iter().map(line_text).collect::<Vec<_>>()
        };
        assert_eq!(
            said(r#""answers":{"q1":["p"]},"notes":{"q1":"One a week, not one a day "},"files":{"q1":[{"name":"page.jpg","path":"/w/page.jpg"}],"q2":[{"name":"one.csv"},{"name":"two.csv"}]}"#),
            ["Where do they go?  Files in the project · “One a week, not one a day” · page.jpg", "How often?  one.csv · two.csv"]
        );
        assert_eq!(said(r#""answers":{"q1":["p"]},"notes":{"q1":" "}"#), ["Where do they go?  Files in the project", "How often?  Skipped"]);
    }

    /// A form that was filled in says what it was for, by whom, and under that
    /// each value by its name: the server's words as they are, a field left
    /// empty not at all, and one sign for all of it.
    #[test]
    fn a_form_that_was_filled_in_stays_with_its_values() {
        let said = |form: &str| {
            let ask = format!(r#"{{"id":"q","kind":"ask","of":"form","state":"answered","server":"notes","title":"What should the *release* be called?\nIt goes to all.","fields":[{{"id":"n","name":"Its `name`","type":"text"}},{{"id":"of","name":"Of","type":"text"}},{{"id":"on","name":"Shown","type":"yes"}},{{"id":"t","name":"Tags","type":"many","choices":[{{"id":"a","name":"*A*"}},{{"id":"b","name":"B"}}]}}],"choices":[{{"id":"decline","name":"Decline","no":true}}],"answer":{{"by":"here",{form}}}}}"#);
            let rows = build(&conversation(&[&format!(r#"{{"n":1,"set":[{ask}]}}"#)]), &mut Cache::default(), &Opened::default(), 900., 0.).rows;
            let signs = if let Body::Given { tops, .. } = &rows[0].body { tops.len() } else { 0 };
            (words(&rows[0]), signs)
        };
        assert_eq!(said(r#""form":{"n":"Orbit *2*","on":true,"t":["a","b"]}"#), ("Filled in: What should the *release* be called? · you, on here\nIts `name`  Orbit *2*\nShown  Yes\nTags  *A*, B".to_owned(), 1));
        let declined = said(r#""choice":"decline""#).0;
        assert!(declined.starts_with("Declined: What should the *release* be called?"), "{declined}");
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
