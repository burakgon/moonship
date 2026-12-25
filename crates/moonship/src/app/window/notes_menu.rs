//! The menus of the notes in a file's head (0.31): "Notes (3)", the notes
//! not resolved, each where it is with its first words and Resolve, and
//! the resolved ones on request; and Send's chevron: the agents of the
//! workspace, a new chat with each agent there is, and Copy Notes as Text.
//!
//! Each repository keeps its notes in a store of its own. Where a workspace
//! has several they are read as one: a person goes through what changed in
//! all of them and gives an agent what they wrote once.
use super::handing::NotesTo;
use super::menu::{Menu, Offer};
use super::*;
use crate::app::changes::Shown as Lines;
use crate::app::line_notes::{self, head::{Press, Shown}};
use std::path::PathBuf;

/// One of the stores whose notes go together.
pub(super) struct Store {
    pub place: PathBuf,
    /// Its repository, by its id, or the workspace for the folder that holds
    /// them: where files go by repository.
    of: Option<String>,
    /// What stands over its notes in the list, where there are several.
    name: Option<String>,
    /// What an agent is told over them, where another's go along.
    pub over: String,
}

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
    /// The stores whose notes are counted, listed and handed over with those
    /// at `place`: where the files of the workspace in front go by
    /// repository, that of each whose folder is there, in the project's
    /// order, and of the folder that holds them. Any other goes alone.
    pub(super) fn notes_with(&self, place: &std::path::Path) -> Vec<Store> {
        let computer = self.connection.name();
        let store = |folder: &str, id: &str, name: &str, over: String, several: bool| {
            let place = line_notes::place_of_workspace(computer, folder, id)?;
            Some(Store { place, of: Some(id.to_owned()), name: several.then(|| crate::app::text_field::visible(name)), over })
        };
        let mut stores = Vec::new();
        if let Some(ws) = self.bar.as_ref().and_then(Bar::workspace_in_front).filter(|ws| ws.by_repository()) {
            let several = ws.several();
            let there = || ws.repositories.iter().filter(|one| !one.missing);
            stores.extend(there().filter_map(|one| store(&one.folder, &one.id, &one.name, one.over(), several)));
            if ws.repositories.iter().all(|one| one.folder != ws.folder) {
                let name = ws.folder.rsplit('/').next().unwrap_or_default();
                let over = format!("Beside the repositories, in {}:", crate::app::text_field::visible(&ws.folder));
                let around = store(&ws.folder, &ws.id, name, over, several);
                // Written while its files went by that folder alone.
                if let Some(around) = around.as_ref().filter(|around| line_notes::look(&around.place, |book| !book.notes.is_empty() || !book.drafts.is_empty())) {
                    let mut inside: Vec<(&str, PathBuf)> = there()
                        .filter_map(|one| Some((std::path::Path::new(&one.folder).strip_prefix(&ws.folder).ok()?.to_str()?, line_notes::place(computer, &one.folder)?)))
                        .collect();
                    // The innermost first, where one is in another.
                    inside.sort_by_key(|(way, _)| std::cmp::Reverse(way.len()));
                    inside.iter().for_each(|(way, place)| line_notes::part(&around.place, way, place));
                }
                stores.extend(around);
            }
        }
        if !stores.iter().any(|store| store.place == place) {
            stores = vec![Store { place: place.to_owned(), of: None, name: None, over: String::new() }];
        }
        stores
    }

    /// What a head says of the notes at `place` and those that go with them,
    /// and the agent Send names: that of Terminal `id`'s workspace.
    pub(super) fn notes_shown(&self, id: u32, place: Option<PathBuf>) -> Shown {
        let stores = place.map(|place| self.notes_with(&place)).unwrap_or_default();
        Shown { agent: self.notes_target(id).map(|(_, name)| name), ..Shown::of(stores.iter().map(|store| store.place.as_path())) }
    }

    /// A press on the notes of the file's head.
    pub(super) fn notes_pressed(&mut self, view: View, press: Press) {
        let Some(f) = self.files.as_deref() else { return };
        let (id, place) = (f.id, f.notes_place());
        self.notes_press(view, id, place, press);
    }

    /// A press on the notes of a head, a file's or a diff's: of the project
    /// whose notes are at `place`, Terminal `id`'s.
    pub(super) fn notes_press(&mut self, view: View, id: u32, place: Option<PathBuf>, press: Press) {
        match press {
            Press::List(under) => {
                if let Some(place) = place {
                    self.notes_list(view, place, under, false);
                }
            }
            Press::Send => self.send_notes(view, id, place, NotesTo::Named),
            Press::More(under) => self.notes_send_menu(view, id, place, under),
        }
    }

    /// The list of notes under their button: those not resolved, and, on
    /// request, the resolved ones; of several repositories those of each
    /// under its name.
    fn notes_list(&mut self, view: View, place: PathBuf, under: Rect, resolved: bool) {
        let stores = self.notes_with(&place);
        let shown = Shown::of(stores.iter().map(|store| store.place.as_path()));
        let mut menu = Menu::new();
        menu.caption(&line_notes::head::caption(&shown));
        let kept: Vec<(Store, Vec<line_notes::Note>)> = stores
            .into_iter()
            .map(|store| {
                let mut notes = line_notes::look(&store.place, |book| book.notes.clone());
                // By file and line, as they are read.
                notes.sort_by(|a, b| (a.path(), a.span().0).cmp(&(b.path(), b.span().0)));
                (store, notes)
            })
            .collect();
        let rows = |menu: &mut Menu, over: bool| {
            for (store, notes) in &kept {
                let mut named = store.name.as_ref();
                for note in notes.iter().filter(|note| note.resolved == over) {
                    if let Some(name) = named.take() {
                        menu.heading(name);
                    }
                    menu.add(note.place(), Offer::NoteGo(store.place.clone(), note.id));
                    let sent = crate::app::files::notes::sent_words(note);
                    let line = if over || note.sent > 0 { format!("{} · {sent}", first_words(&note.body)) } else { first_words(&note.body) };
                    menu.line(&line);
                    menu.aside(if over { "Unresolve" } else { "Resolve" }, Offer::NoteResolve(store.place.clone(), note.id, !over));
                }
            }
        };
        rows(&mut menu, false);
        if shown.resolved > 0 {
            menu.rule();
            if resolved {
                rows(&mut menu, true);
            } else {
                let said = if shown.resolved == 1 { "1 resolved".to_owned() } else { format!("{} resolved", shown.resolved) };
                menu.add(said, Offer::NotesResolved(place.clone(), under));
                menu.aside("Show", Offer::NotesResolved(place, under));
            }
        }
        self.offer_at(view, menu, Some(under));
    }

    /// Send's chevron: the running agents of the workspace, the one Send
    /// names ticked; a new chat with each agent there is; the notes as
    /// text.
    fn notes_send_menu(&mut self, view: View, id: u32, place: Option<PathBuf>, under: Rect) {
        let waiting = self.notes_shown(id, place.clone()).waiting;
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
                self.send_notes(view, id, place, to);
            }
            _ => {}
        }
        view.request_frame();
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
    /// whole; a diff's in the diff, its file unfolded, or in the pull request
    /// it is of. Each in the repository it is kept for.
    fn go_to_note(&mut self, view: View, place: &std::path::Path, id: u64) {
        let Some(note) = line_notes::look(place, |book| book.notes.iter().find(|n| n.id == id).cloned()) else { return };
        let (start, _) = note.span();
        let of = self.notes_with(place).into_iter().find(|store| store.place == place).and_then(|store| store.of);
        let path = note.path().to_owned();
        if let line_notes::At::Diff(at) = &note.at {
            if let Some(page) = self.pull_page.as_mut().filter(|page| page.files_notes_store().as_deref() == Some(place)) {
                return page.go_to_note(view, &note);
            }
            let page = self.changes.as_ref().filter(|changes| of.as_ref().is_none_or(|of| changes.home.of == *of));
            if !page.is_some_and(|changes| changes.shows(&note)) {
                match (self.noted_on(of.as_deref(), at), page.is_some()) {
                    (Some((shown, name)), _) => self.open_review(view, of.as_deref(), Some(shown), &name),
                    (None, false) => self.open_review(view, of.as_deref(), Some(Lines::File(path.clone())), ""),
                    (None, true) => {}
                }
            }
            if let Some(changes) = self.changes.as_mut() {
                changes.go_to(view, &path, Some(start));
            }
            return;
        }
        let file = self.files.as_deref();
        let Some(beside) = file.map(|f| f.id).or_else(|| Some(self.changes.as_ref()?.home.terminal)) else { return };
        // Two repositories can have a file of one name.
        if !file.is_some_and(|f| f.editor_path().is_some_and(|open| open == path) && f.notes_place().is_some_and(|own| own == place)) {
            match of {
                Some(of) => self.open_file_of(view, &of, beside, path, start + 1),
                None => self.open_file(view, beside, path, start + 1),
            }
        }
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
