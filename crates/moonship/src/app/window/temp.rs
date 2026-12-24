//! Temp projects in the window: the command and the folder it opens in,
//! the "+" of a computer that shows what the modifier makes of it, and a
//! temp project's menu, its keeping and its end.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::projects::{self, Workspace};
use crate::app::sidebar::Holds;

/// How long the modifier is held alone before each "+" shows what a click
/// on it will do: a key pressed with it sooner, as ⌘C, changes nothing.
const HELD: Duration = Duration::from_millis(300);

/// What the window keeps of the modifier of the "+".
#[derive(Default)]
pub(super) struct Temp {
    /// Since when it is held alone, until the sign shows.
    alone: Option<Instant>,
    /// The sign shows, on the Bar in front.
    shown: bool,
}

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
    /// The folder a temp project opens in on the computer in front: where
    /// the Terminal in front works now, a subfolder too; with a chat, a
    /// file, Changes or a page in front, the folder of their workspace;
    /// with nothing in front, where new Terminals start.
    pub(super) fn temp_folder(&self) -> String {
        let start = || {
            let (_, start, _) = self.connection.shell(&self.settings);
            if start.is_empty() { "~".to_owned() } else { start }
        };
        let Some(bar) = &self.bar else { return start() };
        let covered = self.changes.is_some() || self.files.as_deref().is_some_and(|file| !file.terminal_focus) || bar.selection() != bar.focus();
        let terminal = bar.focus().filter(|&id| !covered && self.talks.shows(&self.connection, bar, id) != Some(true));
        let here = terminal.and_then(|id| bar.works_in(id)).map(str::to_owned);
        let of_workspace = || bar.selection().and_then(|id| bar.workspace_of(id)).map(|ws| ws.folder.clone()).filter(|folder| !folder.is_empty());
        here.or_else(of_workspace).unwrap_or_else(start)
    }

    /// New Temp Project: a shell in the folder in front, as a project that
    /// is never saved.
    pub(super) fn new_temp_project(&mut self, view: View) {
        let folder = self.temp_folder();
        self.open_temp(view, folder);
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

    /// A temp project on a computer, from its "+": in the folder in front
    /// here, and in the home of a computer that is not in front.
    pub(super) fn temp_on(&mut self, view: View, computer: String) {
        if computer == self.connection.name() && !self.connection.stale() {
            return self.new_temp_project(view);
        }
        self.go_to_computer(view, computer, computers::Then::Temp);
    }

    /// The menu of a temp project of the computer in front: keeping it
    /// first, then its name and its folder, and its end.
    pub(super) fn temp_menu(&self, ws: &Workspace) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        menu.caption(&ws.name);
        if bar.projects.ready {
            // Where its folder is in a saved project, it becomes a
            // workspace there.
            let project = ws.keep_in.as_ref().and_then(|id| bar.projects.saved().find(|saved| saved.id == *id));
            let keep = match project {
                Some(project) => format!("Keep as Workspace in {}", bar.called(&project.root, &project.project)),
                None => "Keep as Project".to_owned(),
            };
            menu.add(keep, Offer::KeepTemp(ws.id.clone()));
            menu.add("Rename…", Offer::RenameWorkspace(ws.id.clone()));
        }
        if !ws.folder.is_empty() {
            menu.add("Copy Path", Offer::Copy(ws.folder.clone()));
        }
        menu.rule();
        self.window_items(&mut menu, self.connection.name(), Holds::Workspace(ws.id.clone()));
        if !ws.folder.is_empty() {
            self.editor_items(&mut menu, Self::folder_target(&ws.folder));
        }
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

    /// Its menu under the "⋯" of its row.
    pub(super) fn temp_more(&mut self, view: View, workspace: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.temp && ws.id == workspace) else { return };
        let (menu, under) = (self.temp_menu(ws), bar.temp_more(workspace));
        self.offer_at(view, menu, under);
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

    /// The modifier of the "+" held alone for a moment makes each "+" say
    /// what a click on it will do. Another key, a press anywhere else, its
    /// release or the window left puts the "+" back at once.
    pub(super) fn temp_sees(&mut self, view: View, event: &Event) {
        let all = modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT;
        let off = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Modifiers) => {
                let alone = key.modifiers & all == Bar::temp_modifier();
                if alone && self.temp.alone.is_none() && !self.temp.shown {
                    self.temp.alone = Some(Instant::now());
                    view.waker().wake_after(HELD + Duration::from_millis(1));
                }
                !alone
            }
            Event::Key(key) => key.kind == Some(KeyKind::Down),
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down => !self.bar.as_ref().is_some_and(|bar| bar.temp_press(mouse.x, mouse.y, true).is_some()),
            Event::Focus(false) | Event::Visible(false) | Event::Close => true,
            _ => false,
        };
        if off {
            self.temp = Temp::default();
        } else if self.temp.alone.is_some_and(|since| since.elapsed() >= HELD) {
            self.temp = Temp { alone: None, shown: true };
        }
        let folder = self.temp.shown.then(|| self.temp_folder());
        let Some(bar) = &mut self.bar else { return };
        if bar.show_temp_sign(folder) {
            // The "+" under the pointer says the other thing now.
            if let Some(tip) = bar.start_tip() {
                view.tool_tip(Some(&tip));
            }
            view.request_frame();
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
