//! The conflict view of a paused merge, rebase, cherry-pick or revert: each
//! file in conflict with its blocks, each block with Take Ours, Take Theirs,
//! Take Both, or lines typed in and marked resolved; a block resolved folds
//! to a line that says what was done, with Undo. A file is resolved once no
//! block is left in it. Its text is read and written through the Core of
//! the computer it is on, each write only over the text that was read.
use super::{Connection, Home, scene::{bottom, cut, end}};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, Kind as Look, State},
    menus::Command,
    multiline,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use crate::review::{self, Answer, Ask, Call, File};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::fmt::Write as _;
use std::sync::{Arc, mpsc};

/// How a block was resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum How {
    Ours,
    Theirs,
    Both,
    Written(String),
}

impl How {
    fn words(&self) -> &'static str {
        match self {
            How::Ours => "took ours",
            How::Theirs => "took theirs",
            How::Both => "took both",
            How::Written(_) => "written by you",
        }
    }
}

/// A piece of a file in conflict: text both sides agree on, or a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Segment {
    Plain(String),
    Block(Block),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Block {
    /// The block as Git wrote it, markers and all.
    pub original: String,
    pub ours: String,
    pub theirs: String,
    pub resolved: Option<How>,
    /// At the file's end, whether our side's text, and theirs, ended
    /// without a newline: Git wrote one in, which goes again.
    pub open: (bool, bool),
}

/// The text without its last newline, where `open`.
fn closed(text: &str, open: bool) -> String {
    match text.strip_suffix('\n') {
        Some(text) if open => text.to_owned(),
        _ => text.to_owned(),
    }
}

impl Block {
    fn result(&self) -> String {
        match &self.resolved {
            None => self.original.clone(),
            Some(How::Ours) => closed(&self.ours, self.open.0),
            Some(How::Theirs) => closed(&self.theirs, self.open.1),
            Some(How::Both) if self.theirs.is_empty() => closed(&self.ours, self.open.0),
            Some(How::Both) => format!("{}{}", self.ours, closed(&self.theirs, self.open.1)),
            Some(How::Written(text)) => closed(text, self.open.0 && self.open.1),
        }
    }
}

/// Whether a line is a marker of `mark` repeated seven times, alone or
/// followed by a space and a name.
fn marker(line: &str, mark: char) -> bool {
    let body = line.strip_suffix('\n').unwrap_or(line);
    let count = body.chars().take_while(|c| *c == mark).count();
    count == 7 && (body.len() == 7 || body[7..].starts_with(' '))
}

/// A file's text cut into what both agree on and its blocks. A block that
/// does not end, or a line that only looks like a marker, is left as text.
#[cfg(test)]
pub(super) fn parse(text: &str) -> Vec<Segment> {
    parse_ends(text, (false, false))
}

/// The same, told whether the two sides ended without a newline.
pub(super) fn parse_ends(text: &str, open: (bool, bool)) -> Vec<Segment> {
    let mut segments = blocks(text);
    if let Some(Segment::Block(last)) = segments.last_mut() {
        last.open = open;
    }
    segments
}

fn blocks(text: &str) -> Vec<Segment> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut segments = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while at < lines.len() {
        if marker(lines[at], '<') {
            // Ours, then perhaps the base, then theirs, then the end.
            let (mut ours, mut theirs) = (String::new(), String::new());
            let mut part = 0;
            let mut end = None;
            for (n, line) in lines.iter().enumerate().skip(at + 1) {
                if marker(line, '<') {
                    break;
                }
                match part {
                    0 if marker(line, '|') => part = 1,
                    0 | 1 if marker(line, '=') => part = 2,
                    0 => ours.push_str(line),
                    1 => {}
                    2 if marker(line, '>') => {
                        end = Some(n);
                        break;
                    }
                    _ => theirs.push_str(line),
                }
            }
            if let Some(end) = end {
                if !plain.is_empty() {
                    segments.push(Segment::Plain(std::mem::take(&mut plain)));
                }
                segments.push(Segment::Block(Block { original: lines[at..=end].concat(), ours, theirs, resolved: None, open: (false, false) }));
                at = end + 1;
                continue;
            }
        }
        plain.push_str(lines[at]);
        at += 1;
    }
    if !plain.is_empty() {
        segments.push(Segment::Plain(plain));
    }
    segments
}

/// Words of the panel's for a file, as a line goes on after a name: their
/// first letter small ("kept the file", "took origin/main"), a branch's
/// name as it is.
fn lower(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

/// The file's text with each block as it is resolved, or as Git wrote it.
pub(super) fn render(segments: &[Segment]) -> String {
    segments.iter().map(|segment| match segment {
        Segment::Plain(text) => text.clone(),
        Segment::Block(block) => block.result(),
    }).collect()
}

/// What the two sides did to a file in conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    BothChanged,
    /// The other side deleted it; this one changed it.
    DeletedThere,
    /// This side deleted it; the other changed it.
    DeletedHere,
    BothDeleted,
}

/// A file in conflict as the panel tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToldFile {
    pub path: String,
    pub kind: Kind,
    /// Settled already: how, in the panel's words, and whether Undo can put
    /// it back.
    pub settled: Option<(String, bool)>,
    /// Settled by its own lines, block by block, rather than a whole side.
    pub by_lines: bool,
}

/// The paused operation as the panel tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// What it does now, as the panel says it: "Merging origin/main".
    pub doing: String,
    /// What the tab is called: "Merge of origin/main".
    pub title: String,
    /// The step that ends it: "Continue Merge".
    pub continues: String,
    pub ours: String,
    pub theirs: String,
    pub files: Vec<ToldFile>,
    pub agent: Option<String>,
}

/// What the window does for the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A file is settled as a whole: `ours`, `theirs`, `keep`, `delete`,
    /// `undo`; or marked resolved, no block being left in it.
    Settle { path: String, how: &'static str },
    Resolved(String),
    Continue,
}

pub(super) enum Done {
    Stay,
    Close,
    Step(Step),
    Ask(String),
    File(String),
    /// The head's "…", under the button: the window builds it from
    /// `offers`.
    Menu(Rect),
}

enum Read {
    Waiting,
    Text { segments: Vec<Segment>, revision: [u8; 32] },
    /// Why it cannot be merged by blocks.
    Not(&'static str),
}

struct Conflicted {
    told: ToldFile,
    read: Read,
    /// A write on its way, and what the text will be.
    writing: bool,
    problem: Option<&'static str>,
    /// The most blocks it was read with: a block written and read again
    /// is no block any more, and still one of all there were.
    most: usize,
}

impl Conflicted {
    fn blocks(&self) -> impl Iterator<Item = &Block> {
        let segments: &[Segment] = match &self.read {
            Read::Text { segments, .. } => segments,
            _ => &[],
        };
        segments.iter().filter_map(|segment| match segment {
            Segment::Block(block) => Some(block),
            Segment::Plain(_) => None,
        })
    }

    /// Blocks resolved here, block by block.
    fn resolved_here(&self) -> usize {
        self.blocks().filter(|block| block.resolved.is_some()).count()
    }

    /// Blocks resolved one by one: those here, and once Git has the file
    /// settled by its own lines, every block it was read with.
    fn resolved_count(&self) -> usize {
        if self.told.settled.is_some() && self.told.by_lines { self.resolved_here().max(self.most) } else { self.resolved_here() }
    }

    /// In conflict again, as after Undo or at a rebase's next stop: read
    /// anew, and its blocks counted afresh.
    fn anew(&mut self) {
        self.read = Read::Waiting;
        self.most = 0;
    }

    /// What was read of it.
    fn was_read(&mut self, read: Read) {
        self.read = read;
        self.most = self.most.max(self.blocks().count());
    }

