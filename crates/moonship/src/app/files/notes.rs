//! Notes on lines of any file of a project, for the agent: written on a
//! line or on lines chosen, in the source or in rendered Markdown, in a gap
//! that opens under the lines and pushes the code below down; shown as a
//! card under their lines, with Edit, Delete and Resolve; a resolved one
//! folded to one line. They are kept with the diff's notes in one store
//! (`line_notes`), and sent with them in one message.
use super::{
    Action, Dialog, Files, Outcome,
    layout::{Bounds, Canvas, bottom, px, rect, right},
};
use crate::app::{
    card::{self, tint},
    glyphs::Style,
    line_notes::{self, At, FileAt, Note},
    multiline,
    renderer::{Align, Mark},
    sidebar::Rect,
    talk::text::wrap_words,
    voice::fields::{self, Hears, Took},
};
use desktop::window::{Event, KeyKind, MouseKind, View, modifiers::*};
use std::path::PathBuf;

/// The most rows of a note's words its card shows.
const SHOWN: usize = 6;
const DELETED: &str = "Note deleted";
/// What the field asks, and what it says under the words.
const ASKS: &str = "What should the agent know about these lines?";

/// A note being written on lines of the file in front: a new one, or one
/// kept, by its id.
pub(super) struct Writing {
    pub start: usize,
    pub end: usize,
    pub body: multiline::Editor,
    pub id: Option<u64>,
    pub problem: Option<&'static str>,
}

/// A note's card under its lines, in rows of the file's lines.
struct Card {
    index: usize,
    line: usize,
    words: Vec<String>,
    rows: usize,
    note: Note,
    /// A resolved note, folded to one line.
    folded: bool,
}

/// "line 18", "lines 13–15".
fn lines_word(start: usize, end: usize) -> String {
    if start == end { format!("line {}", start + 1) } else { format!("lines {}–{}", start + 1, end + 1) }
}

