//! A text file too large to edit here, up to 2 GB, read only: its pieces
//! asked of the Core of its computer as the view goes through it, a few
//! kept and those far away let go. Where its lines are, and where a word
//! is, the Core finds by reading the file itself, so that a line or a match
//! far from what was read is found too. VS Code opens such a file without
//! colours and without its heavier features; T3 Code shows a capped part of
//! it; this reads all of it, a part at a time.
//!
//! The rows of the view are laid out a segment at a time: from one mark of
//! the Core's to the next, never more than about 128 KB, however long its
//! lines are, so that a file of one line of many megabytes is drawn a row
//! at a time and copied whole.
use super::{
    Action, Files, Outcome,
    editor::{ascii_end, breaks_after, cells, wrap},
    layout::{Bounds, Canvas, px, rect, right},
};
use crate::app::{
    attached::bytes,
    card::tint,
    connection::{Connection, Retry},
    glyphs::Style,
    icons::Icon,
    menus::Command,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, measure, visible},
    text_keys,
};
use crate::review::files::{self, Act, Answer, Call, FIND_LONGEST, FIND_MOST, Info, Issue, Key, Kind, Lines, Mark as LineMark, PIECE};
use desktop::window::{Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers::*};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc};
use std::time::{Duration, Instant};

/// A piece read at once, and how many are kept.
const SIZE: u64 = 256 << 10;
const KEPT: usize = 32;
/// Segments laid out and kept.
const LAID: usize = 12;
/// Where the lines are counted from at first.
const START: LineMark = LineMark { at: 0, line: 0, start: true };
/// What is said where counting its lines took too long.
const SLOW: &str = "Only the first 1 MB can be shown: counting its lines took too long. Try again.";
/// What is said while they are counted again, which Stop ends.
const RECOUNT: &str = "counting lines again, for up to 30 seconds…";
/// The most copied at once.
const COPY_MOST: u64 = 64 << 20;
/// How often the file is looked at for a change.
const LOOK_EVERY: Duration = Duration::from_secs(3);
/// How long after the last letter typed a word is looked for.
const FIND_AFTER: Duration = Duration::from_millis(250);
/// The most matches kept.
const HITS_MOST: usize = 100_000;
/// What is shown while its lines are being counted: its start.
const FIRST: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    start: u64,
    /// Its end, without the line's end.
    end: u64,
    line: u64,
    /// It is where its line starts.
    first: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Piece(u64),
    Lines(LineMark),
    Find(u32),
    Look,
}

enum Came {
    Answer(u32, Asked, files::Result<Answer>),
    Copied(u32, files::Result<Vec<u8>>),
}

/// Where the view is to go once that part of it is read.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    /// The row of a byte, this many rows from the top.
    Byte(u64, f64),
    Line(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Focus {
    Text,
    Find,
    Going,
}

pub(super) struct Search {
    pub query: TextField,
    /// The word the matches are of, and the number of the look for it.
    asked: Option<(String, u32)>,
    hits: Vec<u64>,
    /// How far the Core looked, and whether to the end.
    reached: u64,
    done: bool,
    index: Option<usize>,
    looking: bool,
    /// More was asked for with Next: the first of it is shown.
    onward: bool,
    typed: Option<Instant>,
}

pub(super) struct Big {
    pub path: String,
    pub info: Info,
    /// Why it is not edited here.
    why: &'static str,
    lines: Option<Lines>,
    pieces: BTreeMap<u64, Vec<u8>>,
    /// What is asked of its computer: one call at a time, so that a view
    /// never holds more than one of its permits; what stops it, where it is
    /// a scan a newer one replaces.
    out: Option<(u32, Asked)>,
    stop: Option<Stop>,
    /// What is wanted next: the pieces in view, nearest first; its lines
    /// counted from a mark; a word looked for, from a byte; a copy.
    wanted: Vec<u64>,
    count_from: Option<LineMark>,
    finding: Option<(String, u32, u64)>,
    copy_wanted: bool,
    /// Counting its lines took too long: only its start can be shown.
    slow: bool,
    /// They are counted again, as Try Again asked: Stop ends it.
    recount: bool,
    laid: HashMap<usize, Vec<Row>>,
    columns: usize,
    page: f64,
    /// The segment at the top, and how many of its rows are above.
    seg: usize,
    row: f64,
    goal: Option<Goal>,
    /// What is chosen: where it began, and where it is now.
    chosen: Option<(u64, u64)>,
    /// The word a double click took: while it is held, no less is chosen.
    word: Option<(u64, u64)>,
    dragging: bool,
    /// The line gone to.
    marked: Option<u64>,
    pub find: Option<Search>,
    pub going: Option<TextField>,
    pub focus: Focus,
    pub issue: Option<Issue>,
    /// What a lost line cut off is asked for again on the next one.
    retry: Retry,
    /// A word for the line at the top, taken by the file view.
    pub said: Option<&'static str>,
    copying: bool,
    generation: u32,
    searches: u32,
    looked: Instant,
    resting: Option<Instant>,
    tx: mpsc::Sender<Came>,
    rx: mpsc::Receiver<Came>,
    conn: Connection,
    call: Call,
    project: Key,
    waker: Waker,
}

/// The rows of one segment: `data` from byte `at`, whose first line is
/// `line`; `skip_end` where it ends where a line starts.
fn layout(data: &[u8], at: u64, line: u64, first: bool, skip_end: bool, columns: usize) -> Vec<Row> {
    let mut rows = vec![];
    let (mut at, mut line, mut first) = (at, line, first);
    let mut parts = data.split(|&b| b == b'\n').peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() && skip_end {
            break;
        }
        rows_of(part, at, line, first, columns.max(1), &mut rows);
        at += part.len() as u64 + 1;
        line += 1;
        first = true;
    }
    rows
}

fn rows_of(part: &[u8], at: u64, line: u64, mut first: bool, columns: usize, rows: &mut Vec<Row>) {
    let shown = part.strip_suffix(b"\r").unwrap_or(part);
    let mut push = |start: usize, end: usize, first: &mut bool| {
        rows.push(Row { start: at + start as u64, end: at + end as u64, line, first: *first });
        *first = false;
    };
    if shown.is_ascii() && !shown.contains(&b'\t') {
        let mut start = 0;
        loop {
            let end = ascii_end(shown, start, columns);
            push(start, end, &mut first);
            if end >= shown.len() {
                return;
            }
            start = end;
        }
    }
    // Bytes that are no UTF-8 are a mark each, after which no row ends.
    let pieces = shown.utf8_chunks().flat_map(|chunk| {
        let bad = (!chunk.invalid().is_empty()).then_some((chunk.invalid().len(), 1, false));
        vt::graphemes(chunk.valid()).map(|g| (g.len(), cells(g), breaks_after(g))).chain(bad)
    });
    let mut start = 0;
    wrap(pieces, columns, |end, _| {
        push(start, end, &mut first);
        start = end;
    });
}

/// The text of a row as drawn, and the places a caret can be in it: their
/// byte in the row and in the text.
fn shown(data: &[u8]) -> (String, Vec<(usize, usize)>) {
    let mut text = String::with_capacity(data.len());
    let mut stops = vec![(0, 0)];
    let mut at = 0;
    for chunk in data.utf8_chunks() {
        for g in vt::graphemes(chunk.valid()) {
            text.push_str(g);
            at += g.len();
            stops.push((at, text.len()));
        }
        if !chunk.invalid().is_empty() {
            text.push('\u{fffd}');
            at += chunk.invalid().len();
            stops.push((at, text.len()));
        }
    }
    (text, stops)
}

