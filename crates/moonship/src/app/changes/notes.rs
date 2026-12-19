//! Notes on lines of a diff. They stay, each with the lines it is about as
//! they were when it was written, until an Agent has them or the user takes
//! them away. A file keeps them while no window is open.
use super::{
    Changes, Connection, From, Source,
    diff::{Diff, Trace, visible},
};
use crate::{
    app::{kept, multiline, projects::Projects},
    consult::QUESTION,
    wire::{Reader, Writer},
};
use std::path::PathBuf;

/// Which diff lines are of, and the file. An older computer tells apart what
/// is staged of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Place {
    pub from: From,
    pub path: String,
    pub staged: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Note {
    pub place: Place,
    pub digest: [u8; 32],
    pub start: usize,
    pub end: usize,
    pub lines: Vec<Trace>,
    /// Its lines are no longer in the file as it is now.
    pub lost: bool,
    /// Where they are, and in which commits.
    pub title: String,
    pub within: String,
    pub quote: String,
    pub body: String,
}

impl Note {
    fn write(&self, w: &mut Writer) {
        let (kind, commit) = match &self.place.from {
            From::Working => (0, &[][..]),
            From::Commit(key) => (1, &key[..]),
            From::Branch => (2, &[][..]),
        };
        w.u32(kind).bytes(commit).str(&self.place.path).u32(self.place.staged.into());
        w.bytes(&self.digest).u64(self.start as u64).u64(self.end as u64).u32(self.lines.len() as u32);
        for (went, text) in &self.lines {
            w.u32((*went).into()).str(text);
        }
        w.u32(self.lost.into()).str(&self.title).str(&self.within).str(&self.quote).str(&self.body);
    }

    fn read(r: &mut Reader<'_>) -> Option<Note> {
        let (kind, commit) = (r.u32()?, r.bytes()?);
        let from = match kind {
            0 => From::Working,
            1 => From::Commit(commit.try_into().ok()?),
            2 => From::Branch,
            _ => return None,
        };
        let place = Place { from, path: r.str()?, staged: r.u32()? != 0 };
        let (digest, start, end) = (r.bytes()?.try_into().ok()?, r.u64()? as usize, r.u64()? as usize);
        let count = r.u32()? as usize;
        if count > r.0.len() / 8 || end.checked_sub(start)? + 1 != count {
            return None;
        }
        let lines = (0..count).map(|_| Some((r.u32()? != 0, r.str()?))).collect::<Option<_>>()?;
        Some(Note { place, digest, start, end, lines, lost: r.u32()? != 0, title: r.str()?, within: r.str()?, quote: r.str()?, body: r.str()? })
    }

    /// Goes along with its lines to where they are in another version.
    fn settle(&mut self, diff: &Diff) {
        if std::mem::replace(&mut self.digest, diff.patch.digest) == diff.patch.digest {
            return;
        }
        let Some(start) = diff.find(&self.lines, self.start) else {
            self.lost = true;
            return;
        };
        (self.start, self.end, self.lost) = (start, start + self.lines.len() - 1, false);
        if let Ok((title, _)) = diff.selection(self.start, self.end) {
            self.title = title;
        }
    }
}

#[derive(Debug)]
pub(super) struct Editor {
    pub note: Note,
    pub body: multiline::Editor,
    /// The note that is changed, if it is not a new one.
    pub index: Option<usize>,
    pub problem: Option<&'static str>,
}

#[derive(Default)]
pub(super) struct Review {
    pub notes: Vec<Note>,
    pub editor: Option<Editor>,
    /// What was typed and left. It is there again for the same lines.
    drafts: Vec<Note>,
    /// Notes to bring back: those removed last, or all an Agent was given.
    pub removed: Vec<(usize, Note)>,
    /// It only rises: every time there is something else to show.
    pub edition: u64,
}

impl Review {
    fn empty(&self) -> bool {
        self.notes.is_empty() && self.removed.is_empty() && self.editor.is_none() && self.drafts.is_empty()
    }

