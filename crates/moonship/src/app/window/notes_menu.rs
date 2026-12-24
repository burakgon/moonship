//! The menus of the notes in a file's head (0.31): "Notes (3)", the notes
//! not resolved, each where it is with its first words and Resolve, and
//! the resolved ones on request; and Send's chevron: the agents of the
//! workspace, a new chat with each agent there is, and Copy Notes as Text.
use super::handing::NotesTo;
use super::menu::{Menu, Offer};
use super::*;
use crate::app::changes::Shown as Lines;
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

/// An agent the notes can go to, with where it is: a tab with no name but
/// its agent's says no more than the agent.
fn agent_row(agent: &str, place: &str) -> String {
    if agent == place { agent.to_owned() } else { format!("{agent} · {place}") }
}

impl Viewer {
    /// A press on the notes of the file's head.
    pub(super) fn notes_pressed(&mut self, view: View, press: Press) {
        let Some(f) = self.files.as_deref() else { return };
        let (id, place) = (f.id, f.notes_place());
        self.notes_press(view, id, place, press);
    }

    /// A press on the notes of a head, a file's or a diff's: of the project
    /// whose notes are at `place`, Terminal `id`'s.
    pub(super) fn notes_press(&mut self, view: View, id: u32, place: Option<PathBuf>, press: Press) {
        let connection = self.connection.clone();
        match press {
            Press::List(under) => {
                if let Some(place) = place {
                    self.notes_list(view, place, under, false);
                }
            }
            Press::Send => self.send_notes(view, id, connection, place, NotesTo::Named),
            Press::More(under) => self.notes_send_menu(view, id, place, under),
        }
    }

    /// The list of notes under their button: those not resolved, and, on
    /// request, the resolved ones.
    fn notes_list(&mut self, view: View, place: PathBuf, under: Rect, resolved: bool) {
        let mut notes = line_notes::with(&place, |book| book.notes.clone());
        // By file and line, as they are read.
        notes.sort_by(|a, b| (a.path(), a.span().0).cmp(&(b.path(), b.span().0)));
        let shown = self.notes_shown(&place);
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
    fn notes_send_menu(&mut self, view: View, id: u32, place: Option<PathBuf>, under: Rect) {
        let waiting = place.as_ref().map_or(0, |place| line_notes::waiting(place).len());
        let Some(bar) = &self.bar else { return };
        let named = self.notes_target(id).map(|(agent, _)| agent);
        let mut menu = Menu::new();
        menu.caption(&if waiting == 1 { "Send 1 Note to".to_owned() } else { format!("Send {waiting} Notes to") });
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
                (agent, agent_row(&self.agent_name(agent), &place))
            })
            .collect();
        for (agent, title) in rows {
            menu.choose(title, Some(agent) == named, Offer::NotesTo(id, place.clone(), NotesTo::Agent(agent)));
        }
        menu.rule();
        let how = if self.settings.chat { "New Chat with" } else { "New Terminal with" };
        for agent in agents::AGENTS.into_iter().filter(|agent| self.connection.available(*agent)) {
            menu.add(format!("{how} {}", self.new_title(agent)), Offer::NotesTo(id, place.clone(), NotesTo::New(agent)));
        }
        menu.rule();
        menu.add("Copy Notes as Text", Offer::NotesTo(id, place, NotesTo::Copy));
        menu.end();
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
                if let Some(changes) = self.changes.as_mut() {
                    changes.keep_notes();
                }
            }
            Offer::NotesResolved(place, under) => self.notes_list(view, place, under, true),
            Offer::NotesTo(id, place, to) => {
                let connection = self.connection.clone();
                self.send_notes(view, id, connection, place, to);
            }
            _ => {}
        }
        view.request_frame();
    }

    /// What a head says of the notes at `place`.
    fn notes_shown(&self, place: &std::path::Path) -> line_notes::head::Shown {
        let (unresolved, waiting, resolved) = line_notes::with(place, |book| (book.unresolved(), book.notes.iter().filter(|n| n.open()).count(), book.notes.len() - book.unresolved()));
        line_notes::head::Shown { unresolved, waiting, resolved, agent: None, saving: false }
    }

    /// What the lines of a note on a diff are of, for the page to open it, and
    /// its name: what is not committed, a commit or the branch. None where the
    /// repository tells it no more, as a commit that was amended.
    fn noted_on(&self, of: Option<&str>, at: &line_notes::DiffAt) -> Option<(Lines, String)> {
        if at.source == 0 {
            return Some((Lines::File(at.path.clone()), String::new()));
        }
        let of = of.or_else(|| Some(self.bar.as_ref()?.workspace_in_front()?.id.as_str()))?;
        let is = |shown: &Lines| match shown {
            Lines::Commit(key) => at.source == 1 && at.commit == *key,
            Lines::Branch(_) => at.source == 2,
            _ => false,
        };
        self.shipping.sources(of).into_iter().find_map(|source| Some((source.shown.filter(is)?, source.name)))
    }

    /// Goes to a note: a file's opened at its lines, a resolved one shown
    /// whole; a diff's in the diff, its file unfolded.
    fn go_to_note(&mut self, view: View, place: &std::path::Path, id: u64) {
        let Some(note) = line_notes::with(place, |book| book.notes.iter().find(|n| n.id == id).cloned()) else { return };
        let (start, _) = note.span();
        if let line_notes::At::Diff(at) = &note.at {
            let of = self.changes.as_ref().map(|changes| changes.home.of.clone());
            if !self.changes.as_ref().is_some_and(|changes| changes.shows(&note)) {
                match (self.noted_on(of.as_deref(), at), of.is_some()) {
                    (Some((shown, name)), _) => self.open_review(view, of.as_deref(), Some(shown), &name),
                    (None, false) => self.open_review(view, None, Some(Lines::File(note.path().to_owned())), ""),
                    (None, true) => {}
                }
            }
            if let Some(changes) = self.changes.as_mut() {
                changes.go_to(view, note.path(), Some(start));
            }
            return;
        }
        let Some(f) = self.files.as_deref_mut() else {
            let Some(id_) = self.changes.as_ref().map(|c| c.home.terminal) else { return };
            self.open_file(view, id_, note.path().to_owned(), start + 1);
            if let Some(f) = self.files.as_deref_mut() {
                f.go_to_note(id);
            }
            return;
        };
        if f.editor_path().is_some_and(|path| path == note.path()) {
            f.go_to_note(id);
            return;
        }
        let file = f.id;
        self.open_file(view, file, note.path().to_owned(), start + 1);
        if let Some(f) = self.files.as_deref_mut() {
            f.go_to_note(id);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_agent_whose_tab_has_no_name_of_its_own_is_said_once() {
        assert_eq!(super::agent_row("Claude Code", "Claude Code"), "Claude Code");
        assert_eq!(super::agent_row("Codex", "Write the tests"), "Codex · Write the tests");
        assert_eq!(super::agent_row("Codex", "this Terminal"), "Codex · this Terminal");
    }
}