/// How far into the row its byte `byte` is drawn.
fn offset(text: &str, stops: &[(usize, usize)], byte: usize, scale: f64) -> i32 {
    let i = stops.partition_point(|&(b, _)| b <= byte).saturating_sub(1);
    let at = stops.get(i).map_or(0, |&(_, t)| t);
    measure(&visible(&text[..at.min(text.len())]), scale)
}

/// 812345 as "812,345".
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A moment ago enough for a word typed to be looked for now.
fn due() -> Instant {
    Instant::now().checked_sub(FIND_AFTER).unwrap_or_else(Instant::now)
}

/// What stops a call out: a scan of this computer's file, which looks at
/// it; and the connection a call waits on to another computer, closed, so
/// that the view waits for nothing it no longer wants there.
#[derive(Clone, Default)]
struct Stop {
    asked: Arc<AtomicBool>,
    line: Arc<Mutex<Option<UnixStream>>>,
}

impl Stop {
    fn now(&self) {
        self.asked.store(true, Ordering::Relaxed);
        if let Some(line) = self.line.lock().ok().and_then(|mut line| line.take()) {
            let _ = line.shutdown(std::net::Shutdown::Both);
        }
    }

    fn stopped(&self) -> bool {
        self.asked.load(Ordering::Relaxed)
    }
}

fn run(conn: &Connection, call: &Call, project: Key, act: Act, stop: &Stop) -> files::Result<Answer> {
    if conn.retired() || conn.stale() {
        return Err(Issue::Offline);
    }
    let stream = conn.stream(false).map_err(|_| Issue::Offline)?;
    if conn.remote() {
        if let (Ok(mut line), Ok(other)) = (stop.line.lock(), stream.try_clone()) {
            *line = Some(other);
        }
        if stop.stopped() {
            return Err(Issue::Busy);
        }
    }
    let answer = files::run(stream, conn.remote(), call.clone().act(project, act));
    // Stopped, it failed for that: asked again later, if still wanted.
    if stop.stopped() && answer.is_err() { Err(Issue::Busy) } else { answer }
}

/// A view that goes waits for nothing it asked: a scan out stops, and a
/// call to another computer is let go.
impl Drop for Big {
    fn drop(&mut self) {
        if let Some(stop) = &self.stop {
            stop.now();
        }
    }
}

impl Big {
    /// Another window shows it, which looks after it from now on.
    pub(super) fn wakes(&mut self, waker: Waker) {
        waker.wake();
        self.waker = waker;
    }

    /// The file at `path`, its first bytes `first` read already.
    pub(super) fn new(waker: Waker, conn: &Connection, call: &Call, project: Key, path: &str, info: Info, first: &[u8]) -> Big {
        let (tx, rx) = mpsc::channel();
        let why = if info.size > files::MAX as u64 { "too large to edit here" } else { "can’t be edited here" };
        let mut big = Big {
            path: path.to_owned(),
            info,
            why,
            lines: None,
            pieces: BTreeMap::new(),
            out: None,
            stop: None,
            wanted: vec![],
            count_from: Some(START),
            finding: None,
            copy_wanted: false,
            slow: false,
            recount: false,
            laid: HashMap::new(),
            columns: 0,
            page: 1.,
            seg: 0,
            row: 0.,
            goal: None,
            chosen: None,
            word: None,
            dragging: false,
            marked: None,
            find: None,
            going: None,
            focus: Focus::Text,
            issue: None,
            retry: Retry::default(),
            said: None,
            copying: false,
            generation: 0,
            searches: 0,
            looked: Instant::now(),
            resting: None,
            tx,
            rx,
            conn: conn.clone(),
            call: call.clone(),
            project,
            waker,
        };
        // The pieces of what was read whole, or up to the file's end.
        for (i, piece) in first.chunks(SIZE as usize).enumerate() {
            let from = i as u64 * SIZE;
            if piece.len() as u64 == SIZE.min(big.info.size.saturating_sub(from)) {
                big.pieces.insert(i as u64, piece.to_vec());
            }
        }
        big.next();
        big.waker.wake_after(LOOK_EVERY);
        big
    }

    fn ask(&mut self, what: Asked, act: Act) {
        let stop = Stop::default();
        // While something is wrong, the line that counts is that of the
        // first that did not come.
        if self.issue.is_none() {
            self.retry.asks(&self.conn);
        }
        let (tx, conn, call, project, waker, generation, stopped) = (self.tx.clone(), self.conn.clone(), self.call.clone(), self.project, self.waker.clone(), self.generation, stop.clone());
        let spawned = std::thread::Builder::new().name("file-large".into()).spawn(move || {
            // A scan of this computer's file stops once a newer is wanted;
            // one of another computer, its connection closed.
            let answer = files::stopping(stopped.asked.clone(), || run(&conn, &call, project, act, &stopped));
            if tx.send(Came::Answer(generation, what, answer)).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            (self.out, self.stop) = (Some((generation, what)), Some(stop));
        }
    }

    /// Asks for what is wanted most, if nothing is asked: the pieces in
    /// view, then its lines, then a word, then a look at the file.
    fn next(&mut self) {
        if self.out.is_some() || self.copying || self.resting.is_some_and(|until| Instant::now() < until) {
            return;
        }
        if std::mem::take(&mut self.copy_wanted) {
            return self.start_copy();
        }
        let path = self.path.clone();
        if self.issue != Some(Issue::Gone) {
            while !self.wanted.is_empty() {
                let i = self.wanted.remove(0);
                if i * SIZE < self.info.size && !self.pieces.contains_key(&i) {
                    return self.ask(Asked::Piece(i), Act::Read { path, from: i * SIZE, most: SIZE as u32 });
                }
            }
        }
        if self.issue.is_none()
            && let Some(from) = self.count_from.take()
        {
            return self.ask(Asked::Lines(from), Act::Lines { path, from });
        }
        if let Some((query, n, from)) = self.finding.take() {
            return self.ask(Asked::Find(n), Act::Find { path, query, from, most: FIND_MOST });
        }
        if self.looked.elapsed() >= LOOK_EVERY {
            self.looked = Instant::now();
            self.ask(Asked::Look, Act::Look { path });
        }
    }

    /// A scan out that a newer one replaces stops, where it can: a count
    /// of its lines only where the file is another (`lines` too), a Find
    /// where another word is looked for.
    fn stop_scan(&mut self, lines: bool) {
        let replaced = match self.out {
            Some((_, Asked::Lines(_))) => lines,
            Some((_, Asked::Find(_))) => true,
            _ => false,
        };
        if replaced && let Some(stop) = &self.stop {
            stop.now();
        }
    }

    /// The count Try Again asked for ends, as the person asked: its start
    /// is shown, with Try Again.
    pub(super) fn stop_count(&mut self) {
        if self.recount {
            self.recount = false;
            self.slow = true;
            self.count_from = None;
            self.stop_scan(true);
        }
    }

    /// Whether `info` is of this file grown longer, and nothing else.
    fn only_grew(&self, info: &Info) -> bool {
        info.kind == Kind::File && info.file != 0 && info.file == self.info.file && info.size > self.info.size
    }

    /// It grew: what was read of it stays, and its lines are counted on
    /// from the last mark; Find goes on from where it looked.
    fn grow(&mut self, info: Info) {
        let old = self.info.size;
        self.info = info;
        // The piece that ended where it did is read again, whole.
        if !old.is_multiple_of(SIZE) {
            self.pieces.remove(&(old / SIZE));
        }
        if let Some(lines) = &self.lines {
            self.laid.remove(&(lines.marks.len() - 1));
            self.count_from = lines.marks.last().copied();
        }
        if let Some(f) = &mut self.find {
            f.done = f.hits.len() >= HITS_MOST;
        }
        if self.info.size > files::MOST_SIZE {
            self.issue = Some(Issue::Large);
        }
    }

    /// Marks counted from `from` take the place of those after it.
    fn take_lines(&mut self, from: LineMark, lines: Lines) {
        let byte = self.top_byte();
        let at = match &mut self.lines {
            Some(old) if from != START => match old.marks.iter().position(|m| *m == from) {
                Some(at) => {
                    old.marks.truncate(at);
                    old.marks.extend(lines.marks);
                    (old.count, old.info) = (lines.count, lines.info);
                    at
                }
                // Not a mark it has: counted again from the start.
                None => {
                    self.count_from = Some(START);
                    return;
                }
            },
            _ => {
                self.lines = Some(lines);
                0
            }
        };
        self.laid.retain(|&seg, _| seg < at);
        if self.goal.is_none() && at == 0 {
            self.goal = Some(Goal::Byte(byte, 0.));
        }
    }

    /// Lines are counted again, after counting them took too long.
    pub(super) fn count_again(&mut self) {
        if self.slow {
            self.slow = false;
            self.recount = true;
            self.count_from = Some(START);
            self.next();
        }
    }

    /// How many lines, where it is known.
    pub(super) fn count(&self) -> Option<u64> {
        self.lines.as_ref().map(|l| l.count)
    }

    fn segments(&self) -> usize {
        self.lines.as_ref().map_or(1, |l| l.marks.len())
    }

    /// Where a segment begins and ends, its first line, whether that is
    /// where the line starts, and whether it ends where a line starts.
    fn span(&self, seg: usize) -> (u64, u64, u64, bool, bool) {
        match &self.lines {
            Some(l) => {
                let m = l.marks.get(seg).copied().unwrap_or_default();
                let next = l.marks.get(seg + 1);
                (m.at, next.map_or(self.info.size, |n| n.at), m.line, m.start, next.is_some_and(|n| n.start))
            }
            None => (0, self.info.size.min(FIRST), 0, true, false),
        }
    }

    fn segment_of(&self, byte: u64) -> usize {
        self.lines.as_ref().map_or(0, |l| l.marks.partition_point(|m| m.at <= byte).saturating_sub(1))
    }

    /// Its bytes from `from` to `to`, if they have been read.
    fn data(&self, from: u64, to: u64) -> Option<Cow<'_, [u8]>> {
        let i = from / SIZE;
        let piece = self.pieces.get(&i)?;
        let (a, z) = ((from - i * SIZE) as usize, (to.saturating_sub(i * SIZE)) as usize);
        if z <= piece.len() {
            return piece.get(a..z).map(Cow::Borrowed);
        }
        let mut out = Vec::with_capacity((to - from) as usize);
        let mut at = from;
        while at < to {
            let i = at / SIZE;
            let piece = self.pieces.get(&i)?;
            let (a, z) = ((at - i * SIZE) as usize, ((to - i * SIZE) as usize).min(piece.len()));
            out.extend_from_slice(piece.get(a..z).filter(|s| !s.is_empty())?);
            at = i * SIZE + z as u64;
        }
        Some(Cow::Owned(out))
    }