    /// What has to be there when a window opens again: the notes, then what
    /// was typed and not saved. Nothing, if there is nothing.
    fn encode(&self) -> Vec<u8> {
        let typed = self.editor.iter().filter(|editor| !editor.body.field.value.trim().is_empty());
        let typed: Vec<_> = typed.map(|editor| Note { body: editor.body.field.value.clone(), ..editor.note.clone() }).collect();
        if self.notes.is_empty() && self.drafts.is_empty() && typed.is_empty() {
            return Vec::new();
        }
        let mut w = Writer::default();
        w.tag(1).u32(self.notes.len() as u32);
        self.notes.iter().for_each(|note| note.write(&mut w));
        w.u32((self.drafts.len() + typed.len()) as u32);
        self.drafts.iter().chain(&typed).for_each(|note| note.write(&mut w));
        w.finish()
    }

    fn decode(bytes: &[u8]) -> Option<Review> {
        let mut r = Reader(bytes.get(4..)?);
        (r.u8()? == 1).then_some(())?;
        let some = |r: &mut Reader<'_>| {
            let count = r.u32()? as usize;
            (count <= r.0.len() / 32).then_some(())?;
            (0..count).map(|_| Note::read(r)).collect::<Option<Vec<_>>>()
        };
        let (notes, drafts) = (some(&mut r)?, some(&mut r)?);
        r.end(Review { notes, drafts, ..Review::default() })
    }

    /// An Agent has them in its prompt now, or the user wants none of them.
    /// They can still be brought back.
    pub fn clear(&mut self) {
        if !self.notes.is_empty() {
            self.removed = self.notes.drain(..).enumerate().collect();
            self.edition += 1;
        }
    }

    pub fn remove(&mut self, at: usize) {
        if at < self.notes.len() {
            self.removed = vec![(at, self.notes.remove(at))];
            self.edition += 1;
        }
    }

    pub fn bring_back(&mut self) {
        for (at, note) in std::mem::take(&mut self.removed) {
            self.notes.insert(at.min(self.notes.len()), note);
        }
        self.edition += 1;
    }

    /// Leaves what is written as it is: there again for the same lines.
    fn leave(&mut self) {
        let Some(editor) = self.editor.take() else { return };
        let body = editor.body.field.value;
        if editor.index.is_none() && !body.trim().is_empty() {
            self.drafts.push(Note { body, ..editor.note });
        }
    }

    /// What was written while these could not be found comes after them.
    fn join(&mut self, later: Review) {
        let before = self.notes.len();
        self.notes.extend(later.notes);
        self.drafts.extend(later.drafts);
        self.removed.extend(later.removed.into_iter().map(|(at, note)| (before + at, note)));
        if let Some(editor) = later.editor {
            self.leave();
            self.editor = Some(Editor { index: editor.index.map(|at| before + at), ..editor });
        }
        self.edition += later.edition + 1;
    }

    /// Another version of a file is in view: what is about it goes along.
    pub fn settle(&mut self, place: &Place, diff: &Diff) {
        let editor = self.editor.as_mut().map(|editor| &mut editor.note);
        for note in self.notes.iter_mut().chain(editor).chain(&mut self.drafts).filter(|note| note.place == *place) {
            note.settle(diff);
        }
        self.edition += 1;
    }

    /// Keeps the note that is written, if anything is: whether it could.
    fn finish(&mut self) -> bool {
        let Some(editor) = &mut self.editor else { return true };
        let body = editor.body.field.value.trim();
        if body.is_empty() {
            self.editor = None;
            return true;
        }
        let note = Note { body: body.into(), ..editor.note.clone() };
        let mut notes = self.notes.clone();
        match editor.index.and_then(|at| notes.get_mut(at)) {
            Some(old) => *old = note,
            None => notes.push(note),
        }
        if let Err(reason) = batch(&notes) {
            editor.problem = Some(reason);
            return false;
        }
        (self.notes, self.editor) = (notes, None);
        self.removed.clear();
        self.edition += 1;
        true
    }
}

