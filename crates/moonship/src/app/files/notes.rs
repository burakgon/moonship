//! Notes on lines of any file of a project, for the agent: written on a
//! line or on lines chosen, in the source or in rendered Markdown; shown as
//! a card under their lines; kept in a file of their own beside the diff's
//! notes, which a Moonship of before never opens; and sent with the diff's
//! notes in one message.
use super::{
    Action, Files, Outcome,
    layout::{Bounds, Canvas, bottom, px, rect, right},
};
use crate::app::{
    card::{self, tint},
    glyphs::Style,
    kept, multiline,
    renderer::{Align, Mark},
    sidebar::Rect,
    talk::text::wrap_words,
    text_field::visible,
};
use crate::wire::{Reader, Writer};
use desktop::window::{Event, KeyKind, MouseKind, View, modifiers::*};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The name of their file, and the version of what it holds.
const KIND: &str = "file-notes";
const VERSION: u8 = 2;
/// The most lines one note is on, and notes a project keeps.
const LINES: usize = 400;
const MOST: usize = 200;
/// The most rows of a note's words its card shows.
const SHOWN: usize = 6;
const INTRO: &str = "Please review these notes against the current files. The quoted lines are as they were when I wrote each note.\n";
const TOO_LONG: &str = "That is too much for one message. Shorten a note or choose fewer lines.";
const NEWER: &str = "A newer Moonship keeps the notes of this project. Write them there.";
const DELETED: &str = "Note deleted";
const UNREADABLE: &str = "The notes of this project could not be read, so nothing is written over them.";

#[derive(Clone, Debug, Default)]
pub struct Note {
    pub path: String,
    /// Its lines, from 0, and their text as it was when it was written.
    pub start: usize,
    pub end: usize,
    pub lines: Vec<String>,
    pub body: String,
    /// Its lines are no longer in the file as they were.
    pub changed: bool,
    /// Which note it is while the App runs, never kept: a message for an
    /// agent takes off only the notes it holds.
    pub id: u64,
}

/// Notes are alike by what they say and where, whoever they are.
impl PartialEq for Note {
    fn eq(&self, other: &Note) -> bool {
        (&self.path, self.start, self.end, &self.lines, &self.body, self.changed) == (&other.path, other.start, other.end, &other.lines, &other.body, other.changed)
    }
}

impl Eq for Note {}

/// The next note's name for this run of the App.
fn fresh() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The notes on lines of files a message for an agent holds, as they were
/// when Send was pressed: only these leave their cards once it is in.
#[derive(Clone, Debug)]
pub struct InMessage {
    pub place: PathBuf,
    pub notes: Vec<Note>,
}

impl InMessage {
    /// Those that wait at `place` now, if any do.
    pub fn waiting(place: PathBuf) -> Option<InMessage> {
        let notes = waiting(&place);
        (!notes.is_empty()).then_some(InMessage { place, notes })
    }
}

impl Note {
    fn write(&self, w: &mut Writer) {
        w.str(&self.path).u64(self.start as u64).u64(self.end as u64).strs(&self.lines).str(&self.body).u32(self.changed.into());
    }

    fn read(r: &mut Reader<'_>) -> Option<Note> {
        let path = r.str().filter(|p| crate::review::files::wide(p))?;
        let (start, end) = (usize::try_from(r.u64()?).ok()?, usize::try_from(r.u64()?).ok()?);
        let lines = r.strs()?;
        if lines.is_empty() || lines.len() > LINES || end.checked_sub(start)? + 1 != lines.len() {
            return None;
        }
        let body = r.str()?;
        let changed = match r.u32()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some(Note { path, start, end, lines, body, changed, id: fresh() })
    }

    /// The file and its lines, as they are counted where they are read.
    pub fn title(&self) -> String {
        let path = visible(&self.path);
        if self.start == self.end { format!("{path}#{}", self.start + 1) } else { format!("{path}#{}–#{}", self.start + 1, self.end + 1) }
    }