    /// Wants the pieces of `from` to `to` not read yet.
    fn want(&mut self, from: u64, to: u64) {
        for i in from / SIZE..=to.saturating_sub(1) / SIZE {
            let out = matches!(self.out, Some((_, Asked::Piece(o))) if o == i);
            if i * SIZE < self.info.size && !self.pieces.contains_key(&i) && !out && !self.wanted.contains(&i) {
                self.wanted.push(i);
            }
        }
    }

    /// Lays a segment out, if its bytes are read; asks for them if not.
    fn lay(&mut self, seg: usize) -> bool {
        if self.laid.contains_key(&seg) {
            return true;
        }
        let (from, to, line, first, skip_end) = self.span(seg);
        let Some(data) = self.data(from, to) else {
            self.want(from, to);
            return false;
        };
        let rows = layout(&data, from, line, first, skip_end, self.columns);
        self.laid.insert(seg, rows);
        true
    }

    fn rows(&self, seg: usize) -> &[Row] {
        self.laid.get(&seg).map_or(&[], Vec::as_slice)
    }

    fn top_byte(&self) -> u64 {
        self.rows(self.seg).get(self.row.max(0.) as usize).map_or(self.span(self.seg).0, |r| r.start)
    }

    /// Down by `by` rows, up where less than none: as far as is read.
    fn settle(&mut self, by: f64) {
        let mut row = self.row + by;
        loop {
            if row < 0. {
                if self.seg == 0 || !self.lay(self.seg - 1) {
                    row = 0.;
                    break;
                }
                self.seg -= 1;
                row += self.rows(self.seg).len() as f64;
            } else {
                if !self.lay(self.seg) {
                    row = 0.;
                    break;
                }
                let n = self.rows(self.seg).len() as f64;
                if row < n {
                    break;
                }
                if self.seg + 1 >= self.segments() || !self.lay(self.seg + 1) {
                    row = (n - 1.).max(0.);
                    break;
                }
                row -= n;
                self.seg += 1;
            }
        }
        self.row = row;
    }

    pub(super) fn scroll(&mut self, by: f64) {
        self.settle(by);
        // Its last row no higher than the foot of the view.
        let mut left = -self.row;
        for seg in self.seg..self.segments() {
            if !self.lay(seg) {
                return;
            }
            left += self.rows(seg).len() as f64;
            if left >= self.page {
                return;
            }
        }
        self.settle(-(self.page - left).max(0.));
    }

    /// The row of `byte` at `above` rows from the top, once it is read.
    fn place(&mut self, byte: u64, above: f64) -> bool {
        let seg = self.segment_of(byte);
        if self.lines.is_none() && byte >= FIRST || !self.lay(seg) {
            return false;
        }
        self.seg = seg;
        self.row = self.rows(seg).partition_point(|r| r.start <= byte).saturating_sub(1) as f64;
        self.scroll(-above);
        true
    }

    /// Where line `line` (from 0) starts, once it is read.
    fn line_start(&mut self, line: u64) -> Option<u64> {
        let l = self.lines.as_ref()?;
        let seg = l.marks.partition_point(|m| m.line < line || m.line == line && m.start).saturating_sub(1);
        if !self.lay(seg) {
            return None;
        }
        let rows = self.rows(seg);
        Some(rows.iter().find(|r| r.line == line && r.first).or(rows.last()).map_or(0, |r| r.start))
    }

    /// Tries again to go where it was to go.
    fn reach(&mut self) {
        let goal = match self.goal {
            Some(Goal::Line(line)) => match self.line_start(line) {
                Some(byte) => Goal::Byte(byte, (self.page / 3.).floor()),
                None => return,
            },
            Some(goal) => goal,
            None => return,
        };
        self.goal = Some(goal);
        if let Goal::Byte(byte, above) = goal
            && self.place(byte, above)
        {
            self.goal = None;
        }
    }

    /// Fits it to the view: lays out what shows, asks for what is not
    /// read, lets go of what is far.
    pub(super) fn fit(&mut self, b: Bounds) {
        self.page = b.page();
        if b.cols != self.columns {
            let byte = self.top_byte();
            self.laid.clear();
            self.columns = b.cols;
            if self.goal.is_none() {
                self.goal = Some(Goal::Byte(byte, 0.));
            }
        }
        self.reach();
        if self.goal.is_none() {
            // What shows, and a page of rows before and after it.
            if self.row < self.page && self.seg > 0 {
                self.lay(self.seg - 1);
            }
            let mut rows = -self.row;
            let mut seg = self.seg;
            while seg < self.segments() && rows < 2. * self.page && self.lay(seg) {
                rows += self.rows(seg).len() as f64;
                seg += 1;
            }
        }
        let here = match self.goal {
            Some(Goal::Byte(byte, _)) => byte,
            _ => self.top_byte(),
        } / SIZE;
        while self.pieces.len() > KEPT {
            let far = self.pieces.keys().copied().max_by_key(|&i| i.abs_diff(here)).unwrap_or(here);
            self.pieces.remove(&far);
        }
        while self.laid.len() > LAID {
            let far = self.laid.keys().copied().max_by_key(|&s| s.abs_diff(self.seg)).unwrap_or(self.seg);
            self.laid.remove(&far);
        }
        self.look();
    }