/// Whose notes they are: those of a workspace on a computer.
#[derive(Clone)]
pub struct Origin {
    workspace: String,
    /// The one of its Terminals the review is of.
    terminal: u32,
    connection: Connection,
}

impl std::fmt::Debug for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Origin").field("workspace", &self.workspace).finish_non_exhaustive()
    }
}

impl Origin {
    /// A row that only stands for its Terminals has no name to keep by yet.
    fn path(&self) -> Option<PathBuf> {
        if Projects::stands_in(&self.workspace) {
            return None;
        }
        kept::path("notes", &[self.connection.name(), &self.workspace])
    }

    /// Also once a row that only stood for its Terminals has its name.
    pub fn is(&self, changes: &Changes) -> bool {
        let named = self.workspace == changes.home.workspace || Projects::stands_in(&self.workspace) && self.terminal == changes.home.terminal;
        named && self.connection.same(&changes.connection)
    }
}

/// The notes of reviews that are closed.
#[derive(Default)]
pub struct Notebooks(Vec<(Origin, Review)>);

/// The notes kept at `path`, as their file has them: none where there is
/// no file; why not where a file is there that cannot be read whole, or
/// holds no notes this Moonship reads. Such a file is never written over:
/// the notes in it may be all someone has.
fn kept_at(path: Option<&std::path::Path>) -> Result<Vec<u8>, String> {
    let Some(path) = path else { return Ok(Vec::new()) };
    let bytes = kept::read(path)?.unwrap_or_default();
    if !bytes.is_empty() && Review::decode(&bytes).is_none() {
        return Err("they are not notes this Moonship reads".into());
    }
    Ok(bytes)
}

