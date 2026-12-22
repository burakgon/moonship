//! Notes on lines of a diff. They stay, each with the lines it is about as
//! they were when it was written, until they are resolved or the user takes
//! them away. Since 0.31 they are kept in the project's one store of notes
//! (`line_notes`) with the notes on its files: the review holds those of
//! them not resolved, gives what changed here to the store, and reads again
//! what changed there (`Changes::keep_notes`).
use super::{
    Changes, Connection, From, Source,
    diff::{Diff, Trace, visible},
};
use crate::{
    app::{line_notes, multiline, projects::Projects},
    consult::QUESTION,
    wire::Writer,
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
    /// Which note of the store it is; 0 until the store has it.
    pub id: u64,
    /// As the store has it: resolved, and when it was sent (0: not yet).
    pub resolved: bool,
    pub sent: u64,
}

impl Note {
    /// The lines it is on, as the store keeps them.
    fn at(&self) -> line_notes::At {
        let (source, commit) = match &self.place.from {
            From::Working => (0, Vec::new()),
            From::Commit(key) => (1, key.to_vec()),
            From::Branch => (2, Vec::new()),
        };
        line_notes::At::Diff(line_notes::DiffAt {
            source,
            commit,
            path: self.place.path.clone(),
            staged: self.place.staged,
            digest: self.digest,
            start: self.start,
            end: self.end,
            lines: self.lines.clone(),
            lost: self.lost,
            title: self.title.clone(),
            within: self.within.clone(),
            quote: self.quote.clone(),
        })
    }

    /// A note of the store on lines of a diff, as the review holds it.
    fn of(kept: &line_notes::Note) -> Option<Note> {
        let line_notes::At::Diff(at) = &kept.at else { return None };
        let from = match at.source {
            0 => From::Working,
            1 => From::Commit(at.commit.as_slice().try_into().ok()?),
            2 => From::Branch,
            _ => return None,
        };
        let place = Place { from, path: at.path.clone(), staged: at.staged };
        let (title, within, quote) = (at.title.clone(), at.within.clone(), at.quote.clone());
        Some(Note { place, digest: at.digest, start: at.start, end: at.end, lines: at.lines.clone(), lost: at.lost, title, within, quote, body: kept.body.clone(), id: kept.id, resolved: kept.resolved, sent: kept.sent })
    }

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