impl Files {
    /// Where the notes of this project are kept.
    pub fn notes_place(&self) -> Option<PathBuf> {
        if self.glance {
            return None;
        }
        let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root);
        line_notes::place(self.connection.name(), root)
    }

    /// The notes on lines of the file in front, by where they are kept.
    fn notes_here(&self) -> Vec<(usize, Note)> {
        let (Some(place), Some(e)) = (self.notes_place(), &self.editor) else { return Vec::new() };
        let path = &e.doc.path;
        line_notes::with(&place, |book| {
            book.notes.iter().enumerate().filter(|(_, n)| matches!(&n.at, At::File(at) if &at.path == path)).map(|(i, n)| (i, n.clone())).collect()
        })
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
        let lines: Vec<&str> = e.field.value.split('\n').collect();
        line_notes::with(&place, |book| {
            let mut moved = false;
            for note in book.notes.iter_mut().chain(book.drafts.iter_mut()) {
                if let At::File(at) = &mut note.at
                    && &at.path == path
                {
                    moved |= settle(at, &lines);
                }
            }
            if moved {
                book.touch();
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
                let (_, end) = note.span();
                let folded = note.resolved && !self.unfolded.contains(&note.id);
                let mut words = if folded { Vec::new() } else { wrap_words(note.body.trim(), Style::Message, width) };
                if words.len() > SHOWN {
                    words.truncate(SHOWN);
                    words[SHOWN - 1].push('…');
                }
                let rows = if folded { 1 } else { 1 + words.len().max(1) + usize::from(note.moved_away()) };
                Card { index, line: end.min(last), words, rows, note, folded }
            })
            .collect();
        cards.sort_by_key(|card| (card.line, card.index));
        cards
    }

    /// Rows of the field of the note being written, in its gap: as many as
    /// its words need, with its line of buttons.
    fn writing_rows(&self, b: Bounds) -> Option<(usize, usize)> {
        let (w, e) = (self.writing.as_ref()?, self.editor.as_ref()?);
        if self.previewing() || self.table.is_some() {
            return None;
        }
        let p = |x| px(b.scale, x);
        let text = crate::between(w.body.height(Self::card_width(b) - p(24.), b.scale), p(39.), p(186.));
        let rows = ((text + p(50.)) as usize).div_ceil(b.step.max(1) as usize);
        Some((w.end.min(e.lines.len().saturating_sub(1)), rows))
    }

    /// Room under the lines: first for the note being written, then for
    /// the cards of the notes.
    pub(super) fn lay_notes(&mut self, b: Bounds) {
        let mut gaps: Vec<(usize, usize)> = Vec::new();
        let writing = self.writing_rows(b);
        let mut all: Vec<(usize, usize)> = writing.into_iter().collect();
        all.extend(self.cards(b).into_iter().map(|card| (card.line, card.rows)));
        all.sort_by_key(|&(line, _)| line);
        for (line, rows) in all {
            match gaps.last_mut() {
                Some(gap) if gap.0 == line => gap.1 += rows,
                _ => gaps.push((line, rows)),
            }
        }
        if let Some(e) = &mut self.editor {
            e.gaps = gaps;
        }
    }

    /// The first row of the screen under line `line`'s last row.
    fn under(&self, b: Bounds, line: usize, stacked: usize) -> Option<i32> {
        let e = self.editor.as_ref()?;
        let row = e.rows.partition_point(|r| r.line <= line).max(1) - 1;
        Some(b.row(e.shown(row) + 1 + stacked, e.top).y)
    }

    /// The cards of the notes, under their lines.
    pub(super) fn draw_notes(&self, c: &mut Canvas, b: Bounds) {
        let p = |x| px(b.scale, x);
        let ch = c.theme.chrome;
        let width = Self::card_width(b);
        let writing = self.writing_rows(b);
        c.p.marks.push(Mark::Clip(Some(b.body)));
        let (mut stacked, mut under) = (0, None);
        for card in self.cards(b) {
            if under != Some(card.line) {
                stacked = writing.filter(|&(line, _)| line == card.line).map_or(0, |(_, rows)| rows);
            }
            let Some(top) = self.under(b, card.line, stacked) else { continue };
            (stacked, under) = (stacked + card.rows, Some(card.line));
            let height = card.rows as i32 * b.step;
            if top > bottom(b.body) || top + height < b.body.y {
                continue;
            }
            let r = rect(b.code.x - p(8.), top + p(3.), width, height - p(6.));
            let index = card.index.min(u16::MAX as usize) as u16;
            let (start, end) = card.note.span();
            let sent = sent_words(&card.note);
            if card.folded {
                // A resolved note, folded: one line, and Show.
                c.p.fill(r, 8., tint(ch.label, 0x08));
                let show = (Style::Message.wide("Show") * b.scale).ceil() as i32 + p(16.);
                let button = rect(right(r) - show - p(6.), r.y + (r.height - p(20.)) / 2, show, p(20.));
                c.p.sized(rect(r.x + p(10.), r.y, p(13.), r.height), crate::app::icons::Icon::Check, 12., ch.tertiary);
                let said = format!("Resolved note on {} · {sent}", lines_word(start, end));
                c.p.text(rect(r.x + p(30.), r.y, button.x - r.x - p(38.), r.height), &said, Style::Note, Align::Start, ch.tertiary);
                c.button(Action::ShowNote(index), button, "Show", Style::Message, crate::app::look::link_ink(c.theme));
                continue;
            }
            card::small(r, 8., b.scale, c.theme, c.p.marks);
            // A press on it opens it; its buttons come after, and are
            // found first.
            c.hit(Action::Note(index), r);
            // Its rows a little closer than the code's, so that its text
            // keeps a margin at the foot as at the head.
            let pad = p(5.);
            let step = (r.height - pad * 2) / card.rows.max(1) as i32;
            let line = |n: usize| rect(r.x + p(12.), r.y + pad + n as i32 * step, r.width - p(24.), step);
            let head = line(0);
            let at = |x: i32, w: i32| rect(x, head.y + (head.height - p(20.)) / 2, w, p(20.));
            let wide = |words: &str| (Style::Message.wide(words) * b.scale).ceil() as i32 + p(16.);
            let mut x = right(head) + p(8.);
            let mut buttons = Vec::new();
            if card.note.resolved {
                buttons.push((Action::UnresolveNote(index), "Unresolve", ch.secondary));
                buttons.push((Action::RemoveNote(index), "Delete", ch.secondary));
                buttons.push((Action::ShowNote(index), "Hide", ch.secondary));
            } else {
                buttons.push((Action::ResolveNote(index), "Resolve", crate::app::look::link_ink(c.theme)));
                buttons.push((Action::RemoveNote(index), "Delete", ch.secondary));
                buttons.push((Action::Note(index), "Edit", ch.secondary));
            }
            for (action, words, ink) in buttons {
                let width = wide(words);
                let place = at(x - width, width);
                x = place.x - p(4.);
                c.button(action, place, words, Style::Message, ink);
            }
            let whose = if card.note.resolved { "Resolved note" } else { "Your note" };
            let said = format!("{whose} · {} · {sent}", lines_word(start, end));
            c.p.text(rect(head.x, head.y, x - head.x - p(8.), head.height), &said, Style::Note, Align::Start, ch.tertiary);
            for (n, words) in card.words.iter().enumerate() {
                c.p.text(line(n + 1), words, Style::Message, Align::Start, ch.label);
            }
            if card.note.moved_away() {
                let said = "Its lines have changed since it was written.";
                c.p.text(line(card.rows - 1), said, Style::Note, Align::Start, c.theme.status_label("blocked"));
            }
        }
        c.p.marks.push(Mark::Clip(None));
    }

    /// Where the note being written is, and its field: in its gap under
    /// its lines; in a rendered view or a table, at the foot.
    fn sheet(&self, b: Bounds) -> Option<(Rect, Rect)> {
        self.writing.as_ref()?;
        let p = |x| px(b.scale, x);
        let (sheet, buttons) = match self.writing_rows(b) {
            Some((line, rows)) => {
                let top = self.under(b, line, 0)?;
                (rect(b.code.x - p(8.), top + p(4.), Self::card_width(b), rows as i32 * b.step - p(8.)), p(40.))
            }
            None => {
                let w = self.writing.as_ref()?;
                let width = (b.body.width - p(28.)).min(p(520.)).max(p(120.));
                let x = (b.code.x - p(8.)).min(right(b.body) - p(14.) - width).max(b.body.x + p(6.));
                let text = crate::between(w.body.height(width, b.scale), p(39.), p(186.));
                let height = (text + p(42.)).min(b.body.height);
                (rect(x, (bottom(b.body) - height - p(14.)).max(b.body.y), width, height), p(42.))
            }
        };
        Some((sheet, rect(sheet.x, sheet.y, sheet.width, sheet.height - buttons)))
    }

    /// The note being written, with what keeps it and what leaves it.
    pub(super) fn draw_writing(&self, c: &mut Canvas, b: Bounds, keys: bool) -> Option<Rect> {
        let (w, (sheet, field)) = (self.writing.as_ref()?, self.sheet(b)?);
        let p = |x| px(b.scale, x);
        let ch = c.theme.chrome;
        c.p.marks.push(Mark::Clip(Some(b.body)));
        card::small(sheet, 10., b.scale, c.theme, c.p.marks);
        crate::app::look::edge_of(&mut c.p, sheet, 10., 1., tint(c.theme.accent(), 0xc0));
        c.hit(Action::NoteBody, sheet);
        let caret = w.body.draw_focused(&mut c.p, field, c.theme, ASKS, keys);
        let row = rect(sheet.x + p(8.), bottom(sheet) - p(34.), sheet.width - p(16.), p(26.));
        let save = if w.id.is_some() { "Save Note" } else { "Add Note" };
        let width = (Style::Message.wide(save) * b.scale).ceil() as i32 + p(24.);
        let main = rect(right(row) - width, row.y, width, row.height);
        if !w.body.begun() {
            c.p.fill(main, 8., tint(ch.label, 0x12));
            c.p.text(main, save, Style::Message, Align::Center, ch.tertiary);
        } else {
            let over = self.hover == Some(Action::SaveNote);
            crate::app::look::button(&mut c.p, main, save, None, crate::app::look::Kind::Main, crate::app::look::State::hover(over), c.theme);
            c.hit(Action::SaveNote, main);
        }
        let width = (Style::Message.wide("Cancel") * b.scale).ceil() as i32 + p(24.);
        let cancel = rect(main.x - p(6.) - width, row.y, width, row.height);
        c.button(Action::CancelNote, cancel, "Cancel", Style::Message, ch.label);
        let mut left = row.x + p(4.);
        if let Some(index) = w.id.and_then(|id| self.index_of(id)) {
            let width = (Style::Message.wide("Delete") * b.scale).ceil() as i32 + p(24.);
            c.button(Action::RemoveNote(index.min(u16::MAX as usize) as u16), rect(row.x, row.y, width, row.height), "Delete", Style::Message, ch.label);
            left = row.x + width + p(10.);
        }
        let told = match w.problem {
            Some(problem) => (problem.to_owned(), c.theme.status_label("error")),
            None => {
                let key = crate::app::look::COMMAND_RETURN_KEY;
                let said = if w.id.is_some() { "saves it" } else { "adds it" };
                let lines = lines_word(w.start, w.end);
                (format!("{}{} · {key} {said}", lines[..1].to_uppercase(), &lines[1..]), ch.tertiary)
            }
        };
        c.p.text(rect(left, row.y, cancel.x - p(8.) - left, row.height), &told.0, Style::Note, Align::Start, told.1);
        c.p.marks.push(Mark::Clip(None));
        keys.then_some(caret)
    }

    /// Where the note `id` is in the store now.
    fn index_of(&self, id: u64) -> Option<usize> {
        line_notes::with(&self.notes_place()?, |book| book.index(id))
    }

    /// A note on the lines chosen, or on the line of the cursor: the one
    /// there already, or what was typed for them and left.
    pub(super) fn add_note(&mut self) {
        let Some(place) = self.notes_place().filter(|_| self.editor.is_some()) else { return };
        match line_notes::with(&place, |book| (book.newer, book.unreadable, book.lacks_some())) {
            (true, ..) => return self.say(line_notes::NEWER),
            (_, true, _) => return self.say(line_notes::UNREADABLE),
            (.., true) => self.say(line_notes::SOME),
            _ => {}
        }
        let Some(e) = &self.editor else { return };
        let (start, end) = e.line_span();
        if end - start + 1 > line_notes::LINES {
            return self.say(line_notes::TOO_MANY);
        }
        let path = e.doc.path.clone();
        let here = |n: &Note| matches!(&n.at, At::File(at) if at.path == path && !at.changed && (at.start, at.end) == (start, end));
        let same = line_notes::with(&place, |book| book.notes.iter().position(|n| here(n) && !n.resolved));
        if let Some(index) = same {
            return self.edit_note(index);
        }
        self.leave_note();
        let draft = line_notes::with(&place, |book| {
            let at = book.drafts.iter().position(here)?;
            book.touch();
            Some(book.drafts.remove(at).body)
        });
        self.writing = Some(Writing { start, end, body: multiline::Editor::new(draft.unwrap_or_default()), id: None, problem: None });
    }

    /// The note kept at `index`, opened to be changed.
    pub(super) fn edit_note(&mut self, index: usize) {
        let Some(place) = self.notes_place() else { return };
        let Some(note) = line_notes::with(&place, |book| book.notes.get(index).cloned()) else { return };
        let At::File(at) = &note.at else { return };
        self.leave_note();
        self.writing = Some(Writing { start: at.start, end: at.end, body: multiline::Editor::new(note.body.clone()), id: Some(note.id), problem: None });
    }

    /// Keeps the note written, when there is anything in it and the
    /// message would still go: the lines as they are now with it.
    pub(super) fn save_note(&mut self) {
        let (Some(place), Some(e), Some(w)) = (self.notes_place(), &self.editor, &self.writing) else { return };
        // What is being said into it stands there first.
        if fields::first(&w.body, 0) {
            return;
        }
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
        let (start, end, id) = (w.start, w.end, w.id);
        let done = line_notes::with(&place, |book| {
            let mut notes = book.notes.clone();
            match id.and_then(|id| notes.iter_mut().find(|n| n.id == id)) {
                // A note changed keeps the lines it was written on, and
                // waits to be sent again.
                Some(old) => {
                    old.body = body;
                    old.sent = 0;
                }
                None if book.full() => return Err(line_notes::FULL),
                None => notes.push(Note::new(At::File(FileAt { path, start, end, lines, changed: false }), body)),
            }
            line_notes::fits(&notes)?;
            book.notes = notes;
            book.touch();
            Ok(())
        });
        self.notes_changed();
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
    /// lines, there again the next time.
    pub(super) fn leave_note(&mut self) {
        let Some(w) = self.writing.take() else { return };
        let body = w.body.field.value;
        if w.id.is_none() && !body.trim().is_empty()
            && let (Some(e), Some(place)) = (&self.editor, self.notes_place())
        {
            let lines = vec![String::new(); w.end - w.start + 1];
            let draft = Note::new(At::File(FileAt { path: e.doc.path.clone(), start: w.start, end: w.end, lines, changed: false }), body);
            line_notes::with(&place, |book| {
                book.drafts.push(draft);
                book.touch();
            });
        }
    }

    pub(super) fn remove_note(&mut self, index: usize) {
        let Some(place) = self.notes_place() else { return };
        let Some(id) = line_notes::with(&place, |book| book.notes.get(index).map(|n| n.id)) else { return };
        line_notes::delete(&place, id);
        self.notes_changed();
        if self.writing.as_ref().is_some_and(|w| w.id == Some(id)) {
            self.writing = None;
        }
        self.say(DELETED);
    }

    /// Resolves the note at `index`, or takes that back. A resolved note
    /// folds to one line; it goes in no message.
    pub(super) fn resolve_note(&mut self, index: usize, resolved: bool) {
        let Some(place) = self.notes_place() else { return };
        let Some(id) = line_notes::with(&place, |book| book.notes.get(index).map(|n| n.id)) else { return };
        if self.writing.as_ref().is_some_and(|w| w.id == Some(id)) {
            self.writing = None;
        }
        line_notes::resolve(&place, id, resolved);
        self.unfolded.remove(&id);
        self.notes_changed();
    }

    /// A resolved note shown whole, or folded again.
    pub(super) fn show_note(&mut self, index: usize) {
        let Some(place) = self.notes_place() else { return };
        let Some(id) = line_notes::with(&place, |book| book.notes.get(index).map(|n| n.id)) else { return };
        if !self.unfolded.remove(&id) {
            self.unfolded.insert(id);
        }
    }

    /// Whether the head offers Undo for the note just deleted.
    pub(super) fn note_undo(&self) -> bool {
        self.notice() == Some(DELETED) && self.notes_place().is_some_and(|place| line_notes::can_undelete(&place))
    }

    /// The note deleted last comes back as it was, where it was.
    pub(super) fn undelete_note(&mut self) {
        if self.notes_place().is_some_and(|place| line_notes::undelete(&place)) {
            self.notes_changed();
            self.say("Note brought back");
        }
    }

    /// Goes to the note `id` of this file: its lines in sight, a resolved
    /// one shown whole.
    pub fn go_to_note(&mut self, id: u64) {
        let Some(place) = self.notes_place() else { return };
        let Some(note) = line_notes::with(&place, |book| book.notes.iter().find(|n| n.id == id).cloned()) else { return };
        if note.resolved {
            self.unfolded.insert(id);
        }
        self.goto(note.span().0 + 1);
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
                } else if enter && (k.modifiers & COMMAND != 0 || k.modifiers & CONTROL != 0 && !cfg!(target_os = "macos")) {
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
                w.problem = (!w.body.insert(text)).then_some(line_notes::TOO_LONG);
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

    /// The note being written, wherever it is written.
    pub(super) fn describe_writing(&self, b: Bounds, out: &mut String) {
        use std::fmt::Write as _;
        if let (Some(w), Some((sheet, _))) = (&self.writing, self.sheet(b)) {
            let _ = writeln!(out, "file-note-writing {}-{} {sheet} {}", w.start + 1, w.end + 1, w.body.field.value.replace('\n', "⏎"));
        }
    }

    /// Lines of the screen in the description: the cards.
    pub(super) fn describe_notes(&self, b: Bounds, out: &mut String) {
        use std::fmt::Write as _;
        let Some(e) = &self.editor else { return };
        let writing = self.writing_rows(b);
        let mut stacked = (0, None);
        for card in self.cards(b) {
            if stacked.1 != Some(card.line) {
                stacked.0 = writing.filter(|&(line, _)| line == card.line).map_or(0, |(_, rows)| rows);
            }
            let row = e.rows.partition_point(|r| r.line <= card.line).max(1) - 1;
            let r = b.clipped(b.row(e.shown(row) + 1 + stacked.0, e.top));
            stacked = (stacked.0 + card.rows, Some(card.line));
            let (start, end) = card.note.span();
            let state = if card.note.resolved { "resolved" } else if card.note.sent > 0 { "sent" } else { "open" };
            let folded = if card.folded { " folded" } else { "" };
            let _ = writeln!(out, "file-note {}-{} {r} changed={} {state}{folded} {}", start + 1, end + 1, card.note.moved_away(), card.note.body.replace('\n', "⏎"));
        }
        let waiting = self.notes_head.waiting;
        if waiting > 0 {
            let _ = writeln!(out, "file-notes-waiting {waiting}");
        }
    }
}

/// Goes along with its lines to the nearest place they are whole in
/// `lines`, or stays and says they changed: whether any of that did.
fn settle(at: &mut FileAt, lines: &[&str]) -> bool {
    let n = at.lines.len();
    if n == 0 || at.lines.iter().all(String::is_empty) {
        return false;
    }
    let here = |from: usize| lines.get(from..from + n).is_some_and(|there| there.iter().zip(&at.lines).all(|(a, b)| a == b));
    let before = (at.start, at.changed);
    if here(at.start) {
        at.changed = false;
    } else if let Some(found) = (0..lines.len().saturating_sub(n - 1)).filter(|&from| lines[from] == at.lines[0] && here(from)).min_by_key(|&from| from.abs_diff(at.start)) {
        (at.start, at.end, at.changed) = (found, found + n - 1, false);
    } else {
        at.changed = true;
    }
    (at.start, at.changed) != before
}

/// "not sent", "sent 14:02", "sent 18 Dec".
pub fn sent_words(note: &Note) -> String {
    sent_at(note.sent)
}

/// The same, of when a note was sent (0: not yet).
pub fn sent_at(sent: u64) -> String {
    let note = Note { sent, ..Note::default() };
    if note.sent == 0 {
        return "not sent".into();
    }
    let now = crate::core::seconds();
    let offset = crate::sys::utc_offset(note.sent);
    let (at, today) = (note.sent as i64 + offset, now as i64 + offset);
    let minutes = at.rem_euclid(86_400) / 60;
    if at.div_euclid(86_400) == today.div_euclid(86_400) {
        return format!("sent {:02}:{:02}", minutes / 60, minutes % 60);
    }
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, month, date) = crate::crash::civil(at.div_euclid(86_400).max(0) as u64);
    format!("sent {date} {}", MONTHS[(month as usize).clamp(1, 12) - 1])
}

impl Hears for Files {
    fn named(&self) -> &'static str {
        "Note"
    }

    fn each(&mut self, take: &mut dyn FnMut(&mut multiline::Editor, bool) -> Took) -> bool {
        let keys = self.opening.is_none() && self.dialog == Dialog::None;
        let Some(w) = &mut self.writing else { return false };
        match take(&mut w.body, keys) {
            Took::No => return false,
            Took::Seen | Took::Keys => {}
            Took::Typed(fits) => w.problem = (!fits).then_some(line_notes::TOO_LONG),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_goes_with_its_lines_to_the_nearest_place_they_are_whole() {
        let mut at = FileAt { path: "a.rs".into(), start: 1, end: 2, lines: vec!["b".into(), "c".into()], changed: false };
        assert!(!settle(&mut at, &["a", "b", "c"]));
        assert!(settle(&mut at, &["new", "a", "b", "c"]) && (at.start, at.end) == (2, 3));
        assert!(settle(&mut at, &["a", "b", "x"]) && at.changed && at.start == 2);
    }
}