impl Notebooks {
    pub fn restore(&mut self, changes: &mut Changes) {
        (changes.kept, changes.unread) = match kept_at(changes.origin().path().as_deref()) {
            Ok(bytes) => (bytes, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        if let Some(i) = self.0.iter().position(|(origin, _)| origin.is(changes)) {
            changes.review = self.0.remove(i).1;
        } else if let Some(review) = Review::decode(&changes.kept) {
            changes.review = review;
        }
    }

    /// A review that was opened while its row only stood for its Terminals,
    /// as just after a window opens, has a name to keep by now: the notes of
    /// before are there, and those written since stay.
    pub fn settle(&mut self, changes: &mut Changes) {
        let since = std::mem::take(&mut changes.review);
        self.restore(changes);
        changes.review.join(since);
        if let (Some(place), Some(diff)) = (changes.place(), &changes.diff) {
            changes.review.settle(&place, diff);
        }
        changes.keep_notes();
    }

    pub fn store(&mut self, changes: Changes) {
        if !changes.connection.retired() && !changes.review.empty() {
            self.0.push((changes.origin(), changes.review));
        }
    }

    pub fn given(&mut self, target: &Origin) {
        // Notes that could not be read were not given: they stay.
        if let Some(path) = target.path().filter(|path| kept_at(Some(path)).is_ok()) {
            let _ = kept::put(&path, &[]);
        }
        for (origin, review) in &mut self.0 {
            if origin.connection.same(&target.connection) && origin.workspace == target.workspace {
                review.clear();
            }
        }
    }

    /// As `given`, also where the notes waited only in their kept file,
    /// which no window of this run read yet: they are held here from now
    /// on, so that they can be brought back (0.29).
    pub fn give(&mut self, target: &Origin) {
        let held = self.0.iter().any(|(origin, _)| origin.connection.same(&target.connection) && origin.workspace == target.workspace);
        if !held
            && let Some(review) = target.path().and_then(|path| kept::get(&path)).and_then(|bytes| Review::decode(&bytes))
        {
            self.0.push((target.clone(), review));
        }
        self.given(target);
    }

    /// The notes an Agent was given last come back as they were, and are
    /// kept again for the next window: the Undo of "N notes added to the message" (0.29).
    pub fn bring_back(&mut self, target: &Origin) {
        for (origin, review) in &mut self.0 {
            if origin.connection.same(&target.connection) && origin.workspace == target.workspace && !review.removed.is_empty() {
                review.bring_back();
                if let Some(path) = origin.path() {
                    let _ = kept::put(&path, &review.encode());
                }
            }
        }
    }

    /// Those of workspaces that are gone go too.
    pub fn prune(&mut self, connection: &Connection, there: impl Fn(&str) -> bool) {
        self.0.retain(|(origin, _)| {
            let gone = origin.connection.same(connection) && !origin.connection.retired() && !there(&origin.workspace);
            if let Some(path) = origin.path().filter(|path| gone && kept_at(Some(path)).is_ok()) {
                let _ = kept::put(&path, &[]);
            }
            !gone && !origin.connection.retired()
        });
    }
}

impl Origin {
    /// Of the workspace of Terminal `terminal`, for the notes on lines of
    /// its files to go along with those of its diff.
    pub fn of(workspace: String, terminal: u32, connection: Connection) -> Origin {
        Origin { workspace, terminal, connection }
    }
}

/// The diff's notes of a workspace, wherever they wait: in a review open,
/// in one closed, or in the file kept of them.
fn review_of<'a>(origin: &Origin, open: impl IntoIterator<Item = &'a Changes>, books: &'a Notebooks) -> Option<std::borrow::Cow<'a, [Note]>> {
    let open = open.into_iter().find(|changes| origin.is(changes)).map(|changes| &changes.review);
    let closed = || books.0.iter().find(|(o, _)| o.connection.same(&origin.connection) && o.workspace == origin.workspace).map(|(_, review)| review);
    match open.or_else(closed) {
        Some(review) => Some(std::borrow::Cow::Borrowed(&review.notes[..])),
        None => Review::decode(&kept::get(&origin.path()?)?).map(|review| std::borrow::Cow::Owned(review.notes)),
    }
}

/// How many notes the diff of a workspace has, for the count beside a
/// file of it.
pub fn waiting_count<'a>(origin: &Origin, open: impl IntoIterator<Item = &'a Changes>, books: &'a Notebooks) -> usize {
    review_of(origin, open, books).map_or(0, |notes| notes.len())
}

/// The diff's notes of a workspace as words for an Agent, if it has any:
/// the notes on lines of its files go along in the same message.
pub fn waiting<'a>(origin: &Origin, open: impl IntoIterator<Item = &'a Changes>, books: &'a Notebooks) -> Option<Result<String, &'static str>> {
    review_of(origin, open, books).filter(|notes| !notes.is_empty()).map(|notes| batch(&notes))
}

const INTRO: &str = "Please review these notes against the current files. The quoted lines are the changes as I saw them.\n";
const TOO_LONG: &str = "That is too much for one message. Shorten a note or choose fewer lines.";

fn batch(notes: &[Note]) -> Result<String, &'static str> {
    let mut out = INTRO.to_owned();
    for (i, note) in notes.iter().enumerate() {
        out.push_str(&format!("\n{}. {}{}\n{}\n{}\n", i + 1, note.title, note.within, note.quote, note.body));
        if out.len() > QUESTION - 512 {
            return Err(TOO_LONG);
        }
    }
    Ok(out)
}

impl Changes {
    pub fn origin(&self) -> Origin {
        Origin { workspace: self.home.workspace.clone(), terminal: self.home.terminal, connection: self.connection.clone() }
    }

    /// Writes down what changed of the notes, for when the window is gone;
    /// never over a file of notes that could not be read.
    pub fn keep_notes(&mut self) {
        if self.unread.is_some() {
            return;
        }
        let bytes = self.review.encode();
        if bytes != self.kept && self.origin().path().is_some_and(|path| kept::put(&path, &bytes).is_ok()) {
            self.kept = bytes;
        }
    }

    /// What is in view.
    pub(super) fn place(&self) -> Option<Place> {
        let file = &self.diff.as_ref()?.patch.file;
        Some(Place { from: From::of(self.seen.as_ref()), path: file.path.clone(), staged: file.staged })
    }