    /// Blocks left, of how many.
    fn left(&self) -> (usize, usize) {
        let all = self.blocks().count().max(self.most);
        if self.told.settled.is_some() {
            return (0, all.max(1));
        }
        match &self.read {
            Read::Text { .. } => (self.blocks().filter(|block| block.resolved.is_none()).count(), all),
            _ => (1, 1),
        }
    }
}

enum Came {
    Read(String, Result<review::Text, &'static str>),
    Wrote(String, Result<review::Text, &'static str>),
    Clean(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    AskAgent,
    Continue,
    /// The head's "…".
    More,
    /// The lines typed in are put away, as Esc does.
    Cancel,
    File(usize),
    Open(usize),
    /// A block: its file, and which block of it.
    Ours(usize, usize),
    Theirs(usize, usize),
    Both(usize, usize),
    Edit(usize, usize, bool),
    Mark(usize, usize),
    Undo(usize, usize),
    Keep(usize),
    Delete(usize),
    WholeOurs(usize),
    WholeTheirs(usize),
    UndoFile(usize),
    Body,
}

/// Sizes, in points.
const BAR: f64 = 40.;
const LIST: f64 = 220.;
/// A line of code, on a side or in the field.
const LINE: f64 = 20.;
/// A file's head and a settled block, each with its edges.
const HEAD: f64 = 36.;
const DONE: f64 = 34.;
/// An open block's head, with its three ways.
const OPEN: f64 = 36.;
/// A side's label, and the room above and under the side's lines.
const TAG: f64 = 20.;
const ABOVE: f64 = 3.;
const BELOW: f64 = 5.;
/// Between the cards of the body.
const GAP: f64 = 8.;
const ROW: f64 = 26.;

pub struct Merge {
    told: Told,
    files: Vec<Conflicted>,
    /// The file and the block the keys are at.
    at: (usize, usize),
    /// A block whose lines are typed in.
    editing: Option<(usize, usize, multiline::Editor)>,
    rx: Option<mpsc::Receiver<Came>>,
    tx: Option<mpsc::Sender<Came>>,
    clean: Option<usize>,
    top: f64,
    hovering: Option<Action>,
    pressed: Option<Action>,
    /// What the layout put where, in points from the view's top.
    heights: std::cell::RefCell<Vec<(usize, Option<usize>, f64)>>,
    /// Steps for the window, in order.
    pending: Vec<Step>,
    /// What each press reached in what was last drawn or told, with the
    /// identity of the file or block it was about: a press acts only on what
    /// is still that one.
    shown: std::cell::RefCell<Vec<(Action, Rect, u64)>>,
    /// The identity of the block whose lines are typed in.
    typed: u64,
    /// The head had no room for the agent's button: its "…" offers it.
    folded: std::cell::Cell<bool>,
}

impl Merge {
    pub fn new(told: Told) -> Self {
        let files = told.files.iter().cloned().map(|told| Conflicted { told, read: Read::Waiting, writing: false, problem: None, most: 0 }).collect();
        Merge { told, files, at: (0, 0), editing: None, rx: None, tx: None, clean: None, top: 0., hovering: None, pressed: None, heights: Default::default(), pending: Vec::new(), shown: Default::default(), typed: 0, folded: Default::default() }
    }

    pub fn title(&self) -> String {
        self.told.title.clone()
    }

    /// Reads every file in conflict, and how many merged without one.
    pub(super) fn start(&mut self, view: View, connection: &Connection, home: &Home, path: Option<String>) {
        let (tx, rx) = mpsc::channel();
        (self.tx, self.rx) = (Some(tx), Some(rx));
        if let Some(path) = path
            && let Some(at) = self.files.iter().position(|file| file.told.path == path)
        {
            self.at = (at, 0);
        }
        for at in 0..self.files.len() {
            self.read(view, connection, home, at);
        }
        self.count_clean(view, connection, home);
    }

    fn sender(&self) -> Option<mpsc::Sender<Came>> {
        self.tx.clone()
    }

    fn count_clean(&self, view: View, connection: &Connection, home: &Home) {
        let (Some(tx), connection, call, wake) = (self.sender(), connection.clone(), home.call.clone(), view.waker()) else { return };
        // A file that was in conflict and is settled is no longer 'U', and
        // still did not merge without one.
        let conflicted: Vec<String> = self.files.iter().map(|file| file.told.path.clone()).collect();
        let _ = std::thread::Builder::new().name("conflicts-clean".into()).spawn(move || {
            if let Ok(Answer::Files(list)) = ask(&connection, call) {
                let clean = list.files.iter().filter(|file| file.status != 'U' && !conflicted.contains(&file.path)).count();
                if tx.send(Came::Clean(clean)).is_ok() {
                    wake.wake();
                }
            }
        });
    }

    /// Reads a file's text as it is in the folder.
    fn read(&mut self, view: View, connection: &Connection, home: &Home, at: usize) {
        let Some(file) = self.files.get_mut(at) else { return };
        // A file settled keeps its blocks as they were resolved, to count.
        if file.told.settled.is_some() && matches!(file.read, Read::Text { .. }) {
            return;
        }
        if file.told.kind != Kind::BothChanged || file.told.settled.is_some() {
            file.read = Read::Not("");
            return;
        }
        file.read = Read::Waiting;
        let (Some(tx), connection, call, wake, path) = (self.tx.clone(), connection.clone(), home.call.clone(), view.waker(), file.told.path.clone()) else { return };
        let _ = std::thread::Builder::new().name("conflicts-read".into()).spawn(move || {
            let text = chosen(&connection, call, &path, Ask::Text);
            if tx.send(Came::Read(path, text)).is_ok() {
                wake.wake();
            }
        });
    }

    /// Writes a file as its blocks now are, over the text that was read.
    fn write(&mut self, view: View, connection: &Connection, home: &Home, at: usize) {
        let Some(file) = self.files.get_mut(at) else { return };
        let Read::Text { segments, revision } = &file.read else { return };
        let text = render(segments);
        file.writing = true;
        file.problem = None;
        let (Some(tx), connection, call, wake, path, revision) = (self.tx.clone(), connection.clone(), home.call.clone(), view.waker(), file.told.path.clone(), *revision) else { return };
        let _ = std::thread::Builder::new().name("conflicts-write".into()).spawn(move || {
            let wrote = chosen(&connection, call, &path, Ask::Write { revision, text: Arc::from(text) });
            if tx.send(Came::Wrote(path, wrote)).is_ok() {
                wake.wake();
            }
        });
    }

    /// The panel told the operation again: files settled or gone since.
    pub(super) fn told(&mut self, view: View, told: Told, connection: &Connection, home: &Home) {
        if told == self.told {
            return;
        }
        let mut files: Vec<Conflicted> = Vec::new();
        for one in &told.files {
            match self.files.iter().position(|file| file.told.path == one.path) {
                Some(at) => {
                    let mut file = self.files.remove(at);
                    let unsettled = file.told.settled.is_some() && one.settled.is_none();
                    file.told = one.clone();
                    if unsettled {
                        file.anew();
                    }
                    files.push(file);
                }
                None => files.push(Conflicted { told: one.clone(), read: Read::Waiting, writing: false, problem: None, most: 0 }),
            }
        }
        // Where the keys were, and the block typed in, by what they are.
        let at_path = self.files.get(self.at.0).map(|file| file.told.path.clone());
        let typed_path = self.editing.as_ref().and_then(|(f, _, _)| self.files.get(*f)).map(|file| file.told.path.clone());
        self.files = files;
        self.told = told;
        if let Some(at) = at_path.and_then(|path| self.files.iter().position(|file| file.told.path == path)) {
            self.at.0 = at;
        }
        if let Some((f, b, _)) = &mut self.editing {
            match typed_path.and_then(|path| self.files.iter().position(|file| file.told.path == path)) {
                Some(at) => *f = at,
                None => *b = usize::MAX,
            }
        }
        if self.editing.as_ref().is_some_and(|&(f, b, _)| self.identity(Action::Mark(f, b)) != self.typed) {
            self.editing = None;
        }
        for at in 0..self.files.len() {
            if matches!(self.files[at].read, Read::Waiting) {
                self.read(view, connection, home, at);
            }
        }
        self.at.0 = self.at.0.min(self.files.len().saturating_sub(1));
        view.request_frame();
    }

    pub(super) fn renew(&mut self, view: View, connection: &Connection, home: &Home) {
        for at in 0..self.files.len() {
            if !self.files[at].writing && self.editing.as_ref().is_none_or(|(f, _, _)| *f != at) {
                self.read(view, connection, home, at);
            }
        }
    }

    pub(super) fn wake(&mut self, view: View, connection: &Connection, home: &Home) {
        let mut came = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(one) = rx.try_recv() {
                came.push(one);
            }
        }
        for one in came {
            match one {
                Came::Clean(count) => self.clean = Some(count),
                Came::Read(path, text) => {
                    let Some(file) = self.files.iter_mut().find(|file| file.told.path == path) else { continue };
                    file.was_read(match text {
                        Ok(text) => Read::Text { segments: parse_ends(&text.text, text.open_ends), revision: text.revision },
                        Err(reason) => Read::Not(words(reason)),
                    });
                }
                Came::Wrote(path, wrote) => {
                    let Some(at) = self.files.iter().position(|file| file.told.path == path) else { continue };
                    let file = &mut self.files[at];
                    file.writing = false;
                    match wrote {
                        Ok(text) => {
                            if let Read::Text { revision, .. } = &mut file.read {
                                *revision = text.revision;
                            }
                            // No block left: the file is resolved.
                            if file.left().0 == 0 && file.blocks().count() > 0 {
                                self.pending.push(Step::Resolved(path));
                            }
                        }
                        Err(reason) => {
                            // What was done is not there: the file is read
                            // again as it is.
                            file.problem = Some(words(reason));
                            self.read(view, connection, home, at);
                        }
                    }
                }
            }
        }
        view.request_frame();
    }

    pub fn typing(&self) -> bool {
        self.editing.is_some()
    }

    /// Blocks left of each file, of how many, for the panel's rows.
    #[allow(dead_code, reason = "the changes part's panel rows read the counts so")]
    pub fn counts(&self) -> Vec<(String, usize, usize)> {
        self.files.iter().map(|file| {
            let (left, all) = file.left();
            (file.told.path.clone(), left, all)
        }).collect()
    }

    fn left(&self) -> (usize, usize) {
        self.files.iter().map(Conflicted::left).fold((0, 0), |(a, b), (c, d)| (a + c, b + d))
    }
}

/// A file's text, read or written.
fn chosen(connection: &Connection, call: Call, path: &str, ask_for: Ask) -> Result<review::Text, &'static str> {
    let list = match ask(connection, call.clone())? {
        Answer::Files(list) => list,
        _ => return Err(super::LOST),
    };
    let file: File = list.files.iter().find(|file| file.path == path).cloned().ok_or("This file is not in conflict any more.")?;
    match ask(connection, call.select(&list, &file).asking(ask_for))? {
        Answer::Text(text) => Ok(text),
        _ => Err(super::LOST),
    }
}

fn ask(connection: &Connection, call: Call) -> Result<Answer, &'static str> {
    if connection.stale() || connection.retired() {
        return Err(super::LOST);
    }
    review::run(connection.stream(false).map_err(|_| super::LOST)?, connection.remote(), call)
}

fn words(reason: &'static str) -> &'static str {
    if review::older(reason) {
        "Update Moonship on that computer to resolve blocks here. Each file can still be taken whole from the panel."
    } else {
        review::in_words(reason)
    }
}

impl Merge {
    /// The text of a side of a block, line by line.
    fn lines(text: &str) -> Vec<&str> {
        text.split_inclusive('\n').map(|line| line.strip_suffix('\n').unwrap_or(line)).collect()
    }

    /// Where a block begins in its file, as lines from 1, and where it
    /// ends: as the file is now.
    fn span(file: &Conflicted, which: usize) -> (usize, usize) {
        let Read::Text { segments, .. } = &file.read else { return (0, 0) };
        let mut line = 1;
        let mut seen = 0;
        for segment in segments {
            let text = match segment {
                Segment::Plain(text) => text.clone(),
                Segment::Block(block) => block.result(),
            };
            let count = text.matches('\n').count() + usize::from(!text.is_empty() && !text.ends_with('\n'));
            if let Segment::Block(_) = segment {
                if seen == which {
                    return (line, line + count.max(1) - 1);
                }
                seen += 1;
            }
            line += count;
        }
        (line, line)
    }

    fn block_mut(&mut self, at: usize, which: usize) -> Option<&mut Block> {
        let Read::Text { segments, .. } = &mut self.files.get_mut(at)?.read else { return None };
        segments.iter_mut().filter_map(|segment| match segment {
            Segment::Block(block) => Some(block),
            Segment::Plain(_) => None,
        }).nth(which)
    }

    /// Resolves a block, or puts it back, and writes the file.
    fn resolve(&mut self, view: View, connection: &Connection, home: &Home, at: usize, which: usize, how: Option<How>) {
        if self.files.get(at).is_some_and(|file| file.writing) {
            return;
        }
        let undo_settled = how.is_none() && self.files.get(at).is_some_and(|file| file.told.settled.is_some());
        let Some(block) = self.block_mut(at, which) else { return };
        block.resolved = how;
        self.editing = None;
        if undo_settled {
            // The file was marked resolved: it is in conflict again first.
            let path = self.files[at].told.path.clone();
            self.pending.push(Step::Settle { path, how: "undo" });
        }
        self.write(view, connection, home, at);
        self.go_on();
    }

    /// The next block left, after the one the keys are at.
    fn go_on(&mut self) {
        let order = self.order();
        let here = order.iter().position(|&spot| spot == self.at).unwrap_or(0);
        if let Some(&next) = order.iter().cycle().skip(here).take(order.len()).find(|&&(f, b)| self.unresolved(f, b)) {
            self.at = next;
        }
    }

    /// Every block, file by file.
    fn order(&self) -> Vec<(usize, usize)> {
        self.files.iter().enumerate().flat_map(|(at, file)| {
            let count = file.blocks().count();
            if count == 0 { vec![(at, 0)] } else { (0..count).map(|b| (at, b)).collect() }
        }).collect()
    }

    fn unresolved(&self, at: usize, which: usize) -> bool {
        let Some(file) = self.files.get(at) else { return false };
        if file.told.settled.is_some() {
            return false;
        }
        match &file.read {
            Read::Text { .. } => file.blocks().nth(which).is_some_and(|block| block.resolved.is_none()),
            _ => true,
        }
    }

    /// The words for an agent: what is left, and only that.
    fn ask_words(&self) -> String {
        let mut out = format!("{}: resolve the conflicts that are left, and leave the ones I resolved as they are.\n", self.told.doing);
        for (at, file) in self.files.iter().enumerate() {
            if file.told.settled.is_some() {
                continue;
            }
            match (&file.read, file.told.kind) {
                (Read::Text { .. }, _) => {
                    for (which, block) in file.blocks().enumerate() {
                        if block.resolved.is_none() {
                            let (from, to) = Self::span(file, which);
                            let _ = writeln!(out, "- {}: conflict {} at lines {from}–{to}", file.told.path, which + 1);
                        }
                    }
                }
                (_, Kind::DeletedThere) => _ = writeln!(out, "- {}: deleted on {}, changed on {}", file.told.path, self.told.theirs, self.told.ours),
                (_, Kind::DeletedHere) => _ = writeln!(out, "- {}: deleted on {}, changed on {}", file.told.path, self.told.ours, self.told.theirs),
                _ => _ = writeln!(out, "- {}", file.told.path),
            }
            let _ = at;
        }
        out.push_str("Then mark each file resolved with git add. Do not continue or abort the operation: I will.");
        out
    }
}

/// The view's pieces, laid out.
struct Laid {
    bar: Rect,
    list: Option<Rect>,
    body: Rect,
}

impl Merge {
    fn laid(&self, area: Rect, scale: f64) -> Laid {
        let px = |n: f64| (n * scale).round() as i32;
        let bar = Rect { height: px(BAR).min(area.height), ..area };
        let below = Rect { y: bottom(bar), height: (bottom(area) - bottom(bar)).max(0), ..area };
        let list = (area.width >= px(640.)).then_some(Rect { width: px(LIST), ..below });
        let body = match list {
            Some(list) => Rect { x: end(list) + px(10.), width: below.width - list.width - px(20.), ..below },
            None => Rect { x: below.x + px(10.), width: below.width - px(20.), ..below },
        };
        Laid { bar, list, body }
    }

    pub(super) fn draw(&mut self, view: View, area: Rect, scale: f64, theme: &Theme, keys: bool, marks: &mut Vec<Mark<'_>>) {
        let scene = self.scene(area, scale, theme, keys, false);
        if let Some(caret) = scene.caret.filter(|_| keys) {
            view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width.max(1) as usize, caret.height.max(1) as usize);
        }
        self.remember(&scene.hits);
        marks.extend(scene.marks);
    }

    pub(super) fn describe(&self, area: Rect, scale: f64, theme: &Theme) -> String {
        let scene = self.scene(area, scale, theme, true, true);
        self.remember(&scene.hits);
        scene.words.unwrap_or_default()
    }

    /// Keeps what was shown, each press with what it is about.
    fn remember(&self, hits: &[(Action, Rect)]) {
        *self.shown.borrow_mut() = hits.iter().map(|&(action, rect)| (action, rect, self.identity(action))).collect();
    }

    /// What a press is about, by its file's path and its block's own text,
    /// not by where they stand in a list that can be made anew.
    fn identity(&self, action: Action) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        let file = |at: usize, hasher: &mut std::hash::DefaultHasher| self.files.get(at).map(|file| file.told.path.hash(hasher));
        let block = |at: usize, which: usize, hasher: &mut std::hash::DefaultHasher| {
            let Some(file) = self.files.get(at) else { return };
            file.told.path.hash(hasher);
            let Some(chosen) = file.blocks().nth(which) else { return };
            // The same text twice in a file is told apart by which of them it is.
            let nth = file.blocks().take(which).filter(|other| other.original == chosen.original).count();
            (&chosen.original, &chosen.ours, &chosen.theirs, nth).hash(hasher);
        };
        match action {
            Action::File(at) | Action::Open(at) | Action::Keep(at) | Action::Delete(at) | Action::WholeOurs(at) | Action::WholeTheirs(at) | Action::UndoFile(at) => {
                file(at, &mut hasher);
                if let Some(file) = self.files.get(at) {
                    (file.told.kind as u8, &file.told.settled).hash(&mut hasher);
                }
            }
            Action::Ours(at, which) | Action::Theirs(at, which) | Action::Both(at, which) | Action::Edit(at, which, _) | Action::Mark(at, which) | Action::Undo(at, which) => {
                block(at, which, &mut hasher);
                // Undo is of a block resolved, the others of one that is not.
                self.files.get(at).and_then(|file| file.blocks().nth(which)).map(|block| block.resolved.is_some()).hash(&mut hasher);
            }
            Action::AskAgent | Action::Continue | Action::More | Action::Cancel | Action::Body => {}
        }
        hasher.finish()
    }

