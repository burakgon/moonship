//! The menus of the list's rows: a project's heading and a workspace's row.
//! Each has its rows in one order: what the row does itself; what holds of
//! it (pinned, done, snoozed, muted, archived); where else it opens; its
//! settings; and last what takes it away. What only a project has is only in the
//! project's menu, and no row is listed that can never be chosen.
use super::menu::{Menu, Offer, REVEAL};
use super::*;
use crate::app::projects::{Projects, Workspace};
use crate::app::sidebar::{Action, Heading, Holds};
use crate::rows::Row;

impl Viewer {
    /// The menu of a project's heading: the project's, through its own
    /// workspace where the computer in front has it. One whose own folder
    /// is not in the list, and one of another computer, have what can be
    /// done without it, in the same order.
    pub(super) fn heading_menu(&self, heading: &Heading) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        let Heading { computer, root, name, own } = heading;
        let here = computer == self.connection.name();
        if here {
            let main = bar.projects.workspaces.iter().find(|ws| ws.main() && ws.root == *root);
            let own = || bar.projects.find(own.as_deref()?).filter(|ws| !ws.temp);
            if let Some(ws) = main.or_else(own) {
                return self.heading_project_menu(ws, computer);
            }
        }
        menu.caption(name);
        if let Some(own) = own {
            menu.add("Open", Offer::List(Action::Open { computer: computer.clone(), workspace: own.clone(), terminal: None }));
        }
        let projects = self.projects_of(computer);
        let ready = projects.is_some_and(|projects| projects.ready);
        if ready {
            menu.add("New Work…", Offer::List(Action::Add { computer: computer.clone(), project: root.clone() }));
        }
        self.add_repository_item(&mut menu, computer, root);
        menu.rule();
        self.standing_items(&mut menu, projects, computer, root);
        menu.rule();
        self.window_items(&mut menu, computer, Holds::Project(root.clone()));
        // Its folder is still where its workspaces came from.
        if let Some(first) = projects.filter(|_| here).and_then(|projects| projects.main(root)) {
            self.where_items(&mut menu, root);
            menu.rule();
            self.settings_items(&mut menu, first, computer);
        }
        menu
    }

    /// What holds of a project and where it stands among all there are.
    /// The list of a window of its own has that one alone, and can fold it.
    fn standing_items(&self, menu: &mut Menu, projects: Option<&Projects>, computer: &str, root: &str) {
        let whole = self.bar.as_ref().is_some_and(Bar::whole);
        if let Some(projects) = projects {
            self.flag_items(menu, projects, computer, root, whole);
        }
        self.fold_item(menu, computer, root);
    }

    /// Fold Project, or Show Project where it is folded, where the heading
    /// has something under it to fold: only a project's menu has it.
    fn fold_item(&self, menu: &mut Menu, computer: &str, root: &str) {
        let Some(open) = self.bar.as_ref().and_then(|bar| bar.drawer_open(computer, root)) else { return };
        menu.add(if open { "Fold Project" } else { "Show Project" }, Offer::List(Action::Fold { computer: computer.to_owned(), project: root.to_owned() }));
    }

    /// A project's menu: its own workspace's jobs, what holds of the
    /// project, where it stands, where it opens, its settings, and Remove
    /// last.
    pub(super) fn heading_project_menu(&self, ws: &Workspace, computer: &str) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        menu.caption(&bar.called(&ws.root, &ws.project));
        menu.add("New Tab", Offer::Shell(ws.id.clone()));
        if bar.projects.ready {
            menu.add("New Workspace from Here…", Offer::From(ws.id.clone()));
        }
        self.add_repository_item(&mut menu, computer, &ws.root);
        menu.rule();
        self.standing_items(&mut menu, Some(&bar.projects), computer, &ws.root);
        menu.rule();
        self.window_items(&mut menu, computer, Holds::Project(ws.root.clone()));
        self.where_items(&mut menu, &ws.folder);
        menu.rule();
        self.settings_items(&mut menu, ws, computer);
        self.remove_item(&mut menu, ws);
        menu
    }

    /// Pinned first and archived out of the list, where its computer keeps
    /// them and the list is the `whole` one, as the project's page has them;
    /// and between them whether its agents sleep.
    fn flag_items(&self, menu: &mut Menu, projects: &Projects, computer: &str, root: &str, whole: bool) {
        let (pinned, archived) = (projects.pinned(root), projects.archived(root));
        let kept = projects.ready && whole;
        if kept {
            menu.add(if pinned { "Unpin" } else { "Pin to Top" }, Offer::ProjectFlag(computer.to_owned(), root.to_owned(), "pinned", !pinned));
        }
        let agents = self.bar.as_ref().map(|bar| bar.project_agents(computer, root)).unwrap_or_default();
        self.sleep_item(menu, &agents.into_iter().map(|id| (computer.to_owned(), id)).collect::<Vec<_>>(), 1);
        if kept {
            menu.add(if archived { "Restore" } else { "Archive" }, Offer::ProjectFlag(computer.to_owned(), root.to_owned(), "archived", !archived));
        }
    }

    /// What is set for the project of a workspace: where its pages open,
    /// its own page, and its workspaces cleaned up.
    fn settings_items(&self, menu: &mut Menu, ws: &Workspace, computer: &str) {
        self.project_browser_item(menu, computer, &ws.root);
        if self.bar.as_ref().is_some_and(|bar| bar.projects.ready) {
            menu.add("Project Settings…", Offer::ProjectPage(ws.id.clone()));
            if ws.has_git() {
                menu.add("Clean Up Workspaces…", Offer::CleanUp(ws.id.clone()));
            }
        }
    }

    /// A workspace's row: its jobs, what holds of it, where it opens, and
    /// Delete last. Its name is the row's.
    pub(super) fn workspace_menu(&self, ws: &Workspace, computer: &str) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        menu.caption(&bar.work_name(&ws.id).unwrap_or_else(|| ws.name.clone()));
        menu.add("New Tab", Offer::Shell(ws.id.clone()));
        if bar.projects.ready {
            menu.add("New Workspace from Here…", Offer::From(ws.id.clone()));
            self.join_repository_item(&mut menu, ws);
            if bar.projects.tasks {
                menu.add("Rename…", Offer::RenameWorkspace(ws.id.clone()));
                self.anew_item(&mut menu, computer, &Row::Workspace(ws.id.clone()));
            }
        }
        // A workspace's row pins its Terminals.
        let open: Vec<_> = ws.terminals.iter().copied().filter(|&id| bar.has_terminal(id)).collect();
        let pinned: Vec<_> = open.iter().copied().filter(|&id| bar.pinned(id)).collect();
        let pin = if !pinned.is_empty() {
            Some(("Unpin", Offer::Pin(pinned, false)))
        } else {
            open.first().map(|&first| ("Pin to Top", Offer::Pin(vec![first], true)))
        };
        self.tidy_items(&mut menu, computer, crate::rows::Row::Workspace(ws.id.clone()), pin);
        menu.rule();
        self.window_items(&mut menu, computer, Holds::Workspace(ws.id.clone()));
        self.where_items(&mut menu, ws.whole());
        self.remove_item(&mut menu, ws);
        menu
    }

    /// Where a folder opens: shown where this computer shows files, and in
    /// the editors.
    fn where_items(&self, menu: &mut Menu, folder: &str) {
        if folder.is_empty() {
            return;
        }
        if !self.connection.remote() {
            menu.add(REVEAL, Offer::Reveal(folder.to_owned()));
        }
        self.editor_items(menu, Self::folder_target(folder));
    }

    /// What the row of a computer that is not in front offers as one of the
    /// computer in front does: grey while that one does not answer.
    pub(super) fn far_item(&self, menu: &mut Menu, computer: &str, title: &str, offer: Offer) {
        menu.add(title, offer);
        if !self.answers(computer) {
            menu.key("Not connected");
            menu.off();
        }
    }

    /// A workspace of such a computer, as that told it, but for a project's own
    /// folder.
    fn far_workspace(&self, computer: &str, workspace: &str) -> Option<(&Bar, &Workspace)> {
        let bar = self.list_named(computer).filter(|bar| bar.projects.ready)?;
        Some((bar, bar.projects.find(workspace).filter(|ws| !ws.main())?))
    }

    pub(super) fn far_rename_item(&self, menu: &mut Menu, computer: &str, workspace: &str) {
        if self.far_workspace(computer, workspace).is_some_and(|(bar, ws)| ws.temp || bar.projects.tasks) {
            self.far_item(menu, computer, "Rename…", Offer::RenameThere(computer.to_owned(), Row::Workspace(workspace.to_owned())));
        }
    }

    /// What takes it away there. What deletes asks on that computer.
    pub(super) fn far_remove_item(&self, menu: &mut Menu, computer: &str, workspace: &str) {
        let Some((bar, ws)) = self.far_workspace(computer, workspace) else { return };
        menu.rule();
        if ws.temp || ws.beside() {
            let tabs = bar.tabs_in(&ws.id);
            self.far_item(menu, computer, "Close", Offer::CloseThere(computer.to_owned(), Row::Workspace(ws.id.clone())));
            if tabs > 1 && self.answers(computer) {
                menu.key(&format!("{tabs} tabs"));
            }
        } else if ws.deletable {
            self.far_item(menu, computer, "Delete…", Offer::DeleteThere(computer.to_owned(), ws.id.clone()));
            menu.danger();
        }
    }

    /// What takes it away, as its page says it: a workspace is deleted, a
    /// project leaves Moonship. Only what deletes is red. A conversation in the
    /// project's own folder is closed, as from its tab and as every other one
    /// there: nothing of it is deleted, and its row goes with it.
    fn remove_item(&self, menu: &mut Menu, ws: &Workspace) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.projects.ready) else { return };
        menu.rule();
        if ws.beside() {
            let tabs = bar.tabs_in(&ws.id);
            menu.add("Close", Offer::CloseRow(ws.id.clone()));
            if tabs > 1 {
                menu.key(&format!("{tabs} tabs"));
            }
            return;
        }
        let remove = match (ws.deletable, ws.main()) {
            (true, _) => "Delete…",
            (false, true) => "Remove from Moonship…",
            (false, false) => "Remove from List…",
        };
        menu.add(remove, Offer::Delete(ws.id.clone()));
        if ws.deletable {
            menu.danger();
        }
    }
}