    /// The lines that are chosen.
    pub(super) fn span(&self) -> Option<(usize, usize)> {
        let focus = self.selected?;
        let start = self.anchor.unwrap_or(focus);
        Some((start.min(focus), start.max(focus)))
    }

    pub(super) fn select(&mut self, line: usize, extend: bool) {
        let Some(diff) = self.diff.as_ref().filter(|diff| line < diff.lines.len()) else { return };
        let anchor = if extend { self.anchor.or(self.selected).unwrap_or(line) } else { line };
        (self.anchor, self.selected) = (Some(anchor), Some(diff.extend(anchor, line)));
    }

    /// The chosen lines as they are now, with nothing said about them.
    fn snapshot(&self) -> Result<Note, &'static str> {
        let nothing = "Choose the lines first.";
        let (Some(diff), Some((start, end)), Some(place)) = (&self.diff, self.span(), self.place()) else { return Err(nothing) };
        let (title, quote) = diff.selection(start, end)?;
        let within = match &self.seen {
            Some(Source { name, branch: true, .. }) => format!(", in {}", visible(name)),
            Some(Source { name, .. }) => format!(", in the commit “{}”", visible(name)),
            None => String::new(),
        };
        let lines = diff.lines[start..=end].iter().map(|line| line.trace()).collect();
        Ok(Note { place, digest: diff.patch.digest, start, end, lines, title, within, quote, ..Note::default() })
    }

    /// The chosen lines, for a chat's quote (0.29): where they are, and
    /// they as the diff shows them, each with its mark.
    pub fn chat_quote(&self) -> Option<(String, String)> {
        let (diff, (start, end)) = (self.diff.as_ref()?, self.span()?);
        let (place, quote) = diff.selection(start, end).ok()?;
        let lines: Vec<&str> = quote.lines().map(|line| line.strip_prefix("> ").unwrap_or(line)).collect();
        Some((place, lines.join("\n")))
    }

    /// The chosen lines for an Agent.
    pub(super) fn quoted(&self) -> Result<String, &'static str> {
        self.snapshot().map(|note| format!("{}{}\n{}", note.title, note.within, note.quote))
    }

    /// All notes for an Agent.
    pub(super) fn noted(&self) -> Result<String, &'static str> {
        batch(&self.review.notes)
    }

    pub fn give_notes(&mut self) {
        self.review.clear();
    }

    /// The notes given last come back, and are kept again (0.29).
    pub fn bring_back_notes(&mut self) {
        if !self.review.removed.is_empty() {
            self.review.bring_back();
            self.keep_notes();
        }
    }

    /// Where the notes on lines of this project's files are kept.
    pub fn files_place(&self) -> Option<PathBuf> {
        crate::app::files::notes::place(self.connection.name(), &self.list.as_ref()?.root)
    }

    /// How many notes wait: on the diff, and on lines of the project's
    /// files, which go with them.
    pub fn notes_waiting(&self) -> usize {
        self.review.notes.len() + self.files_place().map_or(0, |place| crate::app::files::notes::count(&place))
    }

    /// Whether the diff itself has notes.
    pub fn has_notes(&self) -> bool {
        !self.review.notes.is_empty()
    }

    /// Where file `at` of the page is, as notes know it.
    pub(super) fn place_of(&self, at: usize) -> Option<Place> {
        let file = &self.sections.get(at)?.diff()?.patch.file;
        Some(Place { from: From::of(self.seen.as_ref()), path: file.path.clone(), staged: file.staged })
    }

    /// The note that is written, if its file is in view.
    pub(super) fn writing(&self) -> Option<&Editor> {
        let place = self.place()?;
        self.review.editor.as_ref().filter(|editor| editor.note.place == place)
    }

    pub(super) fn writing_mut(&mut self) -> Option<&mut Editor> {
        let place = self.place()?;
        self.review.editor.as_mut().filter(|editor| editor.note.place == place)
    }

    /// Opens a note, or a new one on the chosen lines. One that was open
    /// elsewhere is kept as it is.
    pub(super) fn write(&mut self, index: Option<usize>) {
        if !self.review.finish() {
            return;
        }
        let (note, index) = match index.and_then(|at| self.review.notes.get(at)) {
            Some(note) => (note.clone(), index),
            None => match self.snapshot() {
                Ok(note) => {
                    let same = |other: &Note| other.place == note.place && !other.lost && (other.start, other.end) == (note.start, note.end);
                    let index = self.review.notes.iter().position(same);
                    let draft = self.review.drafts.iter().position(same).map(|at| self.review.drafts.remove(at));
                    (index.map(|at| self.review.notes[at].clone()).or(draft).unwrap_or(note), index)
                }
                Err(reason) => return self.say(reason),
            },
        };
        if !note.lost {
            (self.anchor, self.selected) = (Some(note.start), Some(note.end));
        }
        self.find.close();
        self.review.editor = Some(Editor { body: multiline::Editor::new(note.body.clone()), note, index, problem: None });
    }

    pub(super) fn save_note(&mut self) {
        if self.review.finish() {
            (self.selected, self.anchor) = (None, None);
        }
    }

    /// Leaves the note as it was. What was typed stays for these lines.
    pub(super) fn leave_note(&mut self) {
        self.review.leave();
    }
}