    /// Whether a press at `x`, `y` reaches what was shown there: the same
    /// press, about the same file or block. Nothing is pressed where what
    /// was shown has gone or changed since.
    fn reaches(&self, hit: Option<Action>, x: f64, y: f64) -> bool {
        let shown = self.shown.borrow();
        if shown.is_empty() {
            return true;
        }
        let seen = shown.iter().rev().find(|(_, rect, _)| rect.contains(x, y));
        match (hit, seen) {
            (Some(hit), Some(&(action, _, identity))) => action == hit && identity == self.identity(hit),
            (None, _) => true,
            (Some(_), None) => false,
        }
    }

    pub(super) fn scene(&self, area: Rect, scale: f64, theme: &Theme, keys: bool, words: bool) -> MergeScene {
        let mut scene = MergeScene { words: words.then(String::new), ..MergeScene::default() };
        let laid = self.laid(area, scale);
        let mut d = Draw { p: Paint { marks: &mut scene.marks, scale }, theme, hits: &mut scene.hits, words: &mut scene.words, hover: self.hovering };
        d.p.fill(area, 0., tint(theme.background, 255));
        d.say(format_args!("merge {}", self.told.title), area, &self.told.doing);
        scene.caret = self.body(&mut d, laid.body, keys);
        if let Some(list) = laid.list {
            self.list(&mut d, list);
        }
        self.bar(&mut d, laid.bar);
        scene
    }