    fn look(&mut self) {
        // Its lines, where they were not counted and nothing stands in the
        // way; and what is wanted most.
        let counting = matches!(self.out, Some((_, Asked::Lines(_))));
        if self.lines.is_none() && self.issue.is_none() && !self.slow && !counting && self.count_from.is_none() {
            self.count_from = Some(START);
        }
        self.next();
    }

    /// It is not what it was: read again from where it was.
    fn changed(&mut self, info: Info) {
        let byte = self.top_byte().min(info.size);
        self.generation = self.generation.wrapping_add(1);
        self.info = info;
        self.pieces.clear();
        self.laid.clear();
        self.wanted.clear();
        self.stop_scan(true);
        self.lines = None;
        (self.slow, self.recount) = (false, false);
        (self.seg, self.row) = (0, 0.);
        self.goal = Some(Goal::Byte(byte, 0.));
        self.chosen = None;
        self.issue = (self.info.size > files::MOST_SIZE).then_some(Issue::Large);
        self.count_from = Some(START);
        self.finding = None;
        if let Some(f) = &mut self.find {
            f.asked = None;
            f.typed = Some(due());
        }
        self.said = Some("Updated from disk");
    }

    /// Reads it all again.
    pub(super) fn reload(&mut self) {
        let info = self.info.clone();
        self.changed(info);
    }

    /// What came of what was asked. Whether anything did.
    pub(super) fn poll(&mut self, view: View) -> bool {
        let mut any = false;
        // What a lost line cut off is asked for again on the next one.
        if self.issue.is_some_and(Issue::cut_off) && self.retry.due(&self.conn) {
            self.issue = None;
            if let Some(f) = self.find.as_mut().filter(|f| f.asked.is_none()) {
                f.typed = Some(due());
            }
            any = true;
        }
        while let Ok(came) = self.rx.try_recv() {
            any = true;
            match came {
                Came::Answer(generation, what, answer) => {
                    if self.out == Some((generation, what)) {
                        (self.out, self.stop) = (None, None);
                    }
                    if generation == self.generation {
                        self.came(what, answer);
                    }
                }
                Came::Copied(generation, answer) => {
                    self.copying = false;
                    self.waker.wake();
                    self.said = Some(match answer {
                        Ok(data) if generation == self.generation && view.set_pasteboard_text(&String::from_utf8_lossy(&data)).is_ok() => "Copied",
                        Ok(_) | Err(Issue::Conflict) => "It changed while being copied. Copy again.",
                        Err(_) => "Couldn’t copy it. Try again.",
                    });
                }
            }
        }
        // Rested after a busy Core: what is wanted is asked for again.
        if self.resting.is_some_and(|until| Instant::now() >= until) {
            self.resting = None;
            any = true;
        }
        if self.resting.is_none() && self.find.as_ref().and_then(|f| f.typed).is_some_and(|t| t.elapsed() >= FIND_AFTER) {
            self.search();
            any = true;
        }
        if self.goal.is_some() {
            self.reach();
        }
        self.look();
        any
    }

    fn came(&mut self, what: Asked, answer: files::Result<Answer>) {
        let stale = |info: &Info, me: &Info| info.stamp != me.stamp;
        match (what, answer) {
            (_, Err(Issue::Busy)) => {
                // The Core has as much as it takes: a moment, then again.
                self.resting = Some(Instant::now() + Duration::from_millis(200));
                self.waker.wake_after(Duration::from_millis(220));
                match what {
                    // Not where the person stopped it.
                    Asked::Lines(from) if !self.slow => self.count_from = self.count_from.or(Some(from)),
                    Asked::Find(_) => {
                        if let Some(f) = &mut self.find {
                            f.looking = false;
                            f.asked = None;
                            f.typed = Some(due());
                        }
                    }
                    _ => {}
                }
            }
            (Asked::Piece(i), Ok(Answer::Piece(p))) => {
                if stale(&p.info, &self.info) {
                    if !self.only_grew(&p.info) {
                        return self.changed(p.info);
                    }
                    self.grow(p.info.clone());
                }
                if p.data.len() as u64 == SIZE.min(self.info.size.saturating_sub(i * SIZE)) {
                    self.pieces.insert(i, p.data);
                    self.issue = self.issue.filter(|e| *e != Issue::Offline);
                }
            }
            (Asked::Lines(from), Ok(Answer::Lines(lines))) => {
                // Counted, also where Stop came after it was.
                (self.slow, self.recount) = (false, false);
                if stale(&lines.info, &self.info) {
                    if !self.only_grew(&lines.info) {
                        return self.changed(lines.info);
                    }
                    self.grow(lines.info.clone());
                    // Counted to the end it has now.
                    self.count_from = None;
                }
                self.take_lines(from, lines);
            }
            // Counting them took too long: its start is shown, with Try Again.
            (Asked::Lines(_), Err(Issue::Slow)) => (self.slow, self.recount) = (true, false),
            // Not a mark of the file as it is now: another file is there.
            (Asked::Lines(_), Err(Issue::Changed)) => {
                let info = self.info.clone();
                self.changed(info);
            }
            (Asked::Find(n), Ok(Answer::Found(found))) => {
                if stale(&found.info, &self.info) {
                    if !self.only_grew(&found.info) {
                        return self.changed(found.info);
                    }
                    self.grow(found.info.clone());
                }
                let top = self.top_byte();
                let Some(f) = self.find.as_mut().filter(|f| f.asked.as_ref().is_some_and(|(_, m)| *m == n)) else { return };
                let before = f.hits.len();
                let room = HITS_MOST - before.min(HITS_MOST);
                let last = f.hits.last().copied();
                f.hits.extend(found.hits.iter().copied().filter(|h| last.is_none_or(|l| *h > l)).take(room));
                (f.reached, f.done, f.looking) = (found.reached, found.done || f.hits.len() >= HITS_MOST, false);
                let next = if f.onward && f.hits.len() > before {
                    Some(before)
                } else if f.index.is_none() && !f.hits.is_empty() {
                    Some(f.hits.partition_point(|&h| h < top).min(f.hits.len() - 1))
                } else {
                    None
                };
                f.onward = false;
                if let Some(i) = next {
                    f.index = Some(i);
                    let (hit, len) = (f.hits[i], f.query.value.len() as u64);
                    self.show(hit, len);
                }
            }
            (Asked::Look, Ok(Answer::Info(info))) => {
                self.waker.wake_after(LOOK_EVERY);
                if info.kind != Kind::File {
                    self.issue = Some(Issue::Gone);
                } else {
                    if self.issue == Some(Issue::Gone) {
                        self.issue = None;
                    }
                    if stale(&info, &self.info) {
                        if self.only_grew(&info) {
                            self.grow(info);
                        } else {
                            self.changed(info);
                        }
                    }
                }
            }
            (_, Err(e)) => {
                self.issue = Some(e);
                if e.cut_off() {
                    self.retry.cut();
                }
                match what {
                    Asked::Look => self.waker.wake_after(LOOK_EVERY),
                    Asked::Find(_) => {
                        if let Some(f) = &mut self.find {
                            f.looking = false;
                            f.done = true;
                            // On the next line it is looked for from its start.
                            f.asked = f.asked.take().filter(|_| !e.cut_off());
                        }
                    }
                    Asked::Lines(from) if e.cut_off() => self.count_from = self.count_from.or(Some(from)),
                    Asked::Lines(_) | Asked::Piece(_) => {}
                }
            }
            (_, Ok(_)) => self.issue = Some(Issue::Update),
        }
    }