/// The key of the gap a note is written in.
pub(super) const EDITOR: u64 = u64::MAX;
/// How many rows of a long note are in sight.
const NOTE_ROWS: usize = 6;

impl Changes {
    /// The notes' gaps under lines of file `at`: each note under its last
    /// line, and the note written under the chosen lines (seam 3 of
    /// `road-0310/w2/diff/SEAMS.md`). `width` is the file's, in points.
    pub(super) fn note_gaps(&self, at: usize, width: f64) -> Vec<super::Gap> {
        let Some(place) = self.place_of(at) else { return Vec::new() };
        let room = (width - 140.).max(60.);
        let line = super::scene::LINE;
        let mut gaps: Vec<super::Gap> = self
            .review
            .notes
            .iter()
            .enumerate()
            .filter(|(_, note)| note.place == place)
            .filter(|(i, _)| self.review.editor.as_ref().is_none_or(|editor| editor.index != Some(*i) || editor.note.place != place))
            .map(|(i, note)| {
                let rows = note_rows(&note.body, room).len();
                super::Gap { key: i as u64, who: super::Who::Notes, after: if note.lost { 0 } else { note.end as u32 }, height: rows as f64 * line + 22. }
            })
            .collect();
        if let Some(editor) = self.review.editor.as_ref().filter(|editor| editor.note.place == place) {
            let width = (room * 1.).min(560.);
            let text = f64::from(editor.body.height((width * 2.) as i32, 2.)) / 2.;
            let after = if editor.note.lost { 0 } else { editor.note.end as u32 };
            gaps.push(super::Gap { key: EDITOR, who: super::Who::Notes, after, height: text.clamp(20., 93.) + 64. });
        }
        gaps
    }

    /// The note written: its card in the gap, and its text in the card.
    pub(super) fn sheet(&self, g: &super::scene::Geometry, gap: crate::app::sidebar::Rect) -> (crate::app::sidebar::Rect, crate::app::sidebar::Rect) {
        use crate::app::sidebar::Rect;
        let left = g.number * 2 + g.px(16.);
        let width = (gap.width - left - g.px(16.)).min(g.px(560.)).max(g.px(120.));
        let sheet = Rect { x: gap.x + left, y: gap.y + g.px(6.), width, height: gap.height - g.px(12.) };
        let field = Rect { x: sheet.x + g.px(4.), y: sheet.y + g.px(2.), width: sheet.width - g.px(8.), height: sheet.height - g.px(42.) };
        (sheet, field)
    }

