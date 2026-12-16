//! A review is a set of snapshots. Its contents stay in the window
//! until the user sends the draft or removes the notes.
use super::{Changes, Connection, File, Modal, diff::Kind};
use crate::consult::QUESTION;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub file: File,
    pub digest: [u8; 32],
    pub source: super::Call,
    pub start: usize,
    pub end: usize,
    pub title: String,
    pub quote: String,
    pub body: String,
}

#[derive(Debug)]
pub(super) struct Editor {
    pub note: Note,
    pub body: crate::app::multiline::Editor,
    pub index: Option<usize>,
    pub from_notes: bool,
    pub problem: Option<&'static str>,
}

#[derive(Default)]
pub(super) struct Review {
    pub notes: Vec<Note>,
    pub editor: Option<Editor>,
    pub at: usize,
    /// Notes to bring back: one that was removed, or all an Agent was given.
    pub removed: Vec<(usize, Note)>,
    pub given: bool,
}

impl Review {
    /// An Agent has them in its prompt now. They can still be brought back.
    fn give(&mut self) {
        if !self.notes.is_empty() {
            self.removed = self.notes.drain(..).enumerate().collect();
            self.given = true;
            self.at = 0;
        }
    }
}

#[derive(Clone)]
pub struct Origin {
    pub id: u32,
    pub folder: String,
    pub connection: Connection,
}
impl std::fmt::Debug for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Origin")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
impl Origin {
    pub fn matches(&self, connection: &Connection, id: u32, folder: &str) -> bool {
        self.connection.same(connection) && self.id == id && self.folder == folder
    }
}

#[derive(Default)]
pub struct Notebooks(Vec<(Origin, Review)>);

impl Notebooks {
    pub fn restore(&mut self, changes: &mut Changes) {
        if let Some(i) = self
            .0
            .iter()
            .position(|(key, _)| key.matches(&changes.connection, changes.id, &changes.folder))
        {
            changes.review = self.0.remove(i).1;
            if changes.review.editor.is_some() {
                changes.modal = Modal::Edit;
            }
        }
    }
    pub fn store(&mut self, changes: Changes) {
        if !changes.connection.retired()
            && (!changes.review.notes.is_empty() || !changes.review.removed.is_empty() || changes.review.editor.is_some())
        {
            self.0.push((changes.origin(), changes.review));
        }
    }
    pub fn given(&mut self, target: &Origin) {
        for (key, review) in &mut self.0 {
            if key.matches(&target.connection, target.id, &target.folder) {
                review.give();
            }
        }
    }
    pub fn prune(&mut self, connection: &Connection, live: impl Fn(u32) -> bool) {
        self.0.retain(|(key, _)| {
            !key.connection.retired() && (!key.connection.same(connection) || live(key.id))
        });
    }
}

const INTRO: &str = "Please review these notes against the current files. The quoted lines are snapshots of the changes I saw.\n";
const TOO_LONG: &str = "That is too much for one message. Shorten a note or select fewer lines.";
fn batch(notes: &[Note]) -> Result<String, &'static str> {
    use std::fmt::Write;
    let mut out = INTRO.to_owned();
    for (index, note) in notes.iter().enumerate() {
        let _ = writeln!(out, "\n{}. {}{}\n", index + 1, note.quote, note.body);
        if out.len() > QUESTION - 512 {
            return Err(TOO_LONG);
        }
    }
    Ok(out)
}