    /// Goes along with its lines to where they are in another version, from
    /// where they were in `before`; one of the store that no diff was shown
    /// for since is found by its lines alone.
    fn settle(&mut self, before: Option<&Diff>, diff: &Diff) {
        let known = std::mem::replace(&mut self.digest, diff.patch.digest);
        if known == diff.patch.digest {
            return;
        }
        let start = match before.filter(|before| before.patch.digest == known && !self.lost) {
            Some(before) => diff.moved(before, self.start, self.end),
            None => diff.find(&self.lines, self.start),
        };
        let Some(start) = start else {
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
    /// The store it is kept in, and the store's edition it read last.
    store: Option<PathBuf>,
    seen: u64,
    /// The resolved notes shown whole, by their ids; the others folded.
    pub unfolded: std::collections::HashSet<u64>,
    /// Notes and drafts this view read from the store, and those it took
    /// away since: what it gives the store is its own changes alone, so
    /// that a note another view added is never removed by it (0.31).
    taken: std::collections::HashSet<u64>,
    taken_drafts: std::collections::HashSet<u64>,
    gone: std::collections::HashSet<u64>,
}

impl Review {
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

    /// An Agent has them in its prompt now, or the user wants none of them.
    /// They can still be brought back.
    pub fn clear(&mut self) {
        if !self.notes.is_empty() {
            self.gone.extend(self.notes.iter().map(|note| note.id));
            self.removed = self.notes.drain(..).enumerate().collect();
            self.edition += 1;
        }
    }

    pub fn remove(&mut self, at: usize) {
        if at < self.notes.len() {
            self.gone.insert(self.notes[at].id);
            self.removed = vec![(at, self.notes.remove(at))];
            self.edition += 1;
        }
    }

    pub fn bring_back(&mut self) {
        for (at, note) in std::mem::take(&mut self.removed) {
            // Back as this view's own, whatever the store did meanwhile.
            self.gone.remove(&note.id);
            self.taken.remove(&note.id);
            self.taken_drafts.remove(&note.id);
            self.notes.insert(at.min(self.notes.len()), note);
        }
        self.edition += 1;
    }

    /// Leaves what is written as it is: there again for the same lines.
    fn leave(&mut self) {
        let Some(editor) = self.editor.take() else { return };
        let body = editor.body.field.value;
        if editor.index.is_none() && !body.trim().is_empty() {
            self.gone.remove(&editor.note.id);
            self.drafts.push(Note { body, ..editor.note });
        } else if editor.index.is_none() {
            // Its words taken away: the draft of them goes too.
            self.gone.insert(editor.note.id);
        }
    }

    /// Another version of a file is in view: what is about it goes along.
    pub fn settle(&mut self, place: &Place, before: Option<&Diff>, diff: &Diff) {
        let editor = self.editor.as_mut().map(|editor| &mut editor.note);
        for note in self.notes.iter_mut().chain(editor).chain(&mut self.drafts).filter(|note| note.place == *place) {
            note.settle(before, diff);
        }
        self.edition += 1;
    }

    /// Keeps the note that is written, if anything is: whether it could.
    fn finish(&mut self) -> bool {
        let Some(editor) = &mut self.editor else { return true };
        let body = editor.body.field.value.trim();
        if body.is_empty() {
            if editor.index.is_none() {
                self.gone.insert(editor.note.id);
            }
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
    /// Also once a row that only stood for its Terminals has its name.
    pub fn is(&self, changes: &Changes) -> bool {
        let named = self.workspace == changes.home.workspace || Projects::stands_in(&self.workspace) && self.terminal == changes.home.terminal;
        named && self.connection.same(&changes.connection)
    }
}

/// The notes of reviews that are closed: since 0.31 the project's store
/// keeps them, and this only hands a review over to it and back.
#[derive(Default)]
pub struct Notebooks {}

impl Notebooks {
    /// A review opened again reads its notes from the store, once its
    /// project's folder is known.
    pub fn restore(&mut self, changes: &mut Changes) {
        changes.keep_notes();
    }

    /// A review that was opened while its row only stood for its Terminals,
    /// as just after a window opens, has a name now: the notes of before
    /// come in from where 0.30 kept them, and those written since stay.
    pub fn settle(&mut self, changes: &mut Changes) {
        if let (Some(place), Some(diff)) = (changes.place(), &changes.diff) {
            changes.review.settle(&place, None, diff);
        }
        changes.keep_notes();
    }

    /// A review closed: what was typed and not kept as a note stays for its
    /// lines, in the store.
    pub fn store(&mut self, mut changes: Changes) {
        if !changes.connection.retired() {
            changes.review.leave();
            changes.keep_notes();
        }
    }

    /// Nothing to do: the store keeps the notes while their files are there
    /// (`line_notes::tidy`), whatever workspace went.
    pub fn prune(&mut self, _connection: &Connection, _there: impl Fn(&str) -> bool) {}
}

const INTRO: &str = "Please review these notes against the current files. The quoted lines are the changes as I saw them.\n";
const TOO_LONG: &str = "That is too much for one message. Shorten a note or choose fewer lines.";

/// Whether these notes still go in one message.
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
    /// The project's store of notes, once its folder is known: the notes
    /// of this workspace's diff kept before 0.31 come into it the first
    /// time.
    pub fn notes_store(&self) -> Option<PathBuf> {
        // A pull request's diff has no folder here: its notes are kept by
        // its workspace and what it shows (all commits, or one), and come
        // back with it (0.31).
        if let Some(given) = &self.given {
            return line_notes::place(self.connection.name(), &format!("pull request\0{}\0{}", self.home.workspace, given.title));
        }
        line_notes::place_of_workspace(self.connection.name(), &self.list.as_ref()?.root, &self.home.workspace)
    }

    /// What changed of the notes here goes to the store, and what changed
    /// there comes here: those on lines of diffs, resolved or not. A store
    /// that cannot be read, or is a newer Moonship's, is never written over.
    pub fn keep_notes(&mut self) {
        let Some(place) = self.notes_store() else { return };
        if self.review.store.as_ref() != Some(&place) {
            self.review.store = Some(place.clone());
            self.review.seen = u64::MAX;
            self.kept = self.review.encode();
            self.unread = line_notes::with(&place, |book| match (book.newer, book.unreadable) {
                (true, _) => Some("a newer Moonship keeps them".to_owned()),
                (_, true) => Some("they are not notes this Moonship reads".to_owned()),
                _ => None,
            });
            // What was written before the folder was known goes in too.
            if !self.review.notes.is_empty() || !self.review.drafts.is_empty() {
                self.kept.clear();
            }
        }
        if self.unread.is_some() {
            return;
        }
        let bytes = self.review.encode();
        if bytes != self.kept {
            self.give_store(&place);
            self.kept = self.review.encode();
        }
        let edition = line_notes::edition(&place);
        if edition != self.review.seen {
            self.take_store(&place);
            self.kept = self.review.encode();
        }
    }

    /// This view's own changes go to the store, made to what the store holds
    /// now: a note changed here is changed, one written here is added, one
    /// deleted here goes; a note another view added, or deleted, stays as
    /// the store has it. Notes on files are not this view's.
    fn give_store(&mut self, place: &std::path::Path) {
        let review = &mut self.review;
        let typed: Vec<Note> = review.editor.iter().filter(|editor| editor.index.is_none() && !editor.body.field.value.trim().is_empty()).map(|editor| Note { body: editor.body.field.value.clone(), ..editor.note.clone() }).collect();
        let now = crate::core::seconds();
        let made = |id: u64, at: line_notes::At, body: &str| line_notes::Note { id, at, body: body.to_owned(), resolved: false, sent: 0, written: now };
        review.seen = line_notes::with(place, |book| {
            let diff = |note: &line_notes::Note| matches!(note.at, line_notes::At::Diff(_));
            // Taken away here: gone from the store.
            book.notes.retain(|old| !(diff(old) && review.gone.contains(&old.id)));
            for note in &mut review.notes {
                if let Some(old) = book.notes.iter_mut().find(|old| old.id == note.id) {
                    if old.body != note.body {
                        (old.body, old.sent) = (note.body.clone(), 0);
                    }
                    old.at = note.at();
                } else if note.id == 0 || !review.taken.contains(&note.id) || book.drafts.iter().any(|draft| draft.id == note.id) {
                    // Written here: added, by the id it has.
                    if note.id == 0 {
                        note.id = line_notes::fresh();
                    }
                    book.notes.push(made(note.id, note.at(), &note.body));
                }
                // Read from the store and gone from it since: another view
                // took it away, and it is not given back.
            }
            // What was typed and left: as the notes, each by its id; one
            // that became a note is a draft no longer.
            book.drafts.retain(|old| !(diff(old) && (review.gone.contains(&old.id) || review.notes.iter().any(|note| note.id == old.id))));
            for draft in review.drafts.iter().chain(&typed) {
                match book.drafts.iter_mut().find(|old| old.id == draft.id) {
                    Some(old) => (old.body, old.at) = (draft.body.clone(), draft.at()),
                    None if draft.id != 0 && review.taken_drafts.contains(&draft.id) => {}
                    None => book.drafts.push(made(if draft.id == 0 { line_notes::fresh() } else { draft.id }, draft.at(), &draft.body)),
                }
            }
            review.gone.clear();
            review.taken.extend(book.notes.iter().filter(|note| diff(note)).map(|note| note.id));
            review.taken_drafts.extend(book.drafts.iter().filter(|note| diff(note)).map(|note| note.id));
            book.touch();
            book.edition
        });
    }

    /// The notes of the store on lines of diffs as they are there now; the
    /// one being written stays, by its id.
    fn take_store(&mut self, place: &std::path::Path) {
        let review = &mut self.review;
        let (notes, drafts, edition) = line_notes::with(place, |book| {
            let notes: Vec<Note> = book.notes.iter().filter_map(Note::of).collect();
            let drafts: Vec<Note> = book.drafts.iter().filter_map(Note::of).collect();
            (notes, drafts, book.edition)
        });
        let editing = review.editor.as_ref().and_then(|editor| editor.index.and_then(|at| review.notes.get(at))).map(|note| note.id);
        review.taken = notes.iter().map(|note| note.id).collect();
        review.taken_drafts = drafts.iter().map(|note| note.id).collect();
        review.notes = notes;
        review.drafts = drafts;
        review.seen = edition;
        if let Some(editor) = &mut review.editor {
            editor.index = editing.and_then(|id| review.notes.iter().position(|note| note.id == id));
        }
        review.edition += 1;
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

    /// All notes that wait, of the diff and of the files, for an Agent.
    pub(super) fn noted(&self) -> Result<String, &'static str> {
        let waiting = self.files_place().map(|place| line_notes::waiting(&place)).unwrap_or_default();
        line_notes::bundle(&waiting)
    }

    /// Where the notes of this project are kept: the store.
    pub fn files_place(&self) -> Option<PathBuf> {
        self.notes_store()
    }

    /// How many notes wait to be sent, of the diff and of the files.
    pub fn notes_waiting(&self) -> usize {
        self.files_place().map_or(0, |place| line_notes::waiting(&place).len())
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
                    // A new note has its id from the first: its words
                    // typed are kept by it until it is added.
                    let note = Note { id: line_notes::fresh(), ..note };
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
                // A resolved note folds to one line; any other has its head,
                // its words, and where its lines are gone, a line that says so.
                let rows = if self.folded(note) { 1 } else { 1 + note_rows(&note.body, room).len() + usize::from(note.lost) };
                super::Gap { key: i as u64, who: super::Who::Notes, after: if note.lost { 0 } else { note.end as u32 }, height: rows as f64 * line + 14. }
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
            let save = if editor.index.is_some() { "Save Note" } else { "Add Note" };
            let ready = !editor.body.field.value.trim().is_empty();
            let width = look::button_wide(save, false, c.p.scale);
            let main = Rect { x: end(row) - width, width, ..row };
            let state = look::State::hover(c.hover_is(Action::Save)).off(!ready);
            look::button(&mut c.p, main, save, None, look::Kind::Main, state, c.theme);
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
            let words = editor.problem.map_or(format!("{lines} · {} adds it", if cfg!(target_os = "macos") { "⌘⏎" } else { "Ctrl ⏎" }), str::to_owned);
            let ink = if editor.problem.is_some() { c.theme.status_label("error") } else { chrome.tertiary };
            let room = cancel.x - c.px(8.) - left - if editor.index.is_some() { c.px(80.) } else { 0 };
            c.p.text(Rect { x: left, width: room.max(0), ..row }, &words, Style::Message, Align::Start, ink);
            left += 0;
            let _ = left;
            c.say(format_args!("change note-lines"), row, &words);
            return keys.then_some(caret);
        }
        let note = self.review.notes.get(key as usize)?;
        let index = key as usize;
        let left = g.number * 2 + c.px(16.);
        let card = Rect { x: rect.x + left, y: rect.y + c.px(4.), width: (rect.width - left - c.px(16.)).min(c.px(720.)), height: rect.height - c.px(8.) };
        let diff = self.sections.get(_at).and_then(|section| section.diff());
        let lines = lines_words(note.start, note.end, diff.map(|d| &**d));
        let lines = format!("{}{}", lines[..1].to_lowercase(), &lines[1..]);
        let sent = crate::app::files::notes::sent_at(note.sent);
        let (pad, top, step) = (c.px(12.), c.px(3.), c.px(super::scene::LINE));
        let row = move |n: usize| Rect { x: card.x + pad, y: card.y + top + n as i32 * step, width: card.width - 2 * pad, height: step };
        let link = look::link_ink(c.theme);
        let button = |c: &mut super::scene::Canvas<'_>, x: i32, action: Action, what: &str, words: &str, ink: crate::app::theme::Rgb| -> i32 {
            let head = row(0);
            let width = c.wide(Style::Message, words) + c.px(16.);
            let r = Rect { x: x - width, y: head.y + (head.height - c.px(20.)) / 2, width, height: c.px(20.) };
            if c.hover_is(action) {
                c.p.fill(r, 6., c.theme.over());
            }
            c.p.text(r, words, Style::Message, Align::Center, ink);
            c.say(format_args!("change-{what} {key}"), r, words);
            c.hit(action, r);
            r.x - c.px(4.)
        };
        if self.folded(note) {
            // Resolved: one line, and Show.
            c.p.fill(card, 8., tint(chrome.label, 0x08));
            let x = button(c, end(card) - c.px(6.), Action::ShowNote(index), "show", "Show", link);
            c.p.sized(Rect { x: card.x + c.px(10.), y: card.y, width: c.px(13.), height: card.height }, Icon::Check, 12., chrome.tertiary);
            let said = format!("Resolved note on {lines} · {sent}");
            c.p.text(Rect { x: card.x + c.px(30.), y: card.y, width: x - card.x - c.px(36.), height: card.height }, &said, Style::Note, Align::Start, chrome.tertiary);
            c.say(format_args!("change-note {key}"), clip, &format!("resolved folded {}", flat(&note.body)));
            return None;
        }
        let over = matches!(c_hover(c), Some(Action::Note(i)) if i == index);
        c.p.fill(card, 8., tint(accent, if over { 0x22 } else { 0x14 }));
        look::edge(&mut c.p, card, 8., tint(accent, 0x50));
        // A press on it opens it; its buttons are found first.
        c.hit(Action::Note(index), Rect { y: clip.y.max(card.y), height: (clip.y + clip.height).min(card.y + card.height) - clip.y.max(card.y), ..card });
        let mut x = end(card) - c.px(6.);
        // As on a file: what changes its state at the right, Delete
        // before it, then Edit or Hide.
        if note.resolved {
            x = button(c, x, Action::Unresolve(index), "unresolve", "Unresolve", chrome.secondary);
            x = button(c, x, Action::Remove(index), "remove", "Delete", chrome.secondary);
            x = button(c, x, Action::ShowNote(index), "hide", "Hide", chrome.secondary);
        } else {
            x = button(c, x, Action::Resolve(index), "resolve", "Resolve", link);
            x = button(c, x, Action::Remove(index), "remove", "Delete", chrome.secondary);
            x = button(c, x, Action::Note(index), "edit", "Edit", chrome.secondary);
        }
        let whose = if note.resolved { "Resolved note" } else { "Your note" };
        let head = row(0);
        c.p.text(Rect { width: x - head.x - c.px(8.), ..head }, &format!("{whose} · {lines} · {sent}"), Style::Note, Align::Start, chrome.tertiary);
        let words = note_rows(&note.body, f64::from(card.width - c.px(24.)) / g.scale);
        for (n, text) in words.iter().enumerate() {
            c.p.text(row(n + 1), &super::visible(text), Style::Message, Align::Start, chrome.label);
        }
        let state = if note.resolved { "resolved" } else if note.sent > 0 { "sent" } else { "open" };
        let gone = if note.lost { " | its lines changed" } else { "" };
        c.say(format_args!("change-note {key}"), clip, &format!("{state} {}{gone}", flat(&note.body)));
        if note.lost {
            c.p.text(row(words.len() + 1), "Its lines have changed since it was written.", Style::Note, Align::Start, c.theme.status_label("blocked"));
        }
        None
    }
}

impl Changes {
    /// Whether a note shows folded: resolved, and not asked to show whole.
    fn folded(&self, note: &Note) -> bool {
        note.resolved && !self.review.unfolded.contains(&note.id)
    }

    /// Resolves the note at `at`, or takes that back, in the store.
    pub(super) fn resolve_note(&mut self, at: usize, resolved: bool) {
        let Some(id) = self.review.notes.get(at).map(|note| note.id) else { return };
        if let Some(place) = self.notes_store() {
            line_notes::resolve(&place, id, resolved);
            self.review.unfolded.remove(&id);
            self.keep_notes();
        }
    }

    /// A resolved note shown whole, or folded again.
    pub(super) fn show_note(&mut self, at: usize) {
        let Some(id) = self.review.notes.get(at).map(|note| note.id) else { return };
        if !self.review.unfolded.remove(&id) {
            self.review.unfolded.insert(id);
        }
        self.review.edition += 1;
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