    /// The head, as every page's: what is done and how much is left; the
    /// agent's button while anything is, the blue Continue once nothing is;
    /// "…" with the way from one conflict to the next.
    fn bar(&self, d: &mut Draw<'_>, bar: Rect) {
        use crate::app::page::{self as shared, Button, Head, Lit, Main, Part};
        d.p.fill(bar, 0., tint(d.theme.background, 255));
        let (left, all) = self.left();
        let done = left == 0 && all > 0;
        let tag = if done { format!("All {all} resolved") } else { format!("{left} of {all} left") };
        let ink = d.theme.status_label(if done { "done" } else { "blocked" });
        let ask = self.ask_label();
        let plain = [Button::words(&ask)];
        let head = Head {
            name: &self.told.doing,
            tag: Some((&tag, ink)),
            plain: if done { &[] } else { &plain },
            main: done.then(|| Main::new(&self.told.continues)),
            more: true,
            rule: true,
            ..Head::default()
        };
        let laid = shared::head_at(bar, &head, d.p.scale);
        self.folded.set(laid.folded.contains(&Part::Plain(0)));
        let part_of = |action: Option<Action>| match action? {
            Action::AskAgent => Some(Part::Plain(0)),
            Action::Continue => Some(Part::Main),
            Action::More => Some(Part::More),
            _ => None,
        };
        let lit = Lit { hover: part_of(d.hover), ..Lit::default() };
        let mut said = Vec::new();
        shared::head(&mut d.p, &laid, &head, lit, d.theme, &mut |part, r, words| said.push((part, r, words.to_owned())));
        for (part, r, words) in said {
            match part {
                Part::Name => d.say(format_args!("merge doing"), r, &words),
                Part::Tag => d.say(format_args!("merge left"), r, &words),
                Part::Plain(_) => {
                    d.say(format_args!("merge ask"), r, &words);
                    d.hit(Action::AskAgent, r);
                }
                Part::Main => {
                    d.say(format_args!("merge continue"), r, &words);
                    d.hit(Action::Continue, r);
                }
                Part::More => {
                    d.say(format_args!("merge more"), r, "More");
                    d.hit(Action::More, r);
                }
                _ => {}
            }
        }
    }

    /// The agent's button: who resolves the conflicts left.
    fn ask_label(&self) -> String {
        match self.told.agent.as_deref() {
            Some(agent) => format!("Ask {agent} to Resolve the Conflicts"),
            None => "Ask an Agent to Resolve the Conflicts".to_owned(),
        }
    }

    /// What the head's "…" offers: the agent's button where the head had no
    /// room for it, and the way from one conflict left to the next, with
    /// its keys; dim once none is left.
    pub(super) fn offers(&self) -> Vec<super::Offered> {
        use super::{Offer, Offered};
        let option = desktop::window::modifiers::OPTION;
        let none = self.left().0 == 0;
        let mut offers = Vec::new();
        if self.folded.get() && !none {
            offers.push(Offered { title: self.ask_label(), offer: Offer::AskAgent, ticked: None, key: None, rule: false, heading: None, off: false });
        }
        offers.push(Offered { title: "Next Conflict".into(), offer: Offer::NextConflict, ticked: None, key: Some(("\u{f701}", option)), rule: !offers.is_empty(), heading: None, off: none });
        offers.push(Offered { title: "Previous Conflict".into(), offer: Offer::PreviousConflict, ticked: None, key: Some(("\u{f700}", option)), rule: false, heading: None, off: none });
        offers
    }

    /// The words for the agent, as the head's button gives them.
    pub(super) fn asked(&self) -> String {
        self.ask_words()
    }

    /// The conflict after the one the keys are at, or the one before, as
    /// ⌥↓ and ⌥↑ go.
    pub(super) fn go_to(&mut self, back: bool) {
        self.step(back);
    }

    fn list(&self, d: &mut Draw<'_>, list: Rect) {
        let c = d.theme.chrome;
        d.p.fill(list, 0., tint(d.theme.plane(0), 0xff));
        d.p.fill(Rect { x: end(list) - d.px(1.).max(1), width: d.px(1.).max(1), ..list }, 0., d.theme.edge());
        let mut y = list.y + d.px(10.);
        let groups: [(&str, bool); 2] = [("In conflict", false), ("Resolved", true)];
        let mut first = true;
        for (title, resolved) in groups {
            let rows: Vec<usize> = (0..self.files.len()).filter(|&at| (self.files[at].left().0 == 0) == resolved).collect();
            // A group with no file in it is not there.
            if rows.is_empty() {
                continue;
            }
            if !first {
                y += d.px(14.);
            }
            first = false;
            let head = Rect { x: list.x + d.px(12.), y, width: list.width - d.px(24.), height: d.px(18.) };
            let tw = d.wide(Style::Strong, title);
            d.p.text(Rect { width: tw, ..head }, title, Style::Strong, Align::Start, c.label);
            d.p.text(Rect { x: head.x + tw + d.px(6.), width: d.px(40.), ..head }, &rows.len().to_string(), Style::Message, Align::Start, c.tertiary);
            y += d.px(26.);
            for at in rows {
                let file = &self.files[at];
                let row = Rect { x: list.x + d.px(6.), y, width: list.width - d.px(12.), height: d.px(ROW) };
                if self.at.0 == at {
                    d.p.fill(row, 6., tint(c.label, 0x16));
                } else if d.hover == Some(Action::File(at)) {
                    d.p.fill(row, 6., d.theme.over());
                }
                let (mark, ink) = if resolved { ("✓", c.status[3]) } else { ("U", c.status[4]) };
                d.p.text(Rect { x: row.x + d.px(6.), width: d.px(12.), ..row }, mark, Style::Letter, Align::Center, ink);
                let (left, all) = file.left();
                let end_words = if resolved {
                    match (file.resolved_count(), &file.told.settled) {
                        // Resolved block by block here: how many.
                        (1, _) => "1 block".to_owned(),
                        (count @ 2.., _) => format!("{count} blocks"),
                        (_, Some((how, _))) => lower(how),
                        (_, None) => "resolved".into(),
                    }
                } else if all > 1 {
                    format!("{left} of {all} left")
                } else {
                    format!("{left} left")
                };
                let ew = d.wide(Style::Message, &end_words);
                d.p.text(Rect { x: end(row) - ew - d.px(6.), width: ew, ..row }, &end_words, Style::Message, Align::Start, if resolved { c.tertiary } else { [0xf5, 0xb9, 0x61] });
                let name = file.told.path.rsplit('/').next().unwrap_or(&file.told.path);
                let room = (end(row) - ew - d.px(12.) - (row.x + d.px(24.))).max(0);
                let name = cut(Style::Message, name, f64::from(room) / d.p.scale);
                d.p.text(Rect { x: row.x + d.px(24.), width: room, ..row }, &name, Style::Message, Align::Start, c.label);
                d.say(format_args!("merge file {at}"), row, &format!("{} {} | {end_words}", mark, file.told.path));
                d.hit(Action::File(at), row);
                y += d.px(ROW);
            }
        }
        if let Some(clean) = self.clean.filter(|clean| *clean > 0) {
            let words = if clean == 1 { "1 file merged without a conflict".to_owned() } else { format!("{clean} files merged without a conflict") };
            let rect = Rect { x: list.x + d.px(12.), y: y + d.px(13.), width: list.width - d.px(24.), height: d.px(18.) };
            d.p.text(rect, &words, Style::Message, Align::Start, c.tertiary);
            d.say(format_args!("merge clean"), rect, &words);
        }
    }