    /// Goes along with its lines to the nearest place they are whole in
    /// `lines`, or stays and says they changed: whether any of that did.
    fn settle(&mut self, lines: &[&str]) -> bool {
        let n = self.lines.len();
        let here = |at: usize| lines.get(at..at + n).is_some_and(|there| there.iter().zip(&self.lines).all(|(a, b)| a == b));
        let before = (self.start, self.changed);
        if here(self.start) {
            self.changed = false;
        } else if let Some(at) = (0..lines.len().saturating_sub(n - 1)).filter(|&at| lines[at] == self.lines[0] && here(at)).min_by_key(|&at| at.abs_diff(self.start)) {
            (self.start, self.end, self.changed) = (at, at + n - 1, false);
        } else {
            self.changed = true;
        }
        (self.start, self.changed) != before
    }
}

/// The notes of a project's files.
#[derive(Debug, Default)]
pub struct Book {
    pub notes: Vec<Note>,
    /// What an agent was given last, and the note deleted last, each by
    /// where it was: there to bring back.
    sent: Vec<(usize, Note)>,
    deleted: Option<(usize, Note)>,
    /// Its file is of a newer Moonship: nothing is written over it.
    newer: bool,
    /// Its file is there and could not be read: nothing is written over it.
    unreadable: bool,
    /// Something changed that its file does not have yet.
    changed: bool,
}

/// What a kept file holds: the notes, and the computer and folder of the
/// project they are of (none in a file of the first version).
#[derive(Debug, PartialEq, Eq)]
enum Kept {
    Notes(Vec<Note>, Option<[String; 2]>),
    Newer,
    Rubbish,
}

fn encode(notes: &[Note], at: &[String; 2]) -> Vec<u8> {
    if notes.is_empty() {
        return Vec::new();
    }
    let mut w = Writer::default();
    w.tag(VERSION).str(&at[0]).str(&at[1]).u32(notes.len() as u32);
    notes.iter().for_each(|note| note.write(&mut w));
    w.finish()
}

fn decode(bytes: &[u8]) -> Kept {
    let (Some(head), Some(body)) = (bytes.get(..4).and_then(|h| <[u8; 4]>::try_from(h).ok()), bytes.get(4..)) else { return Kept::Rubbish };
    if u32::from_le_bytes(head) as usize != body.len() {
        return Kept::Rubbish;
    }
    let mut r = Reader(body);
    let version = match r.u8() {
        Some(v) if v > VERSION => return Kept::Newer,
        Some(v @ 1..=VERSION) => v,
        _ => return Kept::Rubbish,
    };
    let notes = |mut r: Reader<'_>| {
        let at = if version >= 2 { Some([r.str()?, r.str()?]) } else { None };
        let count = r.u32()? as usize;
        if count > MOST || count > r.0.len() / 40 {
            return None;
        }
        let notes = (0..count).map(|_| Note::read(&mut r)).collect::<Option<Vec<_>>>()?;
        r.end(Kept::Notes(notes, at))
    };
    notes(r).unwrap_or(Kept::Rubbish)
}

/// The books of the projects whose notes were read, by where they are
/// kept: every window of the App has the same.
static BOOKS: Mutex<Vec<(PathBuf, Book)>> = Mutex::new(Vec::new());
/// The computer and folder of the project whose notes are kept at a place.
static WHERE: Mutex<Vec<(PathBuf, [String; 2])>> = Mutex::new(Vec::new());

/// Where the notes of the files of a project on a computer are kept.
pub fn place(computer: &str, root: &str) -> Option<PathBuf> {
    let place = kept::path(KIND, &[computer, root])?;
    let mut known = WHERE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !known.iter().any(|(p, _)| *p == place) {
        known.push((place.clone(), [computer.to_owned(), root.to_owned()]));
    }
    Some(place)
}

fn place_of(place: &Path) -> [String; 2] {
    let known = WHERE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    known.iter().find(|(p, _)| p == place).map(|(_, at)| at.clone()).unwrap_or_default()
}

