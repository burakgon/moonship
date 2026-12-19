//! The menus of the notes in a file's head (0.31): "Notes (3)", the notes
//! not resolved, each where it is with its first words and Resolve, and
//! the resolved ones on request; and Send's chevron: the agents of the
//! workspace, a new chat with each agent there is, and Copy Notes as Text.
use super::handing::NotesTo;
use super::menu::{Menu, Offer};
use super::*;
use crate::app::line_notes::{self, head::Press};
use std::path::PathBuf;

/// The first words of a note, on one line, short.
fn first_words(body: &str) -> String {
    let line = body.trim().lines().next().unwrap_or_default();
    let mut words: String = line.chars().take(48).collect();
    if line.chars().count() > 48 || body.trim().lines().nth(1).is_some() {
        words.push('…');
    }
    words
}

impl Viewer {
    /// A press on the notes of the file's head.
    pub(super) fn notes_pressed(&mut self, view: View, press: Press) {
        let Some(f) = self.files.as_deref() else { return };
        let (id, connection, place) = (f.id, f.connection.clone(), f.notes_place());
        match press {
            Press::List(under) => {
                if let Some(place) = place {
                    self.notes_list(view, place, under, false);
                }
            }
            Press::Send => self.send_notes(view, id, connection, place, NotesTo::Named),
            Press::More(under) => self.notes_send_menu(view, id, under),
        }
    }

    /// The list of notes under their button: those not resolved, and, on
    /// request, the resolved ones.
    fn notes_list(&mut self, view: View, place: PathBuf, under: Rect, resolved: bool) {
        let mut notes = line_notes::with(&place, |book| book.notes.clone());
        // By file and line, as they are read.
        notes.sort_by(|a, b| (a.path(), a.span().0).cmp(&(b.path(), b.span().0)));
        let shown = self.files.as_deref().map(|f| f.notes_head.clone()).unwrap_or_default();
        let mut menu = Menu::new();
        menu.caption(&line_notes::head::caption(&shown));
        for note in notes.iter().filter(|note| !note.resolved) {
            menu.add(note.place(), Offer::NoteGo(place.clone(), note.id));
            let sent = crate::app::files::notes::sent_words(note);
            let line = if note.sent > 0 { format!("{} · {sent}", first_words(&note.body)) } else { first_words(&note.body) };
            menu.line(&line);
            menu.aside("Resolve", Offer::NoteResolve(place.clone(), note.id, true));
        }
        let gone: Vec<_> = notes.iter().filter(|note| note.resolved).collect();
        if !gone.is_empty() {
            menu.rule();
            if resolved {
                for note in gone {
                    menu.add(note.place(), Offer::NoteGo(place.clone(), note.id));
                    menu.line(&format!("{} · {}", first_words(&note.body), crate::app::files::notes::sent_words(note)));
                    menu.aside("Unresolve", Offer::NoteResolve(place.clone(), note.id, false));
                }
            } else {
                let said = if gone.len() == 1 { "1 resolved".to_owned() } else { format!("{} resolved", gone.len()) };
                menu.add(said, Offer::NotesResolved(place.clone(), under));
                menu.aside("Show", Offer::NotesResolved(place.clone(), under));
            }
        }
        self.offer_at(view, menu, Some(under));
    }

    /// Send's chevron: the running agents of the workspace, the one Send
    /// names ticked; a new chat with each agent there is; the notes as
    /// text.
    fn notes_send_menu(&mut self, view: View, id: u32, under: Rect) {
        let Some(bar) = &self.bar else { return };
        let named = self.notes_target(id).map(|(agent, _)| agent);
        let waiting = self.files.as_deref().map_or(0, |f| f.notes_head.waiting);
        let mut menu = Menu::new();
        menu.caption(&if waiting == 1 { "Send 1 note to".to_owned() } else { format!("Send {waiting} notes to") });
        let focus = bar.focus();
        let mut running: Vec<u32> = self.agents_beside(id).into_iter().map(|(agent, _)| agent).collect();
        running.extend(self.agents_sharing(id));
        let rows: Vec<(u32, String)> = running
            .into_iter()
            .map(|agent| {
                let chat = self.talks.shows(&self.connection, bar, agent) == Some(true);
                let place = match (Some(agent) == focus, chat) {
                    (true, true) => "this chat".to_owned(),
                    (true, false) => "this Terminal".to_owned(),
                    (false, _) => bar.name(agent).into_owned(),
                };
                (agent, format!("{} · {place}", self.agent_name(agent)))
            })
            .collect();
        for (agent, title) in rows {
            menu.choose(title, Some(agent) == named, Offer::NotesTo(NotesTo::Agent(agent)));
        }
        menu.rule();
        let how = if self.settings.chat { "New Chat with" } else { "New Terminal with" };
        for agent in agents::AGENTS.into_iter().filter(|agent| self.connection.available(*agent)) {
            menu.add(format!("{how} {}", agent.title()), Offer::NotesTo(NotesTo::New(agent)));
        }
        menu.rule();
        menu.add("Copy Notes as Text", Offer::NotesTo(NotesTo::Copy));
        self.offer_at(view, menu, Some(under));
    }

    /// What a menu of the notes chose.
    pub(super) fn take_notes_offer(&mut self, view: View, offer: Offer) {
        match offer {
            Offer::NoteGo(place, id) => self.go_to_note(view, &place, id),
            Offer::NoteResolve(place, id, resolved) => {
                line_notes::resolve(&place, id, resolved);
                if let Some(f) = self.files.as_deref_mut() {
                    f.notes_changed();
                }
            }
            Offer::NotesResolved(place, under) => self.notes_list(view, place, under, true),
            Offer::NotesTo(to) => {
                let Some(f) = self.files.as_deref() else { return };
                let (id, connection, place) = (f.id, f.connection.clone(), f.notes_place());
                self.send_notes(view, id, connection, place, to);
            }
            _ => {}
        }
        view.request_frame();
    }

    /// Goes to a note: its file opened at its lines, a resolved one shown
    /// whole.
    fn go_to_note(&mut self, view: View, place: &std::path::Path, id: u64) {
        let Some(note) = line_notes::with(place, |book| book.notes.iter().find(|n| n.id == id).cloned()) else { return };
        let Some(f) = self.files.as_deref_mut() else { return };
        let here = f.editor_path().is_some_and(|path| path == note.path());
        if here {
            f.go_to_note(id);
            return;
        }
        let file = f.id;
        let (start, _) = note.span();
        self.open_file(view, file, note.path().to_owned(), start + 1);
        if let Some(f) = self.files.as_deref_mut() {
            f.go_to_note(id);
        }
    }
}