    /// Every file in conflict, one under the other.
    fn body(&self, d: &mut Draw<'_>, body: Rect, keys: bool) -> Option<Rect> {
        let c = d.theme.chrome;
        d.p.marks.push(Mark::Clip(Some(body)));
        let mut y = body.y + d.px(10.) - (self.top * d.p.scale).round() as i32;
        let mut caret = None;
        let mut heights = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let top = y;
            let head = Rect { x: body.x, y, width: body.width, height: d.px(HEAD) };
            d.p.fill(head, 7., tint(d.theme.plane(1), 0xff));
            look::edge(&mut d.p, head, 7., d.theme.edge());
            let (left, blocks) = file.left();
            let mut x = head.x + d.px(10.);
            let (mark, ink) = if left == 0 { ("✓", c.status[3]) } else { ("U", c.status[4]) };
            d.p.text(Rect { x, width: d.px(12.), ..head }, mark, Style::Letter, Align::Center, ink);
            x += d.px(20.);
            let path = crate::app::text_field::visible(&file.told.path);
            let pw = d.wide(Style::Mono, &path).min(head.width / 2);
            d.p.text(Rect { x, width: pw, ..head }, &path, Style::Mono, Align::Start, c.label);
            x += pw + d.px(10.);
            let state = match (&file.told.settled, file.told.kind, &file.read) {
                (Some(_), _, Read::Text { .. }) if file.resolved_count() > 1 => format!("all {} resolved", file.resolved_count()),
                (Some((how, _)), _, _) => lower(how),
                (_, Kind::DeletedThere, _) => format!("deleted on {}", self.told.theirs),
                (_, Kind::DeletedHere, _) => format!("deleted on {}", self.told.ours),
                (_, Kind::BothDeleted, _) => "deleted on both sides".into(),
                (_, _, Read::Text { .. }) if blocks > 1 => format!("{left} of {blocks} left"),
                (_, _, Read::Text { .. }) => format!("{left} left"),
                (_, _, Read::Waiting) => "Reading…".into(),
                (_, _, Read::Not(_)) => "cannot be merged by blocks".into(),
            };
            let sw = d.wide(Style::Message, &state);
            d.p.text(Rect { x, width: sw, ..head }, &state, Style::Message, Align::Start, if left == 0 { c.tertiary } else { [0xf5, 0xb9, 0x61] });
            let mut right = end(head) - d.px(8.);
            let (bh, by) = (d.px(22.), head.y + (head.height - d.px(22.)) / 2);
            let small = move |x: i32, width: i32| Rect { x, y: by, width, height: bh };
            let mut buttons: Vec<(Action, String, String)> = Vec::new();
            match (&file.told.settled, file.told.kind, &file.read) {
                (Some((_, true)), _, _) => buttons.push((Action::UndoFile(at), format!("undo-file {at}"), "Undo".into())),
                (Some(_), _, _) => {}
                (None, Kind::DeletedThere | Kind::DeletedHere, _) => {
                    buttons.push((Action::Delete(at), format!("delete {at}"), "Delete It".into()));
                    buttons.push((Action::Keep(at), format!("keep {at}"), "Keep the File".into()));
                }
                (None, Kind::BothDeleted, _) => buttons.push((Action::Delete(at), format!("delete {at}"), "Delete It".into())),
                (None, _, Read::Not(_)) => {
                    buttons.push((Action::WholeTheirs(at), format!("whole-theirs {at}"), format!("Take {}", cut(Style::Quiet, &self.told.theirs, 140.))));
                    buttons.push((Action::WholeOurs(at), format!("whole-ours {at}"), format!("Take {}", cut(Style::Quiet, &self.told.ours, 140.))));
                }
                _ => {}
            }
            if file.told.kind != Kind::DeletedHere && file.told.kind != Kind::BothDeleted {
                buttons.push((Action::Open(at), format!("open-file {at}"), "Open File".into()));
            }
            for (action, what, label) in buttons.iter().rev().rev() {
                let width = look::button_wide(label, false, d.p.scale) - d.px(6.);
                right -= width;
                // What opens or takes back is bare; what settles has a face.
                let kind = if matches!(action, Action::Open(_) | Action::UndoFile(_)) { Look::Quiet } else { Look::Plain };
                d.button(*action, what, small(right, width), label, None, None, kind);
                right -= d.px(6.);
            }
            d.say(format_args!("merge head {at}"), head, &format!("{} {state}", file.told.path));
            // One gap between every card: a file's head, its blocks, the next file.
            y += d.px(HEAD + GAP);
            if let Some(problem) = file.problem {
                let rect = Rect { x: body.x + d.px(10.), y, width: body.width - d.px(20.), height: d.px(22.) };
                d.p.text(rect, problem, Style::Message, Align::Start, d.theme.status_label("error"));
                d.say(format_args!("merge problem {at}"), rect, problem);
                y += d.px(26.);
            }
            if let Read::Not(why) = &file.read
                && !why.is_empty()
            {
                let rect = Rect { x: body.x + d.px(10.), y, width: body.width - d.px(20.), height: d.px(22.) };
                d.p.text(rect, why, Style::Message, Align::Start, c.tertiary);
                d.say(format_args!("merge not {at}"), rect, why);
                y += d.px(28.);
            }
            if file.told.settled.is_none()
                && let Read::Text { .. } = &file.read
            {
                for (which, block) in file.blocks().enumerate() {
                    let (from, to) = Self::span(file, which);
                    let place = if from == to { format!("line {from}") } else { format!("lines {from}–{to}") };
                    match &block.resolved {
                        Some(how) => {
                            let row = Rect { x: body.x, y, width: body.width, height: d.px(DONE) };
                            look::edge(&mut d.p, row, 7., d.theme.edge());
                            d.p.sized(Rect { x: row.x + d.px(10.), width: d.px(14.), ..row }, Icon::Check, 12., c.status[3]);
                            let words = format!("Conflict {} · {place} · {}", which + 1, how.words());
                            d.p.text(Rect { x: row.x + d.px(30.), width: row.width - d.px(100.), ..row }, &words, Style::Message, Align::Start, c.secondary);
                            let width = look::button_wide("Undo", false, d.p.scale) - d.px(6.);
                            let undo = Rect { x: end(row) - width - d.px(6.), y: row.y + (row.height - d.px(22.)) / 2, width, height: d.px(22.) };
                            d.button(Action::Undo(at, which), &format!("undo {at} {which}"), undo, "Undo", None, None, Look::Quiet);
                            d.say(format_args!("merge done-block {at} {which}"), row, &words);
                            heights.push((at, Some(which), f64::from(y - body.y) / d.p.scale + self.top));
                            y += d.px(DONE + GAP);
                        }
                        None => {
                            heights.push((at, Some(which), f64::from(y - body.y) / d.p.scale + self.top));
                            let (height, at_caret) = self.block(d, body, y, at, which, block, &place, keys);
                            if at_caret.is_some() {
                                caret = at_caret;
                            }
                            y += height + d.px(GAP);
                        }
                    }
                }
            }
            heights.push((at, None, f64::from(top - body.y) / d.p.scale + self.top));
        }
        heights.push((usize::MAX, None, f64::from(y - body.y) / d.p.scale + self.top));
        *self.heights.borrow_mut() = heights;
        d.p.marks.push(Mark::Clip(None));
        caret
    }

    /// An open block: its head with the three ways and the two sides, each
    /// with Edit; while its lines are typed in, the field with Cancel and
    /// Mark Resolved. Gives back its height, and the caret.
    #[allow(clippy::too_many_arguments)]
    fn block(&self, d: &mut Draw<'_>, body: Rect, y: i32, at: usize, which: usize, block: &Block, place: &str, keys: bool) -> (i32, Option<Rect>) {
        let c = d.theme.chrome;
        let current = self.at == (at, which);
        let editing = self.editing.as_ref().filter(|(f, b, _)| (*f, *b) == (at, which));
        let ours = Self::lines(&block.ours);
        let theirs = Self::lines(&block.theirs);
        let line = d.px(LINE);
        let label = d.px(24.);
        let field_height = editing.map(|(_, _, editor)| editor.height(body.width - d.px(60.), d.p.scale).clamp(line, line * 14));
        // Writing: the field, and under it Cancel and Mark Resolved.
        let answers = d.px(10. + 24. + 10.);
        let sides_height = match field_height {
            Some(height) => label + height + answers,
            None => 2 * d.px(ABOVE + TAG + BELOW) + line * (ours.len().max(1) + theirs.len().max(1)) as i32,
        };
        // Its edges are round what it holds.
        let height = d.px(OPEN + 2.) + sides_height;
        let card = Rect { x: body.x, y, width: body.width, height };
        d.p.fill(card, 8., tint(d.theme.plane(1), 0xff));
        look::edge(&mut d.p, card, 8., if current { tint(d.theme.accent(), 0xa0) } else { d.theme.strong_edge() });
        // Its head.
        let head = Rect { y: card.y + d.px(1.), height: d.px(OPEN), ..card };
        let title = format!("Conflict {}", which + 1);
        let tw = d.wide(Style::Strong, &title);
        d.p.text(Rect { x: head.x + d.px(10.), width: tw, ..head }, &title, Style::Strong, Align::Start, c.label);
        d.p.text(Rect { x: head.x + d.px(16.) + tw, width: d.px(160.), ..head }, &format!("· {place}"), Style::Message, Align::Start, c.tertiary);
        let mut right = end(head) - d.px(8.);
        let (bh, by) = (d.px(22.), head.y + (head.height - d.px(22.)) / 2);
        let small = move |x: i32, width: i32| Rect { x, y: by, width, height: bh };
        for (action, what, label) in [(Action::Both(at, which), "both", "Take Both"), (Action::Theirs(at, which), "theirs", "Take Theirs"), (Action::Ours(at, which), "ours", "Take Ours")] {
            let width = look::button_wide(label, false, d.p.scale) - d.px(6.);
            right -= width;
            d.button(action, &format!("{what} {at} {which}"), small(right, width), label, None, None, Look::Plain);
            right -= d.px(6.);
        }
        d.say(format_args!("merge block {at} {which}"), head, &format!("{title} · {place}{}", if current { " | current" } else { "" }));
        let mut y = bottom(head);
        let mut caret = None;
        let blue = d.theme.accent();
        let teal = [0x2f, 0xb5, 0xa0];
        if let Some((_, _, editor)) = editing {
            let rect = Rect { x: card.x + d.px(1.), y, width: card.width - d.px(2.), height: label };
            d.p.text(Rect { x: rect.x + d.px(10.), ..rect }, "Your lines", Style::Message, Align::Start, c.secondary);
            y += label;
            let field = Rect { x: card.x + d.px(10.), y, width: card.width - d.px(20.), height: field_height.unwrap_or(line * 2) };
            d.p.fill(field, 6., tint(d.theme.plane(0), 0xff));
            look::ring(&mut d.p, field, 6., d.theme);
            look::edge(&mut d.p, field, 6., tint(d.theme.accent(), 0xff));
            let inner = Rect { x: field.x + d.px(6.), width: field.width - d.px(12.), ..field };
            let at_caret = editor.draw_focused(&mut d.p, inner, d.theme, "Write the lines this block becomes", keys);
            caret = keys.then_some(at_caret);
            d.say(format_args!("merge field {at} {which}"), field, &crate::app::text_field::visible(&editor.field.value.replace('\n', "⏎")));
            d.hit(Action::Body, field);
            // Mark Resolved, the one blue while the lines are typed; Cancel
            // puts the block back, as Esc does.
            let row_y = bottom(field) + d.px(10.);
            let mut right = end(card) - d.px(10.);
            for (action, what, label, kind) in [(Action::Mark(at, which), "mark", "Mark Resolved", Look::Main), (Action::Cancel, "cancel", "Cancel", Look::Plain)] {
                let width = look::button_wide(label, false, d.p.scale) - d.px(6.);
                right -= width;
                let rect = Rect { x: right, y: row_y, width, height: d.px(24.) };
                d.button(action, &format!("{what} {at} {which}"), rect, label, None, None, kind);
                right -= d.px(8.);
            }
        } else {
            for (theirs, lines, name, ink) in [(false, &ours, &self.told.ours, blue), (true, &theirs, &self.told.theirs, teal)] {
                let count = lines.len().max(1) as i32;
                let side = Rect { x: card.x + d.px(1.), y, width: card.width - d.px(2.), height: d.px(ABOVE + TAG + BELOW) + line * count };
                let (tag, first) = (Rect { y: side.y + d.px(ABOVE), height: d.px(TAG), ..side }, side.y + d.px(ABOVE + TAG));
                d.p.fill(side, 0., tint(ink, 0x1a));
                d.p.fill(Rect { width: d.px(3.), ..side }, 0., tint(ink, 0xff));
                let words = format!("{} · {}", if theirs { "Theirs" } else { "Ours" }, crate::app::text_field::visible(name));
                // On a dark look the label is lighter than its edge, as a
                // link is, so it reads on the side's tint.
                let named = match (d.theme.is_dark(), theirs) {
                    (false, _) => ink,
                    (true, false) => look::link_ink(d.theme),
                    (true, true) => [0x57, 0xd3, 0xb4],
                };
                d.p.text(Rect { x: side.x + d.px(12.), ..tag }, &words, Style::Message, Align::Start, named);
                for (n, text) in lines.iter().enumerate() {
                    let row = Rect { x: side.x + d.px(12.), y: first + n as i32 * line, width: side.width - d.px(24.), height: line };
                    crate::app::files::syntax::draw(&mut d.p, d.theme, row, text, crate::app::files::syntax::language(&self.files[at].told.path));
                }
                if lines.is_empty() {
                    let row = Rect { x: side.x + d.px(12.), y: first, width: side.width - d.px(24.), height: line };
                    d.p.text(row, "(no lines)", Style::Message, Align::Start, c.tertiary);
                }
                let which_side = if theirs { "theirs" } else { "ours" };
                d.say(format_args!("merge side {at} {which} {which_side}"), side, &format!("{words} | {}", lines.join("⏎")));
                // The whole side is pressed to write its lines; Edit says so.
                d.hit(Action::Edit(at, which, theirs), side);
                let edit_w = d.wide(Style::Message, "Edit") + d.px(10.);
                let edit = Rect { x: end(side) - edit_w - d.px(6.), width: edit_w, ..tag };
                let over = d.hover == Some(Action::Edit(at, which, theirs));
                d.p.text(edit, "Edit", Style::Message, Align::Center, if over { c.label } else { c.secondary });
                d.say(format_args!("merge edit {at} {which} {which_side}"), edit, "Edit");
                y += side.height;
            }
        }
        (height, caret)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn input(&mut self, view: View, event: &Event, area: Rect, scale: f64, theme: &Theme, connection: &Connection, home: &Home) -> Done {
        if let Some(step) = self.pending() {
            view.request_frame();
            return Done::Step(step);
        }
        let laid = self.laid(area, scale);
        match event {
            Event::Scroll(scroll) if laid.body.contains(scroll.x, scroll.y) => {
                self.top = (self.top - if scroll.precise { scroll.dy } else { scroll.dy * 54. }).max(0.);
                let most = self.heights.borrow().last().map_or(0., |&(_, _, y)| y) - f64::from(laid.body.height) / scale + 40.;
                self.top = self.top.min(most.max(0.));
                view.request_frame();
                Done::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                let held = key.modifiers;
                if let Some((_, _, editor)) = &mut self.editing {
                    if key.code == 0x35 && !key.composing {
                        self.editing = None;
                    } else {
                        let field = Rect { width: laid.body.width - (60. * scale) as i32, ..laid.body };
                        editor.key(view, key, field, scale);
                    }
                    view.request_frame();
                    return Done::Stay;
                }
                if held & modifiers::OPTION != 0 && matches!(key.code, 0x7d | 0x7e) {
                    self.step(key.code == 0x7e);
                    view.request_frame();
                    return Done::Stay;
                }
                if key.code == 0x35 {
                    return Done::Close;
                }
                Done::Stay
            }
            Event::Text(text) | Event::Paste(text) => {
                if let Some((_, _, editor)) = &mut self.editing {
                    editor.insert(text);
                    view.request_frame();
                }
                Done::Stay
            }
            Event::Marked { text, selected } => {
                if let Some((_, _, editor)) = &mut self.editing {
                    editor.field.composing.clone_from(text);
                    editor.field.composing_cursor = *selected;
                    view.request_frame();
                }
                Done::Stay
            }
            Event::Copy => {
                if let Some(text) = self.editing.as_ref().and_then(|(_, _, editor)| editor.field.selected_text()) {
                    let _ = view.set_pasteboard_text(text);
                }
                Done::Stay
            }
            Event::Command(number) if Command::numbered(*number) == Some(Command::SelectAll) => {
                if let Some((_, _, editor)) = &mut self.editing {
                    editor.select_all();
                    view.request_frame();
                }
                Done::Stay
            }
            Event::Mouse(mouse) => {
                let scene = self.scene(area, scale, theme, true, false);
                let hit = scene.hits.iter().rev().find(|(_, rect)| rect.contains(mouse.x, mouse.y)).map(|&(action, _)| action);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match hit {
                            Some(Action::Body | Action::Edit(..)) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        if std::mem::replace(&mut self.hovering, hit) != hit {
                            view.request_frame();
                        }
                        Done::Stay
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        // The head's "…" opens on the press, as every menu.
                        if hit == Some(Action::More)
                            && let Some(&(_, under)) = scene.hits.iter().find(|(action, _)| *action == Action::More)
                        {
                            self.pressed = None;
                            view.request_frame();
                            return Done::Menu(under);
                        }
                        self.pressed = hit;
                        if let (Some(Action::Body), Some((_, _, editor))) = (hit, &mut self.editing)
                            && let Some(&(_, field)) = scene.hits.iter().find(|(action, _)| *action == Action::Body)
                        {
                            editor.mouse(mouse, Rect { x: field.x + (6. * scale) as i32, width: field.width - (12. * scale) as i32, ..field }, scale);
                        }
                        Done::Stay
                    }
                    MouseKind::Up if mouse.button == 0 => {
                        let same = self.pressed.take() == hit;
                        view.request_frame();
                        // What was shown under the press has gone or changed
                        // since it was drawn: nothing is done, and the view
                        // shows the files as they are now.
                        let acts = !matches!(hit, Some(Action::AskAgent | Action::More | Action::Cancel | Action::File(_) | Action::Open(_) | Action::Body));
                        if acts && !self.reaches(hit, mouse.x, mouse.y) {
                            return Done::Stay;
                        }
                        match hit.filter(|_| same) {
                            Some(action) => self.act(view, action, connection, home),
                            None => Done::Stay,
                        }
                    }
                    _ => Done::Stay,
                }
            }
            Event::Left => {
                self.hovering = None;
                Done::Stay
            }
            _ => Done::Stay,
        }
    }

    /// The next block left, or the one before.
    fn step(&mut self, back: bool) {
        let order: Vec<(usize, usize)> = self.order().into_iter().filter(|&(f, b)| self.unresolved(f, b)).collect();
        if order.is_empty() {
            return;
        }
        let here = order.iter().position(|&spot| spot == self.at);
        let next = match (here, back) {
            (Some(at), false) => order[(at + 1) % order.len()],
            (Some(at), true) => order[(at + order.len() - 1) % order.len()],
            (None, _) => order[0],
        };
        self.at = next;
        let empty = self.files.get(next.0).is_some_and(|file| file.blocks().count() == 0);
        let y = self.heights.borrow().iter().find(|&&(f, b, _)| f == next.0 && (b == Some(next.1) || empty && b.is_none())).map(|&(_, _, y)| y);
        if let Some(y) = y {
            self.top = (y - 60.).max(0.);
        }
    }

    fn act(&mut self, view: View, action: Action, connection: &Connection, home: &Home) -> Done {
        let path = |me: &Self, at: usize| me.files.get(at).map(|file| file.told.path.clone()).unwrap_or_default();
        match action {
            Action::AskAgent => return Done::Ask(self.ask_words()),
            Action::Continue => return Done::Step(Step::Continue),
            Action::More => {}
            Action::Cancel => self.editing = None,
            Action::File(at) => {
                self.at = (at, 0);
                let y = self.heights.borrow().iter().find(|&&(f, b, _)| f == at && b.is_none()).map(|&(_, _, y)| y);
                if let Some(y) = y {
                    self.top = y.max(0.);
                }
            }
            Action::Open(at) => return Done::File(path(self, at)),
            Action::Ours(at, which) => self.resolve(view, connection, home, at, which, Some(How::Ours)),
            Action::Theirs(at, which) => self.resolve(view, connection, home, at, which, Some(How::Theirs)),
            Action::Both(at, which) => self.resolve(view, connection, home, at, which, Some(How::Both)),
            Action::Edit(at, which, theirs) => {
                let text = self.files.get(at).and_then(|file| file.blocks().nth(which)).map(|block| if theirs { block.theirs.clone() } else { block.ours.clone() }).unwrap_or_default();
                self.editing = Some((at, which, multiline::Editor::code(text.strip_suffix('\n').unwrap_or(&text).to_owned())));
                self.typed = self.identity(Action::Mark(at, which));
                self.at = (at, which);
            }
            Action::Mark(at, which) => {
                // The lines typed are for the block they were typed in.
                if self.editing.as_ref().is_none_or(|(f, b, _)| (*f, *b) != (at, which)) || self.identity(Action::Mark(at, which)) != self.typed {
                    return Done::Stay;
                }
                let Some((_, _, editor)) = self.editing.take() else { return Done::Stay };
                let mut text = editor.field.value;
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                self.resolve(view, connection, home, at, which, Some(How::Written(text)));
            }
            Action::Undo(at, which) => self.resolve(view, connection, home, at, which, None),
            Action::Keep(at) => return Done::Step(Step::Settle { path: path(self, at), how: "keep" }),
            Action::Delete(at) => return Done::Step(Step::Settle { path: path(self, at), how: "delete" }),
            Action::WholeOurs(at) => return Done::Step(Step::Settle { path: path(self, at), how: "ours" }),
            Action::WholeTheirs(at) => return Done::Step(Step::Settle { path: path(self, at), how: "theirs" }),
            Action::UndoFile(at) => return Done::Step(Step::Settle { path: path(self, at), how: "undo" }),
            Action::Body => {}
        }
        if let Some(step) = self.pending() {
            return Done::Step(step);
        }
        Done::Stay
    }
}