/// Does `f` to the notes kept at `place`, which are read first if they
/// were not, and written down after if it changed them.
fn with<T>(place: &Path, f: impl FnOnce(&mut Book) -> T) -> T {
    let mut books = BOOKS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = match books.iter().position(|(p, _)| p == place) {
        Some(at) => at,
        None => {
            let book = match kept::read(place).map(|bytes| bytes.map(|bytes| decode(&bytes))) {
                Ok(None) => Book::default(),
                Ok(Some(Kept::Notes(notes, _))) => Book { notes, ..Book::default() },
                Ok(Some(Kept::Newer)) => Book { newer: true, ..Book::default() },
                Ok(Some(Kept::Rubbish)) | Err(_) => Book { unreadable: true, ..Book::default() },
            };
            books.push((place.to_owned(), book));
            books.len() - 1
        }
    };
    let book = &mut books[at].1;
    let out = f(book);
    if std::mem::take(&mut book.changed) && !book.newer && !book.unreadable {
        let _ = kept::put(place, &encode(&book.notes, &place_of(place)));
    }
    out
}

/// Once, as a window opens: in a notes file nobody came back to for ninety
/// days, the notes on files that are gone go, and the file with its last.
/// Notes on a file that is there stay, and so do those of another computer
/// and of a project whose folder is not there (`kept::gone`).
pub fn tidy() {
    let Some(folder) = kept::place(KIND) else { return };
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = entry.path();
        if kept::left_partial(&entry) {
            let _ = std::fs::remove_file(&file);
            continue;
        }
        if kept::partial(&entry.file_name()) || !entry.metadata().is_ok_and(|meta| meta.is_file() && kept::old(&meta)) {
            continue;
        }
        let Ok(Some(bytes)) = kept::read(&file) else { continue };
        let Kept::Notes(mut notes, Some(at)) = decode(&bytes) else { continue };
        let [computer, root] = &at;
        if computer != "local" || root.is_empty() {
            continue;
        }
        let before = notes.len();
        notes.retain(|note| !kept::gone(root, &note.path));
        if notes.len() != before {
            let _ = kept::put(&file, &encode(&notes, &at));
        }
    }
}

/// How many notes on lines of files wait to be sent.
pub fn count(place: &Path) -> usize {
    with(place, |book| book.notes.len())
}

/// The notes that wait to be sent.
pub fn waiting(place: &Path) -> Vec<Note> {
    with(place, |book| book.notes.clone())
}

/// An agent has the notes of `message` in its prompt: those of them still
/// there as they were sent leave, and can be brought back. A note written
/// or changed since Send was pressed stays. How many left: none leaves
/// nothing to bring back but what was there to before.
pub fn given(message: &InMessage) -> usize {
    with(&message.place, |book| {
        let sent = |note: &Note| message.notes.iter().any(|n| n.id == note.id && n.path == note.path && n.lines == note.lines && n.body == note.body);
        let (mut left, mut kept) = (Vec::new(), Vec::with_capacity(book.notes.len()));
        for (at, note) in book.notes.drain(..).enumerate() {
            if sent(&note) {
                left.push((at, note));
            } else {
                kept.push(note);
            }
        }
        book.notes = kept;
        let count = left.len();
        if count > 0 {
            book.sent = left;
            book.changed = true;
        }
        count
    })
}

/// The notes an agent was given last come back as they were, where they
/// were: how many.
pub fn bring_back(place: &Path) -> usize {
    with(place, |book| {
        let sent = std::mem::take(&mut book.sent);
        let count = sent.len();
        for (at, note) in sent {
            book.notes.insert(at.min(book.notes.len()), note);
        }
        book.changed |= count > 0;
        count
    })
}

/// The words for an agent: the diff's notes, if there are any, and then
/// those on lines of files, each with its lines as they were.
pub fn bundle(diff: Option<String>, notes: &[Note]) -> Result<String, &'static str> {
    let mut out = match diff {
        Some(words) if notes.is_empty() => return Ok(words),
        Some(mut words) => {
            words.push_str("\nNotes on lines of files, quoted as they were when written:\n");
            words
        }
        None => INTRO.to_owned(),
    };
    for (i, note) in notes.iter().enumerate() {
        let changed = if note.changed { " (these lines have changed since)" } else { "" };
        out.push_str(&format!("\n{}. {}{changed}\n", i + 1, note.title()));
        for line in &note.lines {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(note.body.trim());
        out.push('\n');
        if out.len() > crate::consult::QUESTION - 512 {
            return Err(TOO_LONG);
        }
    }
    Ok(out)
}