    /// Shows the `len` bytes at `byte`, chosen, a third down the view.
    fn show(&mut self, byte: u64, len: u64) {
        self.chosen = Some((byte, byte + len));
        self.marked = None;
        self.goal = Some(Goal::Byte(byte, (self.page / 3.).floor()));
        self.reach();
    }

    fn search(&mut self) {
        let Some(f) = &mut self.find else { return };
        f.typed = None;
        let query = f.query.value.clone();
        (f.hits, f.index, f.reached, f.done, f.onward) = (vec![], None, 0, true, false);
        if query.is_empty() {
            f.asked = None;
            return;
        }
        if query.len() > FIND_LONGEST {
            f.asked = None;
            self.said = Some("Find takes up to 1,024 characters here.");
            return;
        }
        self.searches = self.searches.wrapping_add(1);
        let n = self.searches;
        (f.asked, f.done, f.looking) = (Some((query.clone(), n)), false, true);
        // The word looked for before is no longer wanted.
        self.finding = Some((query, n, 0));
        self.stop_scan(false);
        self.next();
    }

    /// The next match, or the one before; more of them asked for past the
    /// last one found while the Core has not looked to the end.
    fn step(&mut self, by: isize) {
        let top = self.top_byte();
        let Some(f) = &mut self.find else { return };
        if f.typed.is_some() || f.asked.as_ref().is_none_or(|(q, _)| *q != f.query.value) {
            self.search();
            return;
        }
        if f.looking || f.hits.is_empty() {
            return;
        }
        let n = f.hits.len();
        let i = match f.index {
            Some(i) => i as isize + by,
            None => f.hits.partition_point(|&h| h < top) as isize,
        };
        if i >= n as isize && !f.done {
            if let Some((query, number)) = f.asked.clone() {
                (f.looking, f.onward) = (true, true);
                let from = f.reached;
                self.finding = Some((query, number, from));
                self.next();
            }
            return;
        }
        let i = i.rem_euclid(n as isize) as usize;
        f.index = Some(i);
        let (hit, len) = (f.hits[i], f.query.value.len() as u64);
        self.show(hit, len);
    }

    fn open_find(&mut self) {
        let chosen = self.chosen().filter(|(a, z)| z - a <= FIND_LONGEST as u64).and_then(|(a, z)| self.data(a, z).map(|d| String::from_utf8_lossy(&d).into_owned())).filter(|s| !s.contains('\n'));
        self.going = None;
        let f = self.find.get_or_insert_with(|| Search { query: TextField::new(String::new(), false), asked: None, hits: vec![], reached: 0, done: true, index: None, looking: false, onward: false, typed: None });
        if let Some(word) = chosen.filter(|w| !w.is_empty()) {
            f.query = TextField::new(word, true);
            f.typed = Some(due());
        } else {
            f.query.select_all();
        }
        self.focus = Focus::Find;
        self.waker.wake();
    }

    fn open_going(&mut self) {
        self.find = None;
        self.going = Some(TextField::new(String::new(), false));
        self.focus = Focus::Going;
    }

    /// Whether a field of its bar has the keys.
    pub(super) fn types(&self) -> bool {
        self.focus != Focus::Text && (self.find.is_some() || self.going.is_some())
    }

    pub(super) fn close_bar(&mut self) {
        self.find = None;
        self.going = None;
        self.focus = Focus::Text;
    }

    fn go(&mut self) {
        let typed = self.going.as_ref().map(|f| f.value.trim().to_owned()).unwrap_or_default();
        let line = typed.split([':', ',']).next().unwrap_or("").trim().replace(',', "");
        match (line.parse::<u64>(), self.count()) {
            (_, None) if self.slow => self.said = Some(SLOW),
            (_, None) => self.said = Some("Its lines are still being counted."),
            (Ok(n), Some(count)) if (1..=count).contains(&n) => {
                self.close_bar();
                self.chosen = None;
                self.marked = Some(n - 1);
                self.goal = Some(Goal::Line(n - 1));
                self.reach();
            }
            _ => self.said = Some("Type a line number of this file."),
        }
    }

