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
        Some(Note { place, digest: at.digest, start: at.start, end: at.end, lines: at.lines.clone(), lost: at.lost, title, within, quote, body: kept.body.clone(), id: kept.id })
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
    /// The store it is kept in, and the store's edition it read last.
    store: Option<PathBuf>,
    seen: u64,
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
            changes.review.settle(&place, diff);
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
    pub fn origin(&self) -> Origin {
        Origin { workspace: self.home.workspace.clone(), terminal: self.home.terminal, connection: self.connection.clone() }
    }

    /// The project's store of notes, once its folder is known: the notes
    /// of this workspace's diff kept before 0.31 come into it the first
    /// time.
    pub fn notes_store(&self) -> Option<PathBuf> {
        line_notes::place_of_workspace(self.connection.name(), &self.list.as_ref()?.root, &self.home.workspace)
    }

    /// What changed of the notes here goes to the store, and what changed
    /// there comes here: those on lines of diffs, not resolved. A store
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

    /// The store has the review's notes as they are: those changed changed,
    /// those new added, those deleted here gone; resolved notes and notes
    /// on files as they were.
    fn give_store(&mut self, place: &std::path::Path) {
        let review = &mut self.review;
        let typed: Vec<Note> = review.editor.iter().filter(|editor| editor.index.is_none() && !editor.body.field.value.trim().is_empty()).map(|editor| Note { body: editor.body.field.value.clone(), ..editor.note.clone() }).collect();
        review.seen = line_notes::with(place, |book| {
            let mut kept = Vec::with_capacity(book.notes.len() + review.notes.len());
            for old in std::mem::take(&mut book.notes) {
                let ours = matches!(old.at, line_notes::At::Diff(_)) && !old.resolved;
                if !ours {
                    kept.push(old);
                } else if let Some(note) = review.notes.iter().find(|note| note.id == old.id) {
                    let changed = note.body != old.body;
                    kept.push(line_notes::Note { at: note.at(), body: note.body.clone(), sent: if changed { 0 } else { old.sent }, ..old });
                }
            }
            let known: Vec<u64> = kept.iter().map(|old| old.id).collect();
            for note in review.notes.iter_mut().filter(|note| note.id == 0 || !known.contains(&note.id)) {
                let new = line_notes::Note::new(note.at(), note.body.clone());
                note.id = new.id;
                kept.push(new);
            }
            book.notes = kept;
            book.drafts.retain(|draft| !matches!(draft.at, line_notes::At::Diff(_)));
            book.drafts.extend(review.drafts.iter().chain(&typed).map(|draft| line_notes::Note::new(draft.at(), draft.body.clone())));
            book.touch();
            book.edition
        });
    }

    /// The notes of the store on lines of diffs, not resolved, as they are
    /// there now; the one being written stays, by its id.
    fn take_store(&mut self, place: &std::path::Path) {
        let review = &mut self.review;
        let (notes, drafts, edition) = line_notes::with(place, |book| {
            let notes: Vec<Note> = book.notes.iter().filter(|note| !note.resolved).filter_map(Note::of).collect();
            let drafts: Vec<Note> = book.drafts.iter().filter_map(Note::of).collect();
            (notes, drafts, book.edition)
        });
        let editing = review.editor.as_ref().and_then(|editor| editor.index.and_then(|at| review.notes.get(at))).map(|note| note.id);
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

    /// Whether the diff keeps notes apart from the files': no longer, as
    /// one store keeps both (0.31).
    pub fn has_notes(&self) -> bool {
        false
    }

    pub(super) fn notes_here(&self) -> impl Iterator<Item = (usize, &super::notes::Note)> {
        let place = self.place();
        self.review.notes.iter().enumerate().filter(move |(_, note)| Some(&note.place) == place.as_ref())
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