/// A note being written on lines of the file in front: a new one, or one
/// kept, by where it is in its book.
pub(super) struct Writing {
    pub start: usize,
    pub end: usize,
    pub body: multiline::Editor,
    pub index: Option<usize>,
    pub problem: Option<&'static str>,
}

/// A note's card under its lines, in rows of the file's lines.
struct Card {
    index: usize,
    line: usize,
    words: Vec<String>,
    rows: usize,
    note: Note,
}

impl Files {
    /// Where the notes of this project's files are kept.
    pub fn notes_place(&self) -> Option<PathBuf> {
        let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root);
        place(self.connection.name(), root)
    }

    /// How many notes wait to be sent: on lines of files, and on the diff.
    pub fn notes_waiting(&self) -> usize {
        self.notes_place().map_or(0, |place| count(&place)) + self.diff_notes
    }

    /// The notes on lines of the file in front, by where they are kept.
    fn notes_here(&self) -> Vec<(usize, Note)> {
        let (Some(place), Some(e)) = (self.notes_place(), &self.editor) else { return Vec::new() };
        with(&place, |book| book.notes.iter().enumerate().filter(|(_, n)| n.path == e.doc.path).map(|(i, n)| (i, n.clone())).collect())
    }

    /// Notes go along with their lines once the text changed.
    pub(super) fn settle_notes(&mut self) {
        let Some(e) = &self.editor else { return };
        let stamp = e.stamp();
        if std::mem::replace(&mut self.notes_seen, stamp) == stamp {
            return;
        }
        let (Some(place), Some(e)) = (self.notes_place(), &self.editor) else { return };
        let path = &e.doc.path;
        if !with(&place, |book| book.notes.iter().any(|n| &n.path == path)) {
            return;
        }
        let lines: Vec<&str> = e.field.value.split('\n').collect();
        with(&place, |book| {
            for note in book.notes.iter_mut().filter(|n| &n.path == path) {
                book.changed |= note.settle(&lines);
            }
        });
    }

    /// The width of a card, from the gutter to the edge.
    fn card_width(b: Bounds) -> i32 {
        right(b.body) - px(b.scale, 14.) - (b.code.x - px(b.scale, 8.))
    }

    fn cards(&self, b: Bounds) -> Vec<Card> {
        let Some(e) = self.editor.as_ref().filter(|_| !self.previewing() && self.table.is_none()) else { return Vec::new() };
        let last = e.lines.len().saturating_sub(1);
        let width = f64::from(Self::card_width(b) - px(b.scale, 24.)).max(40.) / b.scale;
        let mut cards: Vec<Card> = self
            .notes_here()
            .into_iter()
            .map(|(index, note)| {
                let mut words = wrap_words(note.body.trim(), Style::Message, width);
                if words.len() > SHOWN {
                    words.truncate(SHOWN);
                    words[SHOWN - 1].push('…');
                }
                let rows = 1 + words.len().max(1) + usize::from(note.changed);
                Card { index, line: note.end.min(last), words, rows, note }
            })
            .collect();
        cards.sort_by_key(|card| (card.line, card.index));
        cards
    }

    /// Room under the lines of the notes for their cards.
    pub(super) fn lay_notes(&mut self, b: Bounds) {
        let mut gaps: Vec<(usize, usize)> = Vec::new();
        for card in self.cards(b) {
            match gaps.last_mut() {
                Some(gap) if gap.0 == card.line => gap.1 += card.rows,
                _ => gaps.push((card.line, card.rows)),
            }
        }
        if let Some(e) = &mut self.editor {
            e.gaps = gaps;
        }
    }

    /// The cards of the notes, under their lines.
    pub(super) fn draw_notes(&self, c: &mut Canvas, b: Bounds) {
        let Some(e) = &self.editor else { return };
        let p = |x| px(b.scale, x);
        let ch = c.theme.chrome;
        let width = Self::card_width(b);
        c.p.marks.push(Mark::Clip(Some(b.body)));
        let (mut stacked, mut under) = (0, None);
        for card in self.cards(b) {
            if under != Some(card.line) {
                stacked = 0;
            }
            let row = e.rows.partition_point(|r| r.line <= card.line).max(1) - 1;
            let top = b.row(e.shown(row) + 1 + stacked, e.top).y;
            (stacked, under) = (stacked + card.rows, Some(card.line));
            let height = card.rows as i32 * b.step;
            if top > bottom(b.body) || top + height < b.body.y {
                continue;
            }
            let r = rect(b.code.x - p(8.), top + p(3.), width, height - p(6.));
            card::small(r, 8., b.scale, c.theme, c.p.marks);
            let index = card.index.min(u16::MAX as usize) as u16;
            // A press on it opens it; its buttons come after, and are
            // found first.
            c.hit(Action::Note(index), r);
            // Its rows a little closer than the code's, so that its text
            // keeps a margin at the foot as at the head.
            let pad = p(5.);
            let step = (r.height - pad * 2) / card.rows.max(1) as i32;
            let line = |n: usize| rect(r.x + p(12.), r.y + pad + n as i32 * step, r.width - p(24.), step);
            let lines = if card.note.start == card.note.end { format!("Note on line {}", card.note.start + 1) } else { format!("Note on lines {}–{}", card.note.start + 1, card.note.end + 1) };
            let head = line(0);
            let delete = (Style::Message.wide("Delete") * b.scale).ceil() as i32 + p(16.);
            let edit = (Style::Message.wide("Edit") * b.scale).ceil() as i32 + p(16.);
            let at = |x: i32, w: i32| rect(x, head.y + (head.height - p(20.)) / 2, w, p(20.));
            let remove = at(right(head) - delete + p(8.), delete);
            let change = at(remove.x - p(4.) - edit, edit);
            c.p.text(rect(head.x, head.y, change.x - head.x - p(8.), head.height), &lines, Style::Note, Align::Start, ch.tertiary);
            c.button(Action::Note(index), change, "Edit", Style::Message, ch.secondary);
            c.button(Action::RemoveNote(index), remove, "Delete", Style::Message, ch.secondary);
            for (n, words) in card.words.iter().enumerate() {
                c.p.text(line(n + 1), words, Style::Message, Align::Start, ch.label);
            }
            if card.note.changed {
                let said = "Its lines have changed since it was written.";
                c.p.text(line(card.rows - 1), said, Style::Note, Align::Start, c.theme.status_label("blocked"));
            }
        }
        c.p.marks.push(Mark::Clip(None));
    }

    /// Where the note being written is: under its lines, else over them,
    /// else at the foot; and its field.
    fn sheet(&self, b: Bounds) -> Option<(Rect, Rect)> {
        let (w, e) = (self.writing.as_ref()?, self.editor.as_ref()?);
        let p = |x| px(b.scale, x);
        let width = (b.body.width - p(28.)).min(p(520.)).max(p(120.));
        let x = (b.code.x - p(8.)).min(right(b.body) - p(14.) - width).max(b.body.x + p(6.));
        let text = w.body.height(width, b.scale).clamp(p(39.), p(186.));
        let height = (text + p(42.)).min(b.body.height);
        let span = (!self.previewing() && self.table.is_none()).then(|| {
            let start = e.rows.partition_point(|r| r.line < w.start);
            let end = e.rows.partition_point(|r| r.line <= w.end).max(start + 1);
            (b.row(e.shown(start), e.top).y, bottom(b.row(e.shown(end - 1), e.top)))
        });
        let y = match span {
            Some((_, below)) if below + p(6.) + height <= bottom(b.body) - p(6.) => below + p(6.),
            Some((over, _)) if over - p(6.) - height >= b.body.y + p(4.) => over - p(6.) - height,
            _ => bottom(b.body) - height - p(14.),
        };
        let sheet = rect(x, y.max(b.body.y), width, height);
        Some((sheet, rect(sheet.x, sheet.y, sheet.width, height - p(42.))))
    }

    /// The note being written, with what keeps it and what leaves it.
    pub(super) fn draw_writing(&self, c: &mut Canvas, b: Bounds, keys: bool) -> Option<Rect> {
        let (w, (sheet, field)) = (self.writing.as_ref()?, self.sheet(b)?);
        let p = |x| px(b.scale, x);
        let ch = c.theme.chrome;
        card::small(sheet, 12., b.scale, c.theme, c.p.marks);
        c.hit(Action::NoteBody, sheet);
        let caret = w.body.draw_focused(&mut c.p, field, c.theme, "What should the agent know about these lines?", keys);
        let row = rect(sheet.x + p(8.), bottom(sheet) - p(36.), sheet.width - p(16.), p(28.));
        let save = if w.index.is_some() { "Save" } else { "Add Note" };
        let key = (Style::Message.wide("⏎") * b.scale).ceil() as i32;
        let width = (Style::Message.wide(save) * b.scale).ceil() as i32 + key + p(30.);
        let main = rect(right(row) - width, row.y, width, row.height);
        if w.body.field.value.trim().is_empty() {
            c.p.fill(main, 8., tint(ch.label, 0x12));
            c.p.text(main, save, Style::Message, Align::Center, ch.tertiary);
        } else {
            c.button_key(Action::SaveNote, main, save, "⏎");
        }
        let width = (Style::Message.wide("Cancel") * b.scale).ceil() as i32 + p(24.);
        let cancel = rect(main.x - p(6.) - width, row.y, width, row.height);
        c.button(Action::CancelNote, cancel, "Cancel", Style::Message, ch.label);
        let mut left = row.x + p(4.);
        if let Some(index) = w.index {
            let width = (Style::Message.wide("Delete") * b.scale).ceil() as i32 + p(24.);
            c.button(Action::RemoveNote(index.min(u16::MAX as usize) as u16), rect(row.x, row.y, width, row.height), "Delete", Style::Message, ch.label);
            left = row.x + width + p(10.);
        }
        if let Some(problem) = w.problem {
            c.p.text(rect(left, row.y, cancel.x - p(8.) - left, row.height), problem, Style::Note, Align::Start, c.theme.status_label("error"));
        }
        keys.then_some(caret)
    }

    /// A note on the lines chosen, or on the line of the cursor: the one
    /// there already, or what was typed for them and left.
    pub(super) fn add_note(&mut self) {
        let (Some(place), Some(e)) = (self.notes_place(), &self.editor) else { return };
        match with(&place, |book| (book.newer, book.unreadable)) {
            (true, _) => return self.say(NEWER),
            (_, true) => return self.say(UNREADABLE),
            _ => {}
        }
        let (start, end) = e.line_span();
        if end - start + 1 > LINES {
            return self.say("Choose at most 400 lines for a note.");
        }
        let path = e.doc.path.clone();
        let same = with(&place, |book| book.notes.iter().position(|n| n.path == path && !n.changed && (n.start, n.end) == (start, end)));
        if let Some(index) = same {
            return self.edit_note(index);
        }
        let draft = self.drafts.iter().position(|d| d.0 == path && (d.1, d.2) == (start, end)).map(|at| self.drafts.remove(at).3);
        self.writing = Some(Writing { start, end, body: multiline::Editor::new(draft.unwrap_or_default()), index: None, problem: None });
    }

    /// The note kept at `index`, opened to be changed.
    pub(super) fn edit_note(&mut self, index: usize) {
        let Some(place) = self.notes_place() else { return };
        let Some(note) = with(&place, |book| book.notes.get(index).cloned()) else { return };
        self.leave_note();
        self.writing = Some(Writing { start: note.start, end: note.end, body: multiline::Editor::new(note.body), index: Some(index), problem: None });
    }

    /// Keeps the note written, when there is anything in it and the
    /// message would still go: the lines as they are now with it.
    pub(super) fn save_note(&mut self) {
        let (Some(place), Some(e), Some(w)) = (self.notes_place(), &self.editor, &self.writing) else { return };
        let body = w.body.field.value.trim().to_owned();
        if body.is_empty() {
            self.writing = None;
            return;
        }
        let path = e.doc.path.clone();
        let lines: Vec<String> = (w.start..=w.end).map(|line| {
            let from = e.lines.get(line).copied().unwrap_or(e.field.value.len());
            let to = e.lines.get(line + 1).map_or(e.field.value.len(), |next| next - 1);
            e.field.value.get(from..to.max(from)).unwrap_or("").to_owned()
        }).collect();
        let (start, end, index) = (w.start, w.end, w.index);
        let done = with(&place, |book| {
            let mut notes = book.notes.clone();
            let full = notes.len() >= MOST;
            match index.and_then(|at| notes.get_mut(at)) {
                // A note changed keeps the lines it was written on.
                Some(old) => old.body = body,
                None if full => return Err("That is as many notes as a project keeps. Send them first."),
                None => notes.push(Note { path, start, end, lines, body, changed: false, id: fresh() }),
            }
            bundle(None, &notes)?;
            (book.notes, book.changed) = (notes, true);
            Ok(())
        });
        match done {
            Ok(()) => {
                self.writing = None;
                if let Some(e) = &mut self.editor {
                    e.field.anchor = e.field.cursor;
                }
            }
            Err(problem) => {
                if let Some(w) = &mut self.writing {
                    w.problem = Some(problem);
                }
            }
        }
    }

    /// Leaves the note as it was; a new one keeps what was typed for its
    /// lines, while the file is open.
    pub(super) fn leave_note(&mut self) {
        let Some(w) = self.writing.take() else { return };
        let body = w.body.field.value;
        if w.index.is_none() && !body.trim().is_empty()
            && let Some(e) = &self.editor
        {
            self.drafts.push((e.doc.path.clone(), w.start, w.end, body));
        }
    }

    pub(super) fn remove_note(&mut self, index: usize) {
        let Some(place) = self.notes_place() else { return };
        with(&place, |book| {
            if index < book.notes.len() {
                book.deleted = Some((index, book.notes.remove(index)));
                book.changed = true;
            }
        });
        if self.writing.as_ref().is_some_and(|w| w.index.is_some()) {
            self.writing = None;
        }
        self.say(DELETED);
    }

    /// Whether the head offers Undo for the note just deleted.
    pub(super) fn note_undo(&self) -> bool {
        self.notice() == Some(DELETED) && self.notes_place().is_some_and(|place| with(&place, |book| book.deleted.is_some()))
    }

    /// The note deleted last comes back as it was, where it was.
    pub(super) fn undelete_note(&mut self) {
        let Some(place) = self.notes_place() else { return };
        let back = with(&place, |book| {
            let (at, note) = book.deleted.take()?;
            book.notes.insert(at.min(book.notes.len()), note);
            book.changed = true;
            Some(())
        });
        if back.is_some() {
            self.say("Note brought back");
        }
    }

    /// What the note being written does with an event, if it takes it.
    pub(super) fn writing_input(&mut self, view: View, event: &Event, b: Bounds, theme: &crate::app::theme::Theme) -> Option<Outcome> {
        let (_, field) = self.sheet(b)?;
        let scale = b.scale;
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                let enter = matches!(k.code, 0x24 | 0x4c) && !k.composing;
                let w = self.writing.as_mut()?;
                if k.code == 0x35 && !k.composing {
                    self.leave_note();
                } else if enter && k.modifiers & SHIFT == 0 && k.modifiers & OPTION == 0 {
                    if !k.repeat {
                        self.save_note();
                    }
                } else {
                    w.problem = None;
                    w.body.key(view, k, field, scale);
                }
            }
            Event::Text(text) | Event::Paste(text) => {
                let w = self.writing.as_mut()?;
                w.problem = (!w.body.insert(text)).then_some(TOO_LONG);
            }
            Event::Marked { text, selected } => {
                let w = self.writing.as_mut()?;
                w.body.field.composing.clone_from(text);
                w.body.field.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(text) = self.writing.as_ref()?.body.field.selected_text() {
                    let _ = view.set_pasteboard_text(text);
                }
            }
            Event::Command(n) if crate::app::menus::Command::numbered(*n) == Some(crate::app::menus::Command::SelectAll) => self.writing.as_mut()?.body.select_all(),
            Event::Scroll(s) if self.sheet(b)?.0.contains(s.x, s.y) => self.writing.as_ref()?.body.scroll(s.dy, s.precise, field, scale),
            Event::Mouse(m) => {
                let (sheet, _) = self.sheet(b)?;
                let at = self.scene(b, theme, false).hit(m.x, m.y);
                match m.kind {
                    MouseKind::Down if !sheet.contains(m.x, m.y) => {
                        // A press elsewhere leaves it, and goes on to what
                        // it was on.
                        self.leave_note();
                        return None;
                    }
                    MouseKind::Down | MouseKind::Up if matches!(at, Some(Action::SaveNote | Action::CancelNote | Action::RemoveNote(_))) => {
                        if m.kind == MouseKind::Down {
                            self.pressed = at;
                        } else if self.pressed.take() == at {
                            match at {
                                Some(Action::SaveNote) => self.save_note(),
                                Some(Action::CancelNote) => self.leave_note(),
                                Some(Action::RemoveNote(i)) => self.remove_note(usize::from(i)),
                                _ => {}
                            }
                        }
                    }
                    MouseKind::Moved => {
                        self.hover = at;
                        return None;
                    }
                    _ => {
                        self.writing.as_mut()?.body.mouse(m, field, scale);
                    }
                }
            }
            _ => return None,
        }
        view.request_frame();
        Some(Outcome::Stay)
    }

    /// Lines of the screen in the description: the cards and the note
    /// being written.
    /// The note being written, wherever it is written over.
    pub(super) fn describe_writing(&self, b: Bounds, out: &mut String) {
        use std::fmt::Write as _;
        if let (Some(w), Some((sheet, _))) = (&self.writing, self.sheet(b)) {
            let _ = writeln!(out, "file-note-writing {}-{} {sheet} {}", w.start + 1, w.end + 1, w.body.field.value.replace('\n', "⏎"));
        }
    }

    pub(super) fn describe_notes(&self, b: Bounds, out: &mut String) {
        use std::fmt::Write as _;
        let Some(e) = &self.editor else { return };
        let mut stacked = (0, None);
        for card in self.cards(b) {
            if stacked.1 != Some(card.line) {
                stacked.0 = 0;
            }
            let row = e.rows.partition_point(|r| r.line <= card.line).max(1) - 1;
            let r = b.clipped(b.row(e.shown(row) + 1 + stacked.0, e.top));
            stacked = (stacked.0 + card.rows, Some(card.line));
            let _ = writeln!(out, "file-note {}-{} {r} changed={} {}", card.note.start + 1, card.note.end + 1, card.note.changed, card.note.body.replace('\n', "⏎"));
        }
        let waiting = self.notes_waiting();
        if waiting > 0 {
            let _ = writeln!(out, "file-notes-waiting {waiting}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notes_file_of_rubbish_is_none_and_one_of_a_newer_moonship_is_left_alone() {
        let note = |n: usize| Note { path: "src/a b.rs".into(), start: n, end: n + 1, lines: vec!["one".into(), "two ✓".into()], body: "Why?".into(), changed: n == 3, id: 0 };
        let at = ["local".to_owned(), "/tmp/orbit".to_owned()];
        let bytes = encode(&[note(0), note(3)], &at);
        assert_eq!(decode(&bytes), Kept::Notes(vec![note(0), note(3)], Some(at)));
        // Cut anywhere, or one byte changed in its counts, it is rubbish.
        for end in 0..bytes.len() {
            assert_eq!(decode(&bytes[..end]), Kept::Rubbish, "{end}");
        }
        let mut lie = bytes.clone();
        lie[5] = 0xff;
        assert_eq!(decode(&lie), Kept::Rubbish);
        assert_eq!(decode(b"\x03\0\0\0\x01bc"), Kept::Rubbish);
        // A newer version's file: neither read nor written over.
        let mut newer = bytes.clone();
        newer[4] = VERSION + 1;
        assert_eq!(decode(&newer), Kept::Newer);
        let folder = std::env::temp_dir().join(format!("ms-notes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("newer");
        std::fs::write(&file, &newer).unwrap();
        assert_eq!(count(&file), 0);
        with(&file, |book| {
            book.notes.push(note(7));
            book.changed = true;
        });
        assert_eq!(std::fs::read(&file).unwrap(), newer);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_notes_file_that_could_not_be_read_is_never_written_over() {
        let folder = std::env::temp_dir().join(format!("ms-unread-notes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("rubbish");
        std::fs::write(&file, b"not notes").unwrap();
        assert_eq!(count(&file), 0);
        with(&file, |book| {
            book.notes.push(Note { path: "a.rs".into(), start: 0, end: 0, lines: vec!["one".into()], body: "Why?".into(), changed: false, id: 0 });
            book.changed = true;
        });
        let kept = std::fs::read(&file).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(kept, b"not notes");
    }
}