#[derive(Default)]
pub(super) struct MergeScene {
    hits: Vec<(Action, Rect)>,
    marks: Vec<Mark<'static>>,
    words: Option<String>,
    caret: Option<Rect>,
}

struct Draw<'a> {
    p: Paint<'a, 'static>,
    theme: &'a Theme,
    hits: &'a mut Vec<(Action, Rect)>,
    words: &'a mut Option<String>,
    hover: Option<Action>,
}

impl Draw<'_> {
    fn px(&self, points: f64) -> i32 {
        self.p.px(points)
    }

    fn wide(&self, style: Style, text: &str) -> i32 {
        (style.wide(text) * self.p.scale).ceil() as i32 + 1
    }

    fn hit(&mut self, action: Action, rect: Rect) {
        if rect.width > 0 && rect.height > 0 {
            self.hits.push((action, rect));
        }
    }

    fn say(&mut self, what: std::fmt::Arguments<'_>, rect: Rect, words: &str) {
        if let Some(out) = self.words {
            let _ = writeln!(out, "{what} {rect} {words}");
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, action: Action, what: &str, rect: Rect, label: &str, icon: Option<Icon>, key: Option<&str>, kind: Look) {
        let state = State { hover: self.hover == Some(action), ..State::REST };
        match key {
            None => look::button(&mut self.p, rect, label, icon, kind, state, self.theme),
            Some(key) => {
                look::button(&mut self.p, rect, "", None, kind, state, self.theme);
                let c = self.theme.chrome;
                let caps = look::caps_wide(&[key], look::Cap::Small, self.p.scale);
                let words = self.wide(Style::Quiet, label);
                let icon_w = if icon.is_some() { self.px(18.) } else { 0 };
                let x = rect.x + (rect.width - icon_w - words - self.px(6.) - caps) / 2;
                if let Some(icon) = icon {
                    self.p.sized(Rect { x, width: self.px(14.), ..rect }, icon, 13., c.secondary);
                }
                self.p.text(Rect { x: x + icon_w, width: words, ..rect }, label, Style::Quiet, Align::Start, c.label);
                let at = x + icon_w + words + self.px(6.) + caps;
                look::caps(&mut self.p, at, rect.y + rect.height / 2, &[key], self.theme);
            }
        }
        self.say(format_args!("merge {what}"), rect, label);
        self.hit(action, rect);
    }
}