    /// Draws a note's gap: the note, or the note written.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn note_gap(&self, c: &mut super::scene::Canvas<'_>, g: &super::scene::Geometry, _at: usize, key: u64, rect: crate::app::sidebar::Rect, clip: crate::app::sidebar::Rect, keys: bool) -> Option<crate::app::sidebar::Rect> {
        use super::{Action, scene::{end, flat}};
        use crate::app::{card::tint, glyphs::Style, icons::Icon, look, renderer::Align, sidebar::Rect};
        let chrome = c.theme.chrome;
        let accent = c.theme.accent();
        if key == EDITOR {
            let editor = self.writing()?;
            let (sheet, field) = self.sheet(g, rect);
            look::surface(&mut c.p, sheet, 8., c.theme.plane(2), false, c.theme);
            look::edge(&mut c.p, sheet, 8., tint(accent, 0x90));
            let caret = editor.body.draw_focused(&mut c.p, field, c.theme, "What should the agent know about this?", keys);
            c.say(format_args!("change body"), field, &flat(&editor.body.field.value));
            c.hit(Action::Body, sheet);
            let row = Rect { x: sheet.x + c.px(8.), y: sheet.y + sheet.height - c.px(34.), width: sheet.width - c.px(16.), height: c.px(26.) };
            let lines = if editor.note.lost { "Its lines changed".to_owned() } else { lines_words(editor.note.start, editor.note.end, self.diff.as_deref()) };
            let save = if editor.index.is_some() { "Save" } else { "Add note" };
            let ready = !editor.body.field.value.trim().is_empty();
            let width = look::button_wide(save, false, c.p.scale);
            let main = Rect { x: end(row) - width, width, ..row };
            let state = look::State::hover(c.hover_is(Action::Save)).off(!ready);
            look::button(&mut c.p, main, save, None, look::Kind::Primary, state, c.theme);
            c.say(format_args!("change {}", if ready { "save" } else { "save-off" }), main, save);
            if ready {
                c.hit(Action::Save, main);
            }
            let width = look::button_wide("Cancel", false, c.p.scale);
            let cancel = Rect { x: main.x - c.px(6.) - width, width, ..row };
            let state = look::State::hover(c.hover_is(Action::Cancel));
            look::button(&mut c.p, cancel, "Cancel", None, look::Kind::Quiet, state, c.theme);
            c.say(format_args!("change cancel"), cancel, "Cancel");
            c.hit(Action::Cancel, cancel);
            let mut left = row.x;
            if editor.index.is_some() {
                let width = look::button_wide("Delete", false, c.p.scale);
                let delete = Rect { x: cancel.x - c.px(6.) - width, width, ..row };
                let state = look::State::hover(c.hover_is(Action::Delete));
                look::button(&mut c.p, delete, "Delete", None, look::Kind::Quiet, state, c.theme);
                c.say(format_args!("change delete"), delete, "Delete");
                c.hit(Action::Delete, delete);
            }
            let words = editor.problem.map_or(format!("{lines} · ⏎ adds it"), str::to_owned);
            let ink = if editor.problem.is_some() { c.theme.status_label("error") } else { chrome.tertiary };
            let room = cancel.x - c.px(8.) - left - if editor.index.is_some() { c.px(80.) } else { 0 };
            c.p.text(Rect { x: left, width: room.max(0), ..row }, &words, Style::Message, Align::Start, ink);
            left += 0;
            let _ = left;
            c.say(format_args!("change note-lines"), row, &words);
            return keys.then_some(caret);
        }
        let note = self.review.notes.get(key as usize)?;
        let lines = note_rows(&note.body, f64::from(rect.width) / g.scale - 140.);
        let left = g.number * 2 + c.px(16.);
        let card = Rect { x: rect.x + left, y: rect.y + c.px(4.), width: (rect.width - left - c.px(16.)).min(c.px(560.)), height: rect.height - c.px(8.) };
        let over = matches!(c_hover(c), Some(Action::Note(i) | Action::Remove(i)) if i == key as usize);
        c.p.fill(card, 8., tint(accent, if over { 0x26 } else { 0x16 }));
        look::edge(&mut c.p, card, 8., tint(accent, 0x50));
        c.p.sized(Rect { x: card.x + c.px(8.), y: card.y + c.px(3.), width: c.px(14.), height: c.px(18.) }, Icon::Pencil, 12., accent);
        for (n, text) in lines.iter().enumerate() {
            let row = Rect { x: card.x + c.px(28.), y: card.y + c.px(2.) + n as i32 * c.px(super::scene::LINE), width: card.width - c.px(60.), height: c.px(super::scene::LINE) };
            c.p.text(row, &super::visible(text), Style::Message, Align::Start, chrome.label);
        }
        let gone = if note.lost { " | its lines changed" } else { "" };
        c.say(format_args!("change-note {key}"), clip, &format!("{}{gone}", flat(&note.body)));
        c.hit(Action::Note(key as usize), Rect { y: clip.y.max(card.y), height: (clip.y + clip.height).min(card.y + card.height) - clip.y.max(card.y), ..card });
        if note.lost {
            let words = "Its lines changed";
            let width = c.wide(Style::Message, words);
            c.p.text(Rect { x: end(card) - width - c.px(36.), width, y: card.y + c.px(2.), height: c.px(super::scene::LINE) }, words, Style::Message, Align::Start, chrome.tertiary);
        }
        if over {
            let cross = Rect { x: end(card) - c.px(28.), y: card.y + c.px(2.), width: c.px(22.), height: c.px(18.) };
            c.p.sized(cross, Icon::Close, 12., if c.hover_is(Action::Remove(key as usize)) { chrome.label } else { chrome.secondary });
            c.say(format_args!("change-remove {key}"), cross, "");
            c.hit(Action::Remove(key as usize), cross);
        }
        None
    }
}