    /// Whether some of it is chosen.
    pub(super) fn has_chosen(&self) -> bool {
        self.chosen().is_some()
    }
    fn chosen(&self) -> Option<(u64, u64)> {
        self.chosen.map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, z)| z > a)
    }

    fn copy(&mut self, view: View) {
        let Some((a, z)) = self.chosen() else { return };
        if z - a > COPY_MOST {
            self.said = Some("Select less than 64 MB to copy.");
            return;
        }
        if let Some(data) = self.data(a, z) {
            if view.set_pasteboard_text(&String::from_utf8_lossy(&data)).is_ok() {
                self.said = Some("Copied");
            }
            return;
        }
        if self.copying || self.copy_wanted {
            return;
        }
        // Once nothing else is asked of its computer.
        self.copy_wanted = true;
        self.said = Some("Copying…");
        self.next();
    }

    fn start_copy(&mut self) {
        let Some((a, z)) = self.chosen() else { return };
        // What is not read yet is read for it, off the window's thread.
        let (tx, conn, call, project, waker, generation, path, stamp) = (self.tx.clone(), self.conn.clone(), self.call.clone(), self.project, self.waker.clone(), self.generation, self.path.clone(), self.info.stamp);
        let spawned = std::thread::Builder::new().name("file-copy".into()).spawn(move || {
            let mut data = Vec::with_capacity((z - a) as usize);
            let answer = loop {
                let at = a + data.len() as u64;
                if at >= z {
                    break Ok(data);
                }
                let most = (z - at).min(PIECE as u64) as u32;
                match run(&conn, &call, project, Act::Read { path: path.clone(), from: at, most }, &Stop::default()) {
                    Ok(Answer::Piece(p)) if p.info.stamp == stamp && !p.data.is_empty() => data.extend_from_slice(&p.data),
                    Ok(Answer::Piece(_)) => break Err(Issue::Conflict),
                    Ok(_) => break Err(Issue::Update),
                    Err(e) => break Err(e),
                }
            };
            if tx.send(Came::Copied(generation, answer)).is_ok() {
                waker.wake();
            }
        });
        self.copying = spawned.is_ok();
    }

    /// The rows in view, where they are drawn.
    fn shown_rows(&self, b: Bounds) -> Vec<(Rect, Row)> {
        let mut out = vec![];
        let (mut seg, mut i) = (self.seg, self.row.max(0.) as usize);
        let fraction = self.row.max(0.).fract();
        let most = b.page().ceil() as usize + 1;
        while out.len() < most {
            let Some(rows) = self.laid.get(&seg) else { break };
            let Some(row) = rows.get(i) else {
                (seg, i) = (seg + 1, 0);
                continue;
            };
            let y = b.body.y + ((out.len() as f64 - fraction) * b.step as f64).round() as i32;
            out.push((rect(b.body.x, y, b.body.width, b.step), *row));
            i += 1;
        }
        out
    }

    /// The byte under the pointer, and its row.
    fn at(&self, b: Bounds, x: f64, y: f64) -> Option<(Row, u64)> {
        let rows = self.shown_rows(b);
        let &(_, row) = rows.iter().find(|(r, _)| y < f64::from(r.y + r.height)).or(rows.last())?;
        let data = self.data(row.start, row.end)?;
        let (text, stops) = shown(&data);
        let x = x - f64::from(b.code.x);
        let byte = stops.iter().min_by_key(|&&(byte, _)| (f64::from(offset(&text, &stops, byte, b.scale)) - x).abs() as i64).map_or(0, |&(byte, _)| byte);
        Some((row, row.start + byte as u64))
    }

    /// Chooses from a press at `x`, `y`: a place, a word, or a line.
    fn press(&mut self, b: Bounds, x: f64, y: f64, shift: bool, clicks: usize) {
        self.focus = Focus::Text;
        self.marked = None;
        let Some((row, byte)) = self.at(b, x, y) else { return };
        (self.dragging, self.word) = (true, None);
        if x < f64::from(b.code.x) || clicks >= 3 {
            // Its line, as far as it is laid out.
            let all: Vec<Row> = self.laid.values().flatten().filter(|r| r.line == row.line).copied().collect();
            let start = all.iter().map(|r| r.start).min().unwrap_or(row.start);
            let end = all.iter().map(|r| r.end).max().unwrap_or(row.end);
            let after = self.data(end, (end + 2).min(self.info.size)).map_or(0, |d| d.iter().take_while(|&&c| c == b'\r' || c == b'\n').take(2).count());
            self.chosen = Some((start, end + after as u64));
            self.dragging = false;
        } else if clicks == 2 {
            let Some(data) = self.data(row.start, row.end) else { return };
            let at = (byte - row.start) as usize;
            let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || *c >= 0x80;
            let start = data[..at.min(data.len())].iter().rposition(|c| !word(c)).map_or(0, |i| i + 1);
            let end = data[at.min(data.len())..].iter().position(|c| !word(c)).map_or(data.len(), |i| at + i);
            self.chosen = Some((row.start + start as u64, row.start + end as u64));
            self.word = self.chosen;
        } else if shift && let Some((anchor, _)) = self.chosen {
            self.chosen = Some((anchor, byte));
        } else {
            self.chosen = Some((byte, byte));
        }
    }

    fn drag(&mut self, b: Bounds, x: f64, y: f64) {
        if !self.dragging {
            return;
        }
        if y < f64::from(b.body.y) {
            self.scroll(-1.);
        } else if y > f64::from(b.body.y + b.body.height) {
            self.scroll(1.);
        }
        if let (Some((anchor, _)), Some((_, byte))) = (self.chosen, self.at(b, x, y)) {
            self.chosen = Some(match self.word {
                Some((from, to)) if byte < from => (to, byte),
                Some((from, to)) => (from, byte.max(to)),
                None => (anchor, byte),
            });
        }
    }

    pub(super) fn draw(&self, c: &mut Canvas, b: Bounds) {
        let ch = &c.theme.chrome;
        c.p.marks.push(Mark::Clip(Some(b.body)));
        let chosen = self.chosen();
        let hits = self.find.as_ref().map_or(&[][..], |f| &f.hits[..]);
        let len = self.find.as_ref().map_or(0, |f| f.query.value.len() as u64);
        for (r, row) in self.shown_rows(b) {
            let Some(data) = self.data(row.start, row.end) else { continue };
            let (text, stops) = shown(&data);
            let x = |byte: u64| b.code.x + offset(&text, &stops, byte.saturating_sub(row.start).min(data.len() as u64) as usize, b.scale);
            if chosen.is_none() && self.marked == Some(row.line) {
                c.p.fill(r, 0., tint(c.ink, 19));
            }
            if row.first {
                let margin = rect(r.x, r.y, b.code.x - r.x - c.px(if b.narrow { 5. } else { 12. }), r.height);
                let ink = if self.marked == Some(row.line) { c.ink } else { ch.tertiary };
                c.p.text(margin, &(row.line + 1).to_string(), Style::Diff, Align::End, ink);
            }
            let mark = |c: &mut Canvas, from: u64, to: u64, ink| {
                if from > row.end || to <= row.start {
                    return;
                }
                let (a, z) = (x(from.max(row.start)), x(to.min(row.end)));
                let more = if to > row.end { c.px(5.) } else { 0 };
                c.p.fill(rect(a, r.y, (z - a + more).max(c.px(2.)), r.height), 2., ink);
            };
            let first = hits.partition_point(|&h| h + len <= row.start);
            for &h in hits[first..].iter().take_while(|&&h| h <= row.end) {
                mark(c, h, h + len, tint([230, 164, 35], 81));
            }
            if let Some((a, z)) = chosen {
                let ink = tint(c.theme.accent(), 0x42);
                if a <= row.start && z > row.end {
                    c.p.fill(r, 0., ink);
                } else {
                    mark(c, a, z, ink);
                }
            }
            c.p.text(rect(b.code.x, r.y, right(b.body) - b.code.x, r.height), &visible(&text), Style::Diff, Align::Start, ch.label);
        }
        c.p.marks.push(Mark::Clip(None));
        // The bar at the side, by how far into the file the top is.
        let total = self.count().unwrap_or(self.info.size / 80).max(b.page().ceil() as u64 + 1) as f64;
        let through = self.top_byte() as f64 / self.info.size.max(1) as f64;
        c.scroll(b, through * (total - b.page()), total as usize);
    }

    /// What is said of it at the top.
    pub(super) fn facts(&self) -> String {
        let lines = match self.count() {
            Some(1) => "1 line".to_owned(),
            Some(n) => format!("{} lines", grouped(n)),
            None if self.slow => "lines not counted".to_owned(),
            None if self.recount => RECOUNT.to_owned(),
            None => "counting lines…".to_owned(),
        };
        format!("Read only: {} · {} · {lines}", self.why, bytes(self.info.size))
    }

    /// What went wrong, in words for this view.
    pub(super) fn trouble(&self) -> Option<String> {
        self.issue.map(|issue| match issue {
            Issue::Large => "Over 2 GB now: too large to read here.".to_owned(),
            other => super::opening::trouble(other).to_owned(),
        }).or_else(|| self.slow.then(|| SLOW.to_owned()))
    }

    pub(super) fn describe(&self, b: Bounds, out: &mut String) {
        use std::fmt::Write;
        let chosen = self.chosen().map_or("none".to_owned(), |(a, z)| format!("{a}-{z}"));
        let find = self.find.as_ref().map_or("none".to_owned(), |f| format!("{}/{}{}", f.index.map_or(0, |i| i + 1), f.hits.len(), if f.done { "" } else { "+" }));
        let _ = writeln!(out, "files seen big {} · top {} · chosen {chosen} · find {find} · pieces {} · laid {}", self.facts(), self.top_byte(), self.pieces.len(), self.laid.len());
        for (r, row) in self.shown_rows(b) {
            let r = b.clipped(r);
            if row.first && r.height > 0 {
                let _ = writeln!(out, "big-line {r} {}", row.line + 1);
            }
        }
    }
}

impl Files {
    /// Whether what is shown has no lines: a picture, a PDF, or a file that
    /// is said for what it is.
    pub fn lineless(&self) -> bool {
        self.editor.is_none() && self.seen.is_some() && self.big().is_none()
    }

    pub(super) fn big(&self) -> Option<&Big> {
        self.seen.as_deref().filter(|_| self.editor.is_none()).and_then(|s| s.big.as_deref())
    }
    pub(super) fn big_mut(&mut self) -> Option<&mut Big> {
        if self.editor.is_some() {
            return None;
        }
        self.seen.as_deref_mut().and_then(|s| s.big.as_deref_mut())
    }

