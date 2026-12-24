//! What is offered of windows: a workspace or a project in one of its own
//! or back in the main one, this window closed, the main one brought
//! forward. The menus of the list, the menu bar and Search go by one rule:
//! a row is there while it does something. So who has one window meets
//! "Open in New Window" and nothing more.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::projects::Workspace;
use crate::app::sidebar::Holds;

/// Which of both is offered for a workspace or a project: a window of its
/// own, and the main one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Ways {
    own: bool,
    main: bool,
}

/// What a window of its own holds for a workspace: its project where it is
/// that one's own folder.
fn held_for(ws: &Workspace) -> Holds {
    if ws.temp || !ws.main() { Holds::Workspace(ws.id.clone()) } else { Holds::Project(ws.root.clone()) }
}

/// What a window's place on the screen is kept under: one of its own by its
/// computer and by what it holds, in letters and digits.
pub(super) fn frame_name(computer: &str, holds: &Holds) -> String {
    let (kind, of) = match holds {
        Holds::Everything => return "Moonship".into(),
        Holds::Project(root) => ("project", root),
        Holds::Workspace(id) => ("workspace", id),
    };
    let digest = crate::sys::sha256([computer, kind, of].join("\0").as_bytes());
    digest[..16].iter().fold(String::from("Own"), |name, byte| name + &format!("{byte:02x}"))
}

impl Viewer {
    fn ways(&self, computer: &str, holds: &Holds) -> Ways {
        let here = computer == self.connection.name();
        let bar = if here { self.bar.as_ref().filter(|_| !self.connection.stale()) } else { self.fleet.ready_bars().find(|(name, _)| *name == computer).map(|(_, bar)| bar) };
        let Some(bar) = bar.filter(|_| windows::offered()) else { return Ways::default() };
        let there = match holds {
            Holds::Everything => return Ways::default(),
            Holds::Workspace(id) => bar.window_of(id),
            Holds::Project(root) => bar.window_of_project(root),
        };
        Ways { own: there != holds, main: *there != Holds::Everything }
    }

    /// What the menu bar and Search offer a window for: the workspace in
    /// front, and the project where that is its own folder, or where new
    /// work is written for it.
    fn in_front_apart(&self) -> Option<Holds> {
        let bar = self.bar.as_ref()?;
        if let Holds::Workspace(id) = bar.window_holds() {
            return Some(Holds::Workspace(id.clone()));
        }
        match bar.workspace_in_front() {
            Some(ws) if !ws.temp && self.starting.writing() => Some(Holds::Project(ws.root.clone())),
            Some(ws) => Some(held_for(ws)),
            None => Some(bar.window_holds().clone()).filter(|holds| *holds != Holds::Everything),
        }
    }

    /// The first of a menu's rows that say where something opens: in a
    /// window of its own, or in the main one, or either where it is in its
    /// project's.
    pub(super) fn window_items(&self, menu: &mut Menu, computer: &str, holds: Holds) {
        let ways = self.ways(computer, &holds);
        if ways.own {
            menu.add("Open in New Window", Offer::Window(computer.to_owned(), holds.clone(), false));
        }
        if ways.main {
            menu.add("Open in Main Window", Offer::Window(computer.to_owned(), holds, true));
        }
    }

    /// The same for a row of a computer that is not in front, whose own
    /// menu is known once it is.
    pub(super) fn far_window_items(&self, menu: &mut Menu, computer: &str, workspace: &str) {
        let bar = self.fleet.ready_bars().find(|(name, _)| *name == computer).map(|(_, bar)| bar);
        if let Some(ws) = bar.and_then(|bar| bar.projects.find(workspace)) {
            self.window_items(menu, computer, held_for(ws));
        }
    }

    /// Opens it in a window of its own or in the main one, where that is
    /// still to do by the time it is chosen.
    pub(super) fn open_apart(&mut self, view: View, computer: &str, holds: Holds, main: bool) {
        match self.ways(computer, &holds) {
            Ways { main: true, .. } if main => self.open_in_main(view, computer, &holds),
            Ways { own: true, .. } if !main => self.open_window(view, computer, holds),
            _ => {}
        }
    }

    pub(super) fn window_command(&mut self, view: View, command: Command) {
        match command {
            Command::CloseWindow if windows::several() => self.close_window(view),
            Command::MainWindow if windows::several() => self.show_main(view),
            Command::OpenInNewWindow | Command::OpenInMainWindow => match self.in_front_apart() {
                Some(holds) => {
                    let computer = self.connection.name().to_owned();
                    self.open_apart(view, &computer, holds, command == Command::OpenInMainWindow);
                }
                None => self.does_not_fit(view, command),
            },
            _ => {}
        }
    }

    /// Moonship was opened while it runs, as by a press on its icon in the
    /// Dock: the system brings what is open forward, and the main window
    /// opens again where it was closed.
    pub(super) fn reopened(&mut self, view: View) {
        if windows::main_away() {
            self.show_main(view);
        }
    }

    /// Close Tab where none is open: a window of its own closes, as there is
    /// nothing else it could mean. The main one never does, nor the last one
    /// in sight, as Moonship quits with that.
    pub(super) fn close_empty(&mut self, view: View) {
        if !self.main() && !windows::alone(view) && self.bar.as_ref().is_some_and(Bar::nothing) {
            self.close_window(view);
        }
    }

    /// Those of the four commands that would do nothing now: neither the
    /// menu bar nor Search has them.
    pub(super) fn windows_unfit(&self) -> Vec<Command> {
        let ways = self.in_front_apart().map(|holds| self.ways(self.connection.name(), &holds)).unwrap_or_default();
        let several = windows::offered() && windows::several();
        let fit = |command: &Command| match command {
            Command::OpenInNewWindow => ways.own,
            Command::OpenInMainWindow => ways.main,
            // The main one is there already.
            Command::MainWindow => several && !self.main(),
            _ => several,
        };
        Command::WINDOWS.into_iter().filter(|command| !fit(command)).collect()
    }

    /// The menu bar has the rows that do something now.
    pub(super) fn show_window_rows(&mut self, view: View) {
        let unfit = self.windows_unfit();
        if self.windows_unfit.as_ref() == Some(&unfit) {
            return;
        }
        for command in Command::WINDOWS {
            let _ = view.hide_item(command as isize, unfit.contains(&command));
        }
        self.windows_unfit = Some(unfit);
    }
}
