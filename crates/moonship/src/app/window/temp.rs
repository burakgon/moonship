//! Folders without a project in the window: the command that opens a shell in
//! one, and such a folder's menu, its keeping and its end.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::projects::{self, Workspace};
use crate::app::sidebar::Holds;

/// The Terminal in a computer's answer to `temp FOLDER`; its refusal in its
/// own words; and of an earlier Moonship, which does not know the word,
/// that it has to be updated.
fn opened(answer: Result<String, String>, older: impl FnOnce() -> String) -> Result<u32, String> {
    match answer {
        Err(reason) if reason == crate::projects::UNKNOWN => Err(older()),
        Err(reason) => Err(reason),
        Ok(body) => projects::read(&body)
            .and_then(|answer| projects::number(&body, answer.get("terminal")?))
            .filter(|&terminal| terminal > 0)
            .ok_or_else(|| "Could not confirm the temp project. Look at the list before trying again.".to_owned()),
    }
}

impl Viewer {
    /// New Temp Project: a shell in the home of the computer in front,
    /// whatever is in front of it, as a project that is never saved.
    pub(super) fn new_temp_project(&mut self, view: View) {
        self.open_temp(view, "~".into());
    }

    /// Asks the computer in front for a temp project in a folder there. Its
    /// Terminal comes in front when it answers; a refusal is said where a
    /// folder that could not be opened is, and nothing else happens.
    pub(super) fn open_temp(&mut self, view: View, folder: String) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.open_temp(view, folder));
        }
        let route = self.connection.clone();
        let tx = self.begin_opening(view, "temp project".into(), false);
        let waker = view.waker();
        let asked = std::thread::Builder::new().name("temp-project".into()).spawn(move || {
            let answer = opened(projects::request(&route, &["temp", &folder]), || projects::older(&route));
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        if asked.is_err() {
            self.opening_failed(view, "Could not open a temp project.");
        }
    }

    /// A temp project on a computer, from its "+": in the home there.
    pub(super) fn temp_on(&mut self, view: View, computer: String) {
        if computer == self.connection.name() && !self.connection.stale() {
            return self.new_temp_project(view);
        }
        self.go_to_computer(view, computer, computers::Then::Temp);
    }

    /// What a folder without a project can become: a project, or a workspace
    /// of the saved one it is in.
    pub(super) fn keep_item(&self, menu: &mut Menu, ws: &Workspace) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.projects.ready) else { return };
        let project = ws.keep_in.as_ref().and_then(|id| bar.projects.saved().find(|saved| saved.id == *id));
        let keep = match project {
            Some(project) => format!("Keep as Workspace in {}", bar.called(&project.root, &project.project)),
            None => "Keep as Project".to_owned(),
        };
        menu.add(keep, Offer::KeepTemp(ws.id.clone()));
    }

    /// Where such a folder is: its path, a window of its own, the editors.
    pub(super) fn loose_items(&self, menu: &mut Menu, ws: &Workspace) {
        menu.rule();
        if !ws.folder.is_empty() {
            menu.add("Copy Path", Offer::Copy(ws.folder.clone()));
        }
        self.window_items(menu, self.connection.name(), Holds::Workspace(ws.id.clone()));
        if !ws.folder.is_empty() {
            self.editor_items(menu, Self::folder_target(&ws.folder));
        }
    }

    /// The menu of a folder without a project where shells alone are open in
    /// it, of the computer in front: keeping it first, then its name and
    /// where it is, and its end.
    pub(super) fn temp_menu(&self, ws: &Workspace) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        menu.caption(&ws.name);
        self.keep_item(&mut menu, ws);
        if bar.projects.ready {
            menu.add("Rename…", Offer::RenameWorkspace(ws.id.clone()));
        }
        self.loose_items(&mut menu, ws);
        menu.rule();
        self.sleep_item(&mut menu, &self.row_agents(self.connection.name(), &crate::rows::Row::Workspace(ws.id.clone())), 1);
        // Its tabs close; the folder and what is in it stay.
        menu.add("Close Temp Project", Offer::CloseTemp(ws.id.clone()));
        let tabs = bar.tabs_in(&ws.id);
        if tabs > 1 {
            menu.key(&format!("{tabs} tabs"));
        }
        menu
    }

    /// Close Temp Project: its Terminals close together as a tab's do,
    /// after the question a running program asks for. Its row leaves by
    /// itself with the last of them.
    pub(super) fn close_temp(&mut self, view: View, workspace: &str) {
        let Some(bar) = &self.bar else { return };
        if !bar.projects.workspaces.iter().any(|ws| ws.temp && ws.id == workspace) {
            return;
        }
        let ids: Vec<u32> = bar.ids().into_iter().filter(|&id| bar.has_terminal(id) && bar.workspace_id(id) == Some(workspace)).collect();
        if !ids.is_empty() {
            self.ask_to_close(&ids);
        }
        view.request_frame();
    }

    /// New work without a project on a computer, in a folder there or in the
    /// one that was written for last: the "+" of the drawer that has what
    /// stands in none.
    pub(super) fn new_work_without_project(&mut self, view: View, computer: &str, folder: Option<&str>) {
        match folder {
            Some(folder) if computer == self.connection.name() && !self.connection.stale() => self.open_temp(view, folder.to_owned()),
            _ => self.temp_on(view, computer.to_owned()),
        }
    }

    /// A project on its way, by its id: its conversation where it has one,
    /// else why it does not come.
    pub(super) fn open_on_its_way(&mut self, view: View, computer: &str, id: &str) {
        let one = self.projects_of(computer).and_then(|projects| projects.offers.arrives(id));
        let Some((terminal, why)) = one.map(|one| (one.terminal, one.why.clone())) else { return };
        match terminal {
            Some(terminal) if self.show_on(view, computer, terminal) => {}
            _ if !why.is_empty() => self.tell_failure(view, &why),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_earlier_moonship_is_told_to_be_updated_and_no_terminal_is_taken_for_a_temp_project() {
        let update = || "Update Moonship on studio to do this.".to_owned();
        // A Core of before does not know the word: the sentence, no Terminal.
        assert_eq!(opened(Err(crate::projects::UNKNOWN.into()), update), Err("Update Moonship on studio to do this.".into()));
        // What a computer refuses is said in its own words.
        assert_eq!(opened(Err("Choose an existing folder on this computer.".into()), update), Err("Choose an existing folder on this computer.".into()));
        assert_eq!(opened(Ok(r#"{"version":1,"terminal":7,"id":"0123456789abcdef0123456789abcdef"}"#.into()), update), Ok(7));
        // An answer that names no Terminal brings none in front.
        for odd in [r#"{"version":1}"#, r#"{"version":1,"terminal":0}"#, r#"{"version":1,"terminal":"7"}"#, "", "not json"] {
            assert!(opened(Ok(odd.into()), update).is_err(), "{odd}");
        }
    }
}