    /// The line at the top of a large file, and its bar of Find or Go to
    /// Line: the field that has the keys, and its caret.
    pub(super) fn big_chrome(&self, c: &mut Canvas, b: Bounds, big: &Big) -> (Option<Rect>, Option<Rect>) {
        use Action::*;
        let p = |x| px(b.scale, x);
        let ch = &c.theme.chrome;
        let head = b.head;
        let middle = |height: i32| head.y + (head.height - height) / 2;
        if let Some(close) = self.tab_close {
            c.hit(Close, close);
        }
        // "…" ends it: Find and Go to Line are in it, with their keys.
        let mut end = self.head_end(c, b);
        if big.slow || big.recount {
            let (action, words) = if big.slow { (CountAgain, "Try Again") } else { (StopCount, "Stop") };
            let width = (Style::Message.wide(words) * b.scale).ceil() as i32 + p(24.);
            let again = rect(end - width, middle(p(24.)), width, p(24.));
            c.button(action, again, words, Style::Message, ch.label);
            end = again.x - p(8.);
        }
        let status = match (big.trouble(), self.notice()) {
            (Some(trouble), _) => (trouble, true),
            (None, Some(notice)) => (notice.to_owned(), false),
            (None, None) => (big.facts(), false),
        };
        self.where_line(c, b, &big.path, end, Some(status));
        let bar = b.bar;
        let gap = p(if b.narrow { 5. } else { 8. });
        let row = |x, w| rect(x, bar.y + (bar.height - p(26.)) / 2, w, p(26.));
        if let Some(going) = &big.going {
            let close = row(right(bar) - gap - p(28.), p(28.));
            c.icon(Done, close, Icon::Close, 16.);
            let hint = big.count().map_or("Counting lines…".to_owned(), |n| format!("1 to {}", grouped(n)));
            let room = (Style::Note.wide(&hint) * b.scale).ceil() as i32 + p(16.);
            let field = row(bar.x + gap + p(6.), (close.x - room - bar.x - gap - p(9.)).min(p(320.)));
            c.p.text(rect(right(field) + p(8.), bar.y, room, bar.height), &hint, Style::Note, Align::Start, ch.secondary);
            return c.field(Going, field, going, big.focus == Focus::Going && !self.terminal_focus, "Go to line");
        }
        if let Some(f) = &big.find {
            let close = row(right(bar) - gap - p(28.), p(28.));
            c.icon(Done, close, Icon::Close, 16.);
            let next = row(close.x - p(30.), p(28.));
            c.icon(Next, next, Icon::Down, 14.);
            let prev = row(next.x - p(31.), p(28.));
            c.icon(Prev, prev, Icon::Up, 14.);
            let count = if b.narrow { p(52.) } else { p(96.) };
            let field = row(bar.x + gap + p(6.), prev.x - count - bar.x - gap - p(9.));
            let status = if f.looking && f.hits.is_empty() {
                "Finding…".to_owned()
            } else if f.asked.is_none() {
                String::new()
            } else {
                format!("{}/{}{}", f.index.map_or(0, |i| i + 1), grouped(f.hits.len() as u64), if f.done { "" } else { "+" })
            };
            c.p.text(rect(right(field), bar.y, count, bar.height), &status, Style::Note, Align::Center, ch.secondary);
            return c.field(Find, field, &f.query, big.focus == Focus::Find && !self.terminal_focus, "Find");
        }
        (None, None)
    }

    /// Whether the bar under its top line shows, for the bounds.
    pub(super) fn big_bar(&self) -> bool {
        self.big().is_some_and(|b| b.find.is_some() || b.going.is_some())
    }

    pub(super) fn big_fit(&mut self, b: Bounds) {
        if let Some(big) = self.big_mut() {
            big.fit(b);
        }
    }

    /// What came for it; true where the view is to be drawn again.
    pub(super) fn big_came(&mut self, view: View) -> bool {
        let Some(big) = self.big_mut() else { return false };
        let any = big.poll(view);
        if let Some(said) = big.said.take() {
            self.say(said);
            self.wake_for_notice(view);
        }
        any
    }

