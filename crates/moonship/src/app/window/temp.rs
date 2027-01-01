//! Work without a project in the window: the shell that opens in a folder at
//! once, and the menu of a folder that has shells alone, with its end.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::agent_picker::Start;
use crate::app::projects::{self, Workspace};
use crate::app::sidebar::Holds;
use crate::rows::Row;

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
            .ok_or_else(|| "Could not confirm that it opened. Look at the list before trying again.".to_owned()),
    }
}

impl Viewer {
    /// Asks the computer in front for a shell in a folder there, which is no
    /// project by that: "~" for its home folder. It comes in front when that
    /// answers; a refusal is said where a folder that could not be opened is,
    /// and nothing else happens.
    pub(super) fn open_loose(&mut self, view: View, folder: String) {
        self.open_loose_as(view, folder, None);
    }

    /// The same with an agent in it, as `start` says, where one is given.
    pub(super) fn open_loose_as(&mut self, view: View, folder: String, start: Option<Start>) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.open_loose_as(view, folder, start));
        }
        let route = self.connection.clone();
        let (title, argv) = start.map_or_else(|| ("terminal".to_owned(), vec![]), |start| (start.title, start.argv));
        let Some(tx) = self.press_opens(view, title, false) else { return };
        self.opening_chat(argv.first().is_some_and(|word| word.starts_with("chat:")));
        let waker = view.waker();
        let asked = std::thread::Builder::new().name("open-loose".into()).spawn(move || {
            let mut args = vec!["temp", &folder];
            if !argv.is_empty() {
                args.push("--agent");
                args.extend(argv.iter().map(String::as_str));
            }
            let answer = opened(projects::request(&route, &args), || projects::older(&route));
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        if asked.is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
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
    /// it, of the computer in front: a project of it first, then its name and
    /// where it is, and its end.
    pub(super) fn loose_menu(&self, ws: &Workspace) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        menu.caption(&ws.name);
        let here = self.connection.name();
        if let Some(shell) = self.turnable_in(here, &ws.id) {
            self.turn_item(&mut menu, here, shell);
        }
        if bar.projects.ready {
            menu.add("Rename…", Offer::RenameWorkspace(ws.id.clone()));
        }
        self.loose_items(&mut menu, ws);
        menu.rule();
        self.sleep_item(&mut menu, &self.row_agents(self.connection.name(), &crate::rows::Row::Workspace(ws.id.clone())), 1);
        // Its tabs close; the folder and what is in it stay.
        menu.add("Close", Offer::CloseRow(ws.id.clone()));
        let tabs = bar.tabs_in(&ws.id);
        if tabs > 1 {
            menu.key(&format!("{tabs} tabs"));
        }
        menu
    }

    /// Closes all that is open in a row that leaves by itself with the last of
    /// it, together as a tab's Terminals do, after the question a running
    /// program asks for: in a folder without a project, or in a project's own.
    pub(super) fn close_row(&mut self, view: View, workspace: &str) {
        let Some(bar) = &self.bar else { return };
        if !bar.projects.workspaces.iter().any(|ws| (ws.temp || ws.beside()) && ws.id == workspace) {
            return;
        }
        let ids = open_in(bar, workspace);
        let pages: Vec<u32> = bar.browsers.keys().filter(|&key| bar.workspace_id(key) == Some(workspace)).collect();
        if ids.is_empty() {
            self.close_pages(view, &pages);
        } else {
            self.ask_to_close_there(&self.connection.clone(), &ids, pages);
        }
        view.request_frame();
    }

    /// Closes a conversation of a computer that is not in front, or all that is
    /// open in such a row of it: the person stays where they are. A window of
    /// its own that has it closes it as its own.
    pub(super) fn close_there(&mut self, view: View, computer: &str, row: Row) {
        let there = match &row {
            Row::Terminal(id) => self.window_with(computer, *id),
            Row::Workspace(id) => self.window_of(computer, id),
        };
        if let Some(there) = there {
            let offer = match row {
                Row::Terminal(id) => Offer::Close(id),
                Row::Workspace(id) => Offer::CloseRow(id),
            };
            return self.lead(view, there, computer, move |there, view| there.take_offer(view, offer));
        }
        let Some(route) = self.route_of(computer) else { return };
        let Some(bar) = self.fleet.bar(&route) else { return };
        let ids = match row {
            Row::Terminal(id) => bar.has_terminal(id).then_some(id).into_iter().collect(),
            Row::Workspace(id) => open_in(bar, &id),
        };
        if !ids.is_empty() {
            self.ask_to_close_there(&route, &ids, Vec::new());
        }
        view.request_frame();
    }
}

/// The Terminals that are open in a workspace. A Helper is not named: it
/// closes with the one that opened it, where its person does not say that it
/// is to stay.
fn open_in(bar: &Bar, workspace: &str) -> Vec<u32> {
    bar.ids().into_iter().filter(|&id| bar.has_terminal(id) && bar.root(id) == id && bar.workspace_id(id) == Some(workspace)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_earlier_moonship_is_told_to_be_updated_and_no_answer_without_a_terminal_is_taken_for_one() {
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