impl Merge {
    /// Steps to hand to the window, in order.
    pub(super) fn pending(&mut self) -> Option<Step> {
        (!self.pending.is_empty()).then(|| self.pending.remove(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press lands on what was drawn: where the list of files was made
    /// anew between the frame and the press (the Core told the operation
    /// again in another order), the same-numbered block of another file is
    /// not resolved: nothing is pressed, and the view is drawn as it is.
    #[test]
    fn a_press_resolves_only_the_block_that_was_drawn_under_it() {
        let told = |paths: &[&str]| Told {
            doing: "Merging main".into(),
            title: "Merge of main".into(),
            continues: "Continue Merge".into(),
            ours: "topic".into(),
            theirs: "main".into(),
            files: paths.iter().map(|path| ToldFile { path: (*path).into(), kind: Kind::BothChanged, settled: None, by_lines: false }).collect(),
            agent: None,
        };
        let text = |side: &str| format!("one\n<<<<<<< HEAD\n{side} ours\n=======\n{side} theirs\n>>>>>>> main\n");
        let mut merge = Merge::new(told(&["a.rs", "b.rs"]));
        for file in &mut merge.files {
            let side = file.told.path.clone();
            file.read = Read::Text { segments: parse(&text(&side)), revision: [0; 32] };
        }
        let area = Rect { x: 0, y: 0, width: 1600, height: 1000 };
        let theme = crate::app::theme::OLED;
        let drawn = merge.describe(area, 1., &theme);
        let take = |merge: &Merge| merge.scene(area, 1., &theme, true, false).hits.iter().find(|(action, _)| *action == Action::Ours(0, 0)).map(|&(_, rect)| rect).unwrap();
        let rect = take(&merge);
        let (x, y) = (f64::from(rect.x + rect.width / 2), f64::from(rect.y + rect.height / 2));
        assert!(drawn.contains("merge ours 0 0 "), "{drawn}");
        assert!(merge.reaches(Some(Action::Ours(0, 0)), x, y), "as drawn, it is pressed");
        // The Core tells the operation again, b.rs first; no frame since.
        merge.files.reverse();
        merge.told = told(&["b.rs", "a.rs"]);
        let now = merge.scene(area, 1., &theme, true, false).hits.iter().rev().find(|(_, r)| r.contains(x, y)).map(|&(action, _)| action);
        assert_eq!(now, Some(Action::Ours(0, 0)), "the same place is b.rs's block now");
        assert!(!merge.reaches(now, x, y), "b.rs was not drawn there: nothing is pressed");
        // Drawn again, the press reaches b.rs as shown.
        merge.describe(area, 1., &theme);
        assert!(merge.reaches(now, x, y));
        // A block written anew in its place is another block.
        if let Read::Text { segments, .. } = &mut merge.files[0].read {
            *segments = parse(&text("b changed"));
        }
        assert!(!merge.reaches(now, x, y));
    }

    /// The head says what is merged and how many conflicts are left, with
    /// the agent's button and "…", which goes from one conflict to the next
    /// by ⌥↓ and ⌥↑; once none is left Continue Merge is its one blue, and
    /// those rows are dim. Each side has its Edit, and lines being written
    /// have Cancel and Mark Resolved, with no sentence under the block.
    #[test]
    fn the_head_says_how_many_are_left_and_continue_is_its_blue_once_none_is() {
        let told = Told {
            doing: "Merging origin/main".into(),
            title: "Merge of origin/main".into(),
            continues: "Continue Merge".into(),
            ours: "ms/retry-backoff".into(),
            theirs: "origin/main".into(),
            files: vec![ToldFile { path: "src/draw.rs".into(), kind: Kind::BothChanged, settled: None, by_lines: false }],
            agent: None,
        };
        let text = "one\n<<<<<<< HEAD\nours a\n=======\ntheirs a\n>>>>>>> origin/main\ntwo\n<<<<<<< HEAD\nours b\n=======\ntheirs b\n>>>>>>> origin/main\n";
        let mut merge = Merge::new(told);
        merge.files[0].read = Read::Text { segments: parse(text), revision: [0; 32] };
        let area = Rect { x: 0, y: 0, width: 2400, height: 1600 };
        let theme = crate::app::theme::OLED;
        let said = |words: &str, what: &str| words.lines().find_map(|line| Some(line.strip_prefix(what)?.strip_prefix(' ')?.splitn(5, ' ').nth(4)?.to_owned()));
        let words = merge.describe(area, 2., &theme);
        assert_eq!(said(&words, "merge doing").as_deref(), Some("Merging origin/main"), "{words}");
        assert_eq!(said(&words, "merge left").as_deref(), Some("2 of 2 left"), "{words}");
        assert_eq!(said(&words, "merge ask").as_deref(), Some("Ask an Agent to Resolve the Conflicts"), "{words}");
        assert_eq!(said(&words, "merge more").as_deref(), Some("More"), "{words}");
        assert!(said(&words, "merge continue").is_none() && !words.contains("merge next ") && !words.contains("merge previous "), "{words}");
        for side in ["ours", "theirs"] {
            assert_eq!(said(&words, &format!("merge edit 0 1 {side}")).as_deref(), Some("Edit"), "{words}");
        }
        assert!(!words.contains("merge foot") && !words.contains("Mark resolved"), "{words}");
        let option = desktop::window::modifiers::OPTION;
        let rows = |merge: &Merge| merge.offers().into_iter().map(|offered| (offered.title, offered.key, offered.off)).collect::<Vec<_>>();
        assert_eq!(rows(&merge), [("Next Conflict".to_owned(), Some(("\u{f701}", option)), false), ("Previous Conflict".to_owned(), Some(("\u{f700}", option)), false)]);
        // Lines written for the second block: Cancel and Mark Resolved.
        merge.editing = Some((0, 1, multiline::Editor::code("ours b".into())));
        merge.typed = merge.identity(Action::Mark(0, 1));
        let words = merge.describe(area, 2., &theme);
        assert_eq!(said(&words, "merge field 0 1").as_deref(), Some("ours b"), "{words}");
        assert_eq!((said(&words, "merge cancel 0 1").as_deref(), said(&words, "merge mark 0 1").as_deref()), (Some("Cancel"), Some("Mark Resolved")), "{words}");
        // None left: the tag says so, and Continue Merge takes the agent's place.
        merge.editing = None;
        if let Read::Text { segments, .. } = &mut merge.files[0].read {
            for segment in segments.iter_mut() {
                if let Segment::Block(block) = segment {
                    block.resolved = Some(How::Ours);
                }
            }
        }
        let words = merge.describe(area, 2., &theme);
        assert_eq!(said(&words, "merge left").as_deref(), Some("All 2 resolved"), "{words}");
        assert_eq!(said(&words, "merge continue").as_deref(), Some("Continue Merge"), "{words}");
        assert!(said(&words, "merge ask").is_none(), "{words}");
        assert!(rows(&merge).iter().all(|(_, _, off)| *off), "{:?}", rows(&merge));
    }

    #[test]
    fn a_block_written_and_read_again_is_still_one_of_all_there_were() {
        let told = Told {
            doing: "Merging origin/main".into(),
            title: "Merge of origin/main".into(),
            continues: "Continue Merge".into(),
            ours: "ms/retry-backoff".into(),
            theirs: "origin/main".into(),
            files: vec![ToldFile { path: "src/draw.rs".into(), kind: Kind::BothChanged, settled: None, by_lines: false }],
            agent: None,
        };
        let mut merge = Merge::new(told);
        let area = Rect { x: 0, y: 0, width: 2400, height: 1600 };
        let theme = crate::app::theme::OLED;
        let said = |merge: &Merge, what: &str| {
            let words = merge.describe(area, 2., &theme);
            words.lines().find_map(|line| Some(line.strip_prefix(what)?.strip_prefix(' ')?.splitn(5, ' ').nth(4)?.to_owned())).unwrap_or_else(|| panic!("no {what} in {words}"))
        };
        let two = "one\n<<<<<<< HEAD\nours a\n=======\ntheirs a\n>>>>>>> origin/main\ntwo\n<<<<<<< HEAD\nours b\n=======\ntheirs b\n>>>>>>> origin/main\n";
        merge.files[0].was_read(Read::Text { segments: parse(two), revision: [0; 32] });
        assert_eq!(said(&merge, "merge left"), "2 of 2 left");
        // The first block was taken and written; read again, the file has
        // one block, of the two there were.
        let one = "one\nours a\ntwo\n<<<<<<< HEAD\nours b\n=======\ntheirs b\n>>>>>>> origin/main\n";
        merge.files[0].was_read(Read::Text { segments: parse(one), revision: [1; 32] });
        assert_eq!(said(&merge, "merge left"), "1 of 2 left");
        assert_eq!(said(&merge, "merge head 0"), "src/draw.rs 1 of 2 left");
        // Git has it settled, and it is read again with none.
        merge.files[0].told.settled = Some(("Resolved".into(), true));
        merge.files[0].told.by_lines = true;
        merge.files[0].was_read(Read::Text { segments: parse("one\nours a\ntwo\nours b\n"), revision: [2; 32] });
        assert_eq!(said(&merge, "merge left"), "All 2 resolved");
        assert_eq!(said(&merge, "merge head 0"), "src/draw.rs all 2 resolved");
        assert_eq!(said(&merge, "merge file 0"), "✓ src/draw.rs | 2 blocks");
        // A whole side taken says so, however many blocks it had.
        merge.files[0].told = ToldFile { path: "src/draw.rs".into(), kind: Kind::BothChanged, settled: Some(("Took origin/main".into(), true)), by_lines: false };
        assert_eq!(said(&merge, "merge head 0"), "src/draw.rs took origin/main");
        assert_eq!(said(&merge, "merge left"), "All 2 resolved");
        // In conflict again, as at a rebase's next stop, with one block:
        // the two of before are not counted.
        merge.files[0].told.settled = None;
        merge.files[0].anew();
        let again = "two\n<<<<<<< HEAD\nours c\n=======\ntheirs c\n>>>>>>> origin/main\n";
        merge.files[0].was_read(Read::Text { segments: parse(again), revision: [3; 32] });
        assert_eq!(said(&merge, "merge left"), "1 of 1 left");
        assert_eq!(said(&merge, "merge head 0"), "src/draw.rs 1 left");
    }

    #[test]
    fn blocks_are_read_and_written_back_byte_for_byte() {
        let text = "one\n<<<<<<< HEAD\nours a\nours b\n||||||| base\nbase\n=======\ntheirs\n>>>>>>> topic\ntwo\n<<<<<<< HEAD\nx\n=======\n>>>>>>> topic\n";
        let segments = parse(text);
        assert_eq!(render(&segments), text, "untouched, nothing moves");
        let blocks: Vec<&Block> = segments.iter().filter_map(|s| if let Segment::Block(b) = s { Some(b) } else { None }).collect();
        assert_eq!((blocks[0].ours.as_str(), blocks[0].theirs.as_str()), ("ours a\nours b\n", "theirs\n"));
        assert_eq!((blocks[1].ours.as_str(), blocks[1].theirs.as_str()), ("x\n", ""));
        // A block that never ends, and a line that only looks like a
        // marker, are text.
        for plain in ["a\n<<<<<<< HEAD\nb\n=======\nc\n", "<<<<<<<< not\n=======\n", "<<<<<<< HEAD\na\n>>>>>>> b\n"] {
            assert_eq!(parse(plain), vec![Segment::Plain(plain.into())], "{plain}");
        }
    }

    /// Resolving every block of a real conflict writes exactly what Git
    /// keeps of the side taken (`:2:` ours, `:3:` theirs): the same lines,
    /// line endings and last newline, or its absence.
    #[test]
    fn a_resolved_file_is_written_as_git_keeps_the_side_taken() {
        use crate::review::{Answer, Ask, Call, Repo, perform};
        let here = Call::workspace("00112233445566778899aabbccddeeff").unwrap();
        let conflicted = |base: &[u8], ours: &[u8], theirs: &[u8]| {
            let repo = Repo::new();
            repo.save("f", base);
            repo.save("other", "kept\n");
            repo.git(&["add", "."]);
            repo.git(&["commit", "-qm", "base"]);
            repo.git(&["branch", "incoming"]);
            repo.save("f", ours);
            repo.git(&["commit", "-qam", "ours"]);
            repo.git(&["checkout", "-q", "incoming"]);
            repo.save("f", theirs);
            repo.git(&["commit", "-qam", "theirs"]);
            repo.git(&["checkout", "-q", "topic"]);
            let merged = std::process::Command::new("/usr/bin/git").current_dir(&repo.0).args(["merge", "-q", "incoming"]).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
            assert!(!merged.status.success(), "a conflict");
            repo
        };
        let read = |repo: &Repo| {
            let Ok(Answer::Files(list)) = perform(&repo.0, here.clone()) else { panic!() };
            let file = list.files.iter().find(|file| file.path == "f").unwrap().clone();
            (here.clone().select(&list, &file), perform(&repo.0, here.clone().select(&list, &file).asking(Ask::Text)))
        };
        for (what, base, ours, theirs) in [
            ("both sides changed the same lines", &b"a\nb\nc\n"[..], &b"a\nB1\nc\n"[..], &b"a\nB2\nc\n"[..]),
            ("no newline at its end", b"a\nb", b"a\nB1", b"a\nB2"),
            ("CRLF lines", b"a\r\nb\r\nc\r\n", b"a\r\nB1\r\nc\r\n", b"a\r\nB2\r\nc\r\n"),
            ("two blocks", b"1\n2\n3\n4\n5\n6\n7\n8\n9\n", b"1\nX\n3\n4\n5\n6\n7\nY\n9\n", b"1\nx\n3\n4\n5\n6\n7\ny\n9\n"),
        ] {
            for (how, stage) in [(How::Ours, ":2:f"), (How::Theirs, ":3:f")] {
                let repo = conflicted(base, ours, theirs);
                let (chosen, Ok(Answer::Text(text))) = read(&repo) else { panic!("{what}") };
                let mut segments = parse_ends(&text.text, text.open_ends);
                let mut count = 0;
                for segment in &mut segments {
                    if let Segment::Block(block) = segment {
                        block.resolved = Some(how.clone());
                        count += 1;
                    }
                }
                assert_eq!(count, if what == "two blocks" { 2 } else { 1 }, "{what}");
                let written = perform(&repo.0, chosen.asking(Ask::Write { revision: text.revision, text: render(&segments).into() }));
                assert!(matches!(written, Ok(Answer::Text(_))), "{what}: {written:?}");
                assert_eq!(std::fs::read(repo.0.join("f")).unwrap(), repo.git(&["show", stage]).into_bytes(), "{what} {how:?}");
            }
        }
        // Both: ours, then theirs.
        let repo = conflicted(b"a\nb\n", b"a\nB1\n", b"a\nB2\n");
        let (chosen, Ok(Answer::Text(text))) = read(&repo) else { panic!() };
        let mut segments = parse(&text.text);
        if let Some(Segment::Block(block)) = segments.iter_mut().find(|segment| matches!(segment, Segment::Block(_))) {
            block.resolved = Some(How::Both);
        }
        // A file changed since it was read is never written over.
        repo.save("f", "someone else\n");
        let refused = perform(&repo.0, chosen.clone().asking(Ask::Write { revision: text.revision, text: render(&segments).into() }));
        assert!(refused.is_err());
        assert_eq!(std::fs::read_to_string(repo.0.join("f")).unwrap(), "someone else\n");
        // A binary file is not merged by blocks: it is said so.
        let repo = conflicted(b"\0one", b"\0two", b"\0three");
        let (_, said) = read(&repo);
        assert_eq!(said.map(|_| ()).map_err(crate::review::in_words), Err("This file is not text Moonship can merge by blocks."));
        // One side deleted it: the other's text has no block to resolve.
        let repo = Repo::new();
        repo.save("f", "a\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "incoming"]);
        repo.save("f", "a\nmore\n");
        repo.git(&["commit", "-qam", "ours"]);
        repo.git(&["checkout", "-q", "incoming"]);
        repo.git(&["rm", "-q", "f"]);
        repo.git(&["commit", "-qm", "gone"]);
        repo.git(&["checkout", "-q", "topic"]);
        let _ = std::process::Command::new("/usr/bin/git").current_dir(&repo.0).args(["merge", "-q", "incoming"]).env("GIT_CONFIG_GLOBAL", "/dev/null").output();
        let (_, Ok(Answer::Text(text))) = read(&repo) else { panic!() };
        assert!(parse(&text.text).iter().all(|segment| matches!(segment, Segment::Plain(_))));
        assert_eq!(text.text, "a\nmore\n");
    }
}