    /// What a large file does with what comes.
    pub(super) fn big_input(&mut self, view: View, event: &Event, b: Bounds, theme: &crate::app::theme::Theme) -> Outcome {
        use Action::*;
        let mut a = None;
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) => a = self.big_key(view, k, b),
            Event::Text(t) | Event::Paste(t) => {
                if let Some(big) = self.big_mut() {
                    big.typed(t, matches!(event, Event::Paste(_)));
                }
            }
            Event::Marked { text, selected } => {
                if let Some(field) = self.big_mut().and_then(Big::field) {
                    field.composing = text.clone();
                    field.composing_cursor = *selected;
                }
            }
            Event::Copy => {
                if let Some(big) = self.big_mut() {
                    big.copy_or_field(view);
                }
            }
            Event::Scroll(s) if b.body.contains(s.x, s.y) && s.dy != 0. => {
                let by = if s.precise { -s.dy * b.scale / f64::from(b.step) } else { -s.dy };
                if let Some(big) = self.big_mut() {
                    big.scroll(by);
                }
            }
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::CloseTerminal) => a = Some(Close),
                Some(Command::Find | Command::UseSelectionForFind | Command::FindAndReplace) => a = Some(Find),
                Some(Command::FindNext) => a = Some(Next),
                Some(Command::FindPrevious) => a = Some(Prev),
                Some(Command::GoToLine) => a = Some(OpenGoing),
                Some(Command::SelectAll) => {
                    if let Some(big) = self.big_mut() {
                        big.select_all();
                    }
                }
                Some(command @ (Command::PageUp | Command::PageDown | Command::ScrollToTop | Command::ScrollToBottom)) => {
                    if let Some(big) = self.big_mut() {
                        match command {
                            Command::PageUp => big.scroll(-b.page()),
                            Command::PageDown => big.scroll(b.page()),
                            Command::ScrollToTop => big.go_start(),
                            _ => big.go_end(),
                        }
                    }
                }
                _ => {}
            },
            Event::Mouse(m) => {
                let scene = self.scene(b, theme, false);
                let hit = scene.hit(m.x, m.y);
                let shift = m.modifiers & SHIFT != 0;
                match m.kind {
                    MouseKind::Moved => {
                        self.hover = hit;
                        view.tool_tip(self.tip(hit, m.x, m.y).as_deref());
                        desktop::window::set_pointer(match hit {
                            Some(Code | Find | Going) => Pointer::Text,
                            None => Pointer::Arrow,
                            Some(_) => Pointer::Link,
                        });
                    }
                    MouseKind::Down if m.button == 0 => {
                        self.pressed = hit;
                        match hit {
                            Some(More) => {
                                self.pressed = None;
                                a = Some(More);
                            }
                            Some(Code) => {
                                if let Some(big) = self.big_mut() {
                                    big.press(b, m.x, m.y, shift, m.clicks);
                                }
                            }
                            Some(field @ (Find | Going)) => {
                                self.pressed = None;
                                if let Some(big) = self.big_mut() {
                                    big.focus = if field == Find { Focus::Find } else { Focus::Going };
                                }
                                if let (Some(r), Some(f)) = (scene.field, self.big_mut().and_then(Big::field)) {
                                    f.locate(m.x, r, b.scale, shift, m.clicks);
                                    f.dragging = true;
                                }
                            }
                            _ => {}
                        }
                    }
                    MouseKind::Dragged if m.button == 0 => {
                        if let Some(big) = self.big_mut() {
                            big.drag(b, m.x, m.y);
                        }
                        if let (Some(r), Some(f)) = (scene.field, self.big_mut().and_then(Big::field).filter(|f| f.dragging)) {
                            f.locate(m.x, r, b.scale, true, 1);
                        }
                    }
                    MouseKind::Up if m.button == 0 => {
                        if let Some(big) = self.big_mut() {
                            big.dragging = false;
                            if let Some(f) = big.field() {
                                f.dragging = false;
                            }
                        }
                        if let Some(pressed) = self.pressed.take().filter(|p| Some(*p) == hit && *p != Code) {
                            a = Some(pressed);
                        }
                    }
                    _ => {}
                }
            }
            Event::Left => {
                self.hover = None;
                view.tool_tip(None);
            }
            _ => {}
        }
        if a == Some(More)
            && let Some(&(_, under)) = self.scene(b, theme, false).hits.iter().find(|(hit, _)| *hit == More)
        {
            return Outcome::Menu(under);
        }
        if let Some(said) = self.big_mut().and_then(|big| big.said.take()) {
            self.say(said);
            self.wake_for_notice(view);
        }
        let result = a.map_or(Outcome::Stay, |a| self.big_act(view, a));
        view.request_frame();
        result
    }

    /// What its buttons and keys do; the rest as for any file.
    pub(super) fn big_act(&mut self, view: View, a: Action) -> Outcome {
        use Action::*;
        let Some(big) = self.big_mut() else { return Outcome::Stay };
        match a {
            Find => big.open_find(),
            Next => big.step(1),
            Prev => big.step(-1),
            Done => big.close_bar(),
            OpenGoing => big.open_going(),
            GoLine => big.go(),
            Check => big.reload(),
            CountAgain => big.count_again(),
            StopCount => big.stop_count(),
            _ => return self.activate(view, a),
        }
        if let Some(said) = self.big_mut().and_then(|big| big.said.take()) {
            self.say(said);
            self.wake_for_notice(view);
        }
        Outcome::Stay
    }

    fn big_key(&mut self, view: View, k: &desktop::window::Key, b: Bounds) -> Option<Action> {
        use Action::*;
        let big = self.big_mut()?;
        if k.composing {
            if let Some(f) = big.field() {
                f.insert(&k.text, false);
                big.edited();
            }
            return None;
        }
        let k = &*text_keys::plain(k, false);
        let shift = k.modifiers & SHIFT != 0;
        let cmd = k.modifiers & COMMAND != 0;
        let ctrl = k.modifiers & CONTROL != 0;
        let primary = cmd || ctrl && cfg!(target_os = "linux");
        let base = k.base.to_ascii_lowercase();
        let enter = matches!(k.code, 0x24 | 0x4c);
        if k.code == 0x35 {
            if k.repeat {
                return None;
            }
            if big.find.is_some() || big.going.is_some() {
                return Some(Done);
            }
            return Some(Cancel);
        }
        if ctrl && !cmd && !shift && base == "g" && (cfg!(target_os = "macos") || big.find.is_none()) {
            return Some(OpenGoing);
        }
        if primary {
            match base.as_str() {
                "a" if big.focus == Focus::Text => big.select_all(),
                "c" => big.copy_or_field(view),
                "f" if !shift => return Some(Find),
                "g" => return Some(if shift { Prev } else { Next }),
                "w" => return Some(Close),
                "v" if big.focus != Focus::Text => {
                    #[cfg(target_os = "linux")]
                    view.read_paste();
                }
                _ if big.focus != Focus::Text => {
                    if let Some(f) = big.field()
                        && f.edit_key(view, k)
                    {
                        big.edited();
                    }
                }
                _ => {}
            }
            return None;
        }
        match big.focus {
            Focus::Going if enter => return Some(GoLine),
            Focus::Find if enter => return Some(if shift { Prev } else { Next }),
            Focus::Find | Focus::Going if k.code == 0x30 => big.focus = Focus::Text,
            Focus::Find | Focus::Going => {
                if let Some(f) = big.field()
                    && f.edit_key(view, k)
                {
                    big.edited();
                }
            }
            Focus::Text => {
                let page = b.page();
                match k.code {
                    0x7e if cmd => big.go_start(),
                    0x7d if cmd => big.go_end(),
                    0x7e => big.scroll(-1.),
                    0x7d => big.scroll(1.),
                    0x74 => big.scroll(-page),
                    0x79 | 0x31 => big.scroll(if shift { -page } else { page }),
                    0x73 => big.go_start(),
                    0x77 => big.go_end(),
                    _ => {}
                }
            }
        }
        None
    }
}

impl Big {
    fn field(&mut self) -> Option<&mut TextField> {
        match self.focus {
            Focus::Find => self.find.as_mut().map(|f| &mut f.query),
            Focus::Going => self.going.as_mut(),
            Focus::Text => None,
        }
    }

    /// A letter typed into its field.
    fn typed(&mut self, t: &str, paste: bool) {
        if let Some(f) = self.field() {
            f.clear_composing();
            if f.insert(t, paste) {
                self.edited();
            }
        }
    }

    /// Its field changed: what Find looks for is looked for in a moment.
    fn edited(&mut self) {
        if self.focus == Focus::Find
            && let Some(f) = &mut self.find
        {
            f.typed = Some(Instant::now());
            self.waker.wake_after(FIND_AFTER + Duration::from_millis(10));
        }
    }

    /// All that its field says, where one has the keys, else all its text.
    fn select_all(&mut self) {
        if let Some(f) = self.field() {
            f.select_all();
            return;
        }
        self.chosen = Some((0, self.info.size));
        self.marked = None;
    }

    fn copy_or_field(&mut self, view: View) {
        if let Some(f) = self.field() {
            if let Some(s) = f.selected_text() {
                let _ = view.set_pasteboard_text(s);
            }
        } else {
            self.copy(view);
        }
    }

    /// To its end: the last row at the foot of the view.
    pub(super) fn go_end(&mut self) {
        self.goal = Some(Goal::Byte(self.info.size, (self.page - 1.).max(0.)));
        self.reach();
    }

    pub(super) fn go_start(&mut self) {
        self.goal = Some(Goal::Byte(0, 0.));
        self.reach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_keep_to_their_bytes_whatever_the_text() {
        // A long line of letters of two bytes, one of a byte that is no
        // UTF-8, a tab, and a line ended by CR LF.
        let mut data = "ğ".repeat(25).into_bytes();
        data.extend_from_slice(b"\nbad \xff byte\n\tin\r\nend");
        let rows = layout(&data, 1000, 7, false, false, 10);
        let starts: Vec<(u64, u64, u64, bool)> = rows.iter().map(|r| (r.start - 1000, r.end - 1000, r.line, r.first)).collect();
        assert_eq!(starts, [(0, 20, 7, false), (20, 40, 7, false), (40, 50, 7, false), (51, 61, 8, true), (62, 65, 9, true), (67, 70, 10, true)]);
        // Each row starts where a character does, and drawn it says what
        // its bytes are, the one that is no UTF-8 as a mark of its own.
        let (text, stops) = shown(&data[51..61]);
        assert_eq!(text, "bad \u{fffd} byte");
        assert_eq!(stops[5], (5, 7));
        // A segment that ends where a line starts has no row after it.
        assert_eq!(layout(b"one\ntwo\n", 0, 0, true, true, 80).len(), 2);
        assert_eq!(layout(b"one\ntwo\n", 0, 0, true, false, 80).len(), 3);
        // One line of a megabyte is many rows, none wider than the view.
        let long = vec![b'x'; 1 << 20];
        let rows = layout(&long, 0, 0, true, false, 100);
        assert_eq!(rows.len(), (1 << 20) / 100 + 1);
        assert!(rows.iter().all(|r| r.end - r.start <= 100));
        assert_eq!(grouped(1_234_567), "1,234,567");
    }
}