impl Changes {
    pub fn origin(&self) -> Origin {
        Origin {
            id: self.id,
            folder: self.folder.clone(),
            connection: self.connection.clone(),
        }
    }
    pub(super) fn span(&self) -> Option<(usize, usize)> {
        let focus = self.selected?;
        let start = self.anchor.unwrap_or(focus);
        Some((start.min(focus), start.max(focus)))
    }
    pub(super) fn select(&mut self, line: usize, extend: bool) {
        let Some(d) = self.diff.as_ref() else { return };
        if line >= d.lines.len() {
            return;
        }
        let anchor = if extend {
            self.anchor.or(self.selected).unwrap_or(line)
        } else {
            line
        };
        self.anchor = Some(anchor);
        self.selected = Some(d.extend(anchor, line));
        self.detail = true;
        self.searching = false;
        self.filter.clear_composing();
    }
    pub(super) fn snapshot(&self) -> Result<Note, &'static str> {
        let d = self.diff.as_ref().ok_or("Open a patch first.")?;
        let (start, end) = self.span().unwrap_or_else(|| {
            let line = self
                .rows
                .get(self.scroll.floor() as usize)
                .map_or(0, |r| r.line);
            let h = d
                .hunks
                .iter()
                .copied()
                .rev()
                .find(|&at| at <= line)
                .or_else(|| d.hunks.first().copied())
                .unwrap_or(0);
            (h, h)
        });
        let whole = self.selected.is_none() || d.lines[start].kind == Kind::Hunk;
        let (mut title, mut quote) = d.selection(start, end, whole)?;
        if let Some(rev) = &self.history.current {
            let scope = if self.history.comparing {
                format!(
                    "{} since {}",
                    self.list.as_ref().map_or("HEAD", |l| l
                        .branch
                        .rsplit(" → ")
                        .next()
                        .unwrap_or("HEAD")),
                    super::diff::visible(&rev.name)
                )
            } else {
                format!("Commit {}", rev.short)
            };
            title = title.trim_end_matches("  ·  Unstaged").to_string() + "  ·  " + &scope;
            quote = scope + quote.trim_start_matches("Unstaged");
        }
        Ok(Note {
            file: d.patch.file.clone(),
            digest: d.patch.digest,
            source: self.call,
            start,
            end,
            title,
            quote,
            body: String::new(),
        })
    }
    pub fn give_notes(&mut self) {
        self.review.give();
    }
    pub(super) fn words(&self) -> Result<String, &'static str> {
        if self.review.notes.is_empty() {
            self.quote()
        } else {
            batch(&self.review.notes)
        }
    }
    pub(super) fn edit(&mut self, index: Option<usize>) {
        let from_notes = self.modal == Modal::Notes;
        let (note, index) = if let Some(i) = index {
            let Some(n) = self.review.notes.get(i) else {
                return;
            };
            (n.clone(), index)
        } else {
            let mut n = match self.snapshot() {
                Ok(n) => n,
                Err(e) => {
                    self.notice = Some(e.into());
                    return;
                }
            };
            let index = self.review.notes.iter().position(|saved| {
                saved.source == n.source
                    && saved.digest == n.digest
                    && saved.file == n.file
                    && saved.start == n.start
                    && saved.end == n.end
            });
            if let Some(i) = index {
                n.body = self.review.notes[i].body.clone();
            }
            (n, index)
        };
        let body = crate::app::multiline::Editor::new(note.body.clone());
        self.review.editor = Some(Editor {
            note,
            body,
            index,
            from_notes,
            problem: None,
        });
        self.modal = Modal::Edit;
        self.searching = false;
    }
    pub(super) fn save_note(&mut self) {
        let Some(editor) = self.review.editor.as_mut() else {
            return;
        };
        let value = editor.body.field.value.trim();
        if value.is_empty() {
            editor.problem = Some("Write a note before saving.");
            return;
        }
        let mut note = editor.note.clone();
        note.body = value.into();
        let mut notes = self.review.notes.clone();
        let i = editor.index.unwrap_or(notes.len());
        if i == notes.len() {
            notes.push(note)
        } else {
            notes[i] = note
        }
        if let Err(e) = batch(&notes) {
            editor.problem = Some(e);
            return;
        }
        self.review.at = i;
        self.review.notes = notes;
        self.review.removed.clear();
        self.notice = Some(
            if editor.index.is_some() {
                "Note updated"
            } else {
                "Note added"
            }
            .into(),
        );
        self.end_edit();
    }
    pub(super) fn end_edit(&mut self) {
        self.modal = if self.review.editor.take().is_some_and(|e| e.from_notes) {
            Modal::Notes
        } else {
            Modal::None
        };
    }
    pub(super) fn remove_note(&mut self, i: usize) {
        if i < self.review.notes.len() {
            self.review.removed = vec![(i, self.review.notes.remove(i))];
            self.review.given = false;
            self.review.at = i.min(self.review.notes.len().saturating_sub(1));
        }
    }
    pub(super) fn undo_remove(&mut self) {
        for (i, note) in std::mem::take(&mut self.review.removed) {
            let i = i.min(self.review.notes.len());
            self.review.notes.insert(i, note);
            self.review.at = i;
        }
    }
    pub(super) fn note_at(&self, line: usize) -> Option<usize> {
        let d = self.diff.as_ref()?;
        self.review.notes.iter().position(|n| {
            n.start <= line
                && line <= n.end
                && n.source == self.call
                && n.digest == d.patch.digest
                && n.file == d.patch.file
        })
    }
}