fn c_hover(c: &super::scene::Canvas<'_>) -> Option<super::Action> {
    c.hover()
}

/// "Lines 13–15", by the file's own numbers.
fn lines_words(start: usize, end: usize, diff: Option<&Diff>) -> String {
    let number = |at: usize| diff.and_then(|diff| diff.lines.get(at)).and_then(|line| line.new.or(line.old));
    match (number(start), number(end)) {
        (Some(a), Some(b)) if a != b => format!("Lines {a}–{b}"),
        (Some(a), _) => format!("Line {a}"),
        _ => "These lines".into(),
    }
}

/// A note's text in rows of `room` points, at most `NOTE_ROWS`.
fn note_rows(body: &str, room: f64) -> Vec<String> {
    use crate::app::{glyphs::Style, multiline::wrap};
    let mut lines: Vec<String> = wrap(body, room.max(40.), |text| Style::Message.wide(text)).into_iter().map(|row| body[row].trim_end().to_owned()).collect();
    if lines.is_empty() {
        lines.push(String::new());
    }
    if lines.len() > NOTE_ROWS {
        lines.truncate(NOTE_ROWS);
        lines[NOTE_ROWS - 1].push('…');
    }
    lines
}

#[cfg(test)]
mod kept_tests {
    use super::{Review, kept_at};

    #[test]
    fn a_file_of_notes_that_cannot_be_read_is_told_apart_from_none() {
        let folder = std::env::temp_dir().join(format!("ms-notes-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("notes");
        // None there: no notes, and they may be written.
        assert_eq!(kept_at(Some(&path)), Ok(Vec::new()));
        // More than is ever read back, or what this version cannot read:
        // never taken for none, so nothing writes over it.
        std::fs::write(&path, vec![b'x'; 5 << 20]).unwrap();
        assert!(kept_at(Some(&path)).is_err_and(|why| why.contains("larger than")));
        std::fs::write(&path, b"notes of another version").unwrap();
        assert!(kept_at(Some(&path)).is_err_and(|why| why.contains("not notes")));
        // Notes as they are kept are read.
        let mut review = Review::default();
        review.drafts.push(super::Note { lines: vec![(true, "new".into())], body: "Why?".into(), ..Default::default() });
        let bytes = review.encode();
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(kept_at(Some(&path)), Ok(bytes));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
