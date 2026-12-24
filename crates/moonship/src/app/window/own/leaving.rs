//! How a window goes: closed by its person, given back to the main one, or
//! by itself as what it is for is not there any more. The programs in it go
//! on, whichever it is.
use super::*;
use crate::app::projects::Workspace;

impl Viewer {
    /// Closes this window. The main one is put out of sight while others are
    /// open, as much is done in it that is done once in the program. With the
    /// last one in sight Moonship quits.
    pub(in crate::app::window) fn close_window(&mut self, view: View) {
        if windows::alone(view) {
            self.handle(view, Event::Close);
        } else if self.main() {
            self.withdraw_quit(view);
            windows::put_away(view, self.control);
        } else {
            self.close_own(view, false);
        }
    }

    /// Whether a quit asked for outside the windows, as from the Dock or by
    /// a computer that is shut down, is for the one a person has before them
    /// to ask about. With nothing to ask this one is to do it at once: the
    /// system waits for that alone.
    pub(in crate::app::window) fn asked_to_quit(&mut self, view: View) -> bool {
        let stake = self.all_at_stake(view);
        let asks = stake.files > 0 || stake.pulls || stake.tasks || !stake.servers.is_empty() || stake.making || stake.leaving.is_some();
        let Some(there) = windows::in_sight().filter(|there| asks && *there != view) else { return false };
        windows::tell(there, Word::Do(Box::new(|there, view| there.handle(view, Event::Close)))).is_ok()
    }

    pub(in crate::app::window) fn show_main(&mut self, _: View) {
        if let Some(main) = windows::with("", &Holds::Everything) {
            windows::bring_forward(main, self.control);
        }
    }

    /// Has the main window show a project or a workspace of a computer,
    /// which has a window of its own, or is in that of its project: that one
    /// keeps the others then.
    pub(in crate::app::window) fn open_in_main(&mut self, view: View, computer: &str, holds: &Holds) {
        let on = computer.to_owned();
        windows::tell_main(Word::Do(Box::new(move |main, view| main.make_room_for(view, &on))));
        if let Some(own) = windows::with(computer, holds) {
            let _ = windows::tell(own, Word::Close { asked: true });
        } else if let Holds::Workspace(id) = holds
            && let Some(shared) = self.list_named(computer).and_then(|bar| windows::with(computer, bar.window_of(id)))
        {
            let id = id.clone();
            let _ = windows::tell(shared, Word::Do(Box::new(move |there, view| there.give_back(view, &id))));
        }
        self.show_main(view);
    }

    /// What is asked for in the main window is on its way there: its
    /// computer comes in front.
    fn make_room_for(&mut self, view: View, computer: &str) {
        self.asked_for(view);
        if self.connection.name() != computer {
            self.go_to(view, computer);
        }
    }

    /// Gives one of the workspaces of this project's window to the main one,
    /// where it is asked for.
    fn give_back(&mut self, view: View, id: &str) {
        let Some(Holds::Project(root)) = self.bar.as_ref().map(|bar| bar.window_holds().clone()) else { return };
        let Some(main) = windows::with("", &Holds::Everything) else { return };
        let (route, holds) = (self.connection.clone(), Holds::Workspace(id.to_owned()));
        let part = self.take_part(view, &route, &holds);
        self.gave_front |= part.was_front();
        windows::take_back(route.name(), &root, id);
        windows::tell_main(Word::Part { from: view, part: Box::new(part), asked: true });
        tell_shown(route.name(), holds);
        view.hand_wakes(main);
    }

    /// The main window shows what it was given by one that has it no more, as
    /// a press on its row would: where something of it was in front there it
    /// is so here already.
    fn show_given(&mut self, view: View, computer: &str, holds: &Holds) {
        let Some(bar) = self.bar.as_ref().filter(|_| self.connection.name() == computer) else { return };
        let its = |ws: &Workspace| match holds {
            Holds::Everything => true,
            Holds::Workspace(id) => ws.id == *id,
            Holds::Project(root) => !ws.temp && ws.root == *root,
        };
        if bar.workspace_in_front().is_some_and(its) {
            return;
        }
        let workspace = match holds {
            Holds::Workspace(id) => bar.projects.find(id),
            Holds::Project(root) => bar.projects.main(root),
            Holds::Everything => None,
        };
        if let Some(id) = workspace.map(|ws| ws.id.clone()) {
            let terminal = bar.row_opens(&id);
            self.list_action(view, Action::Open { computer: computer.to_owned(), workspace: id, terminal });
        }
    }

    /// Closes this window of its own. Nothing it held ends: another window
    /// has it again, as it was here, and in front in the main one where it is
    /// `asked` for there.
    pub(in crate::app::window) fn close_own(&mut self, view: View, asked: bool) {
        self.closed = true;
        // From now on it has the keys no more, also for the system, which
        // held them for Moonship alone. A program that was told it has them
        // hears of it from the window that has its Terminal then.
        self.key = false;
        self.hold_keys();
        let holds = self.bar.as_ref().map(|bar| bar.window_holds().clone());
        let part = self.take_all(view);
        // Where one talks for no field of its own that ends with it.
        self.voice.cancel();
        view.release_private_pasteboard();
        for _ in 0..windows::close(view, part, asked) {
            reply(Err("its window closed".into()));
        }
        if let Some(holds) = holds.filter(|_| asked) {
            tell_shown(self.connection.name(), holds);
        }
    }

    /// Closes this window of its own where what it is for is not there any
    /// more, as it was deleted or removed, here or elsewhere. Whether it did:
    /// it goes along with a project whose folder moved.
    pub(in crate::app::window) fn closes_with_its_own(&mut self, view: View) -> bool {
        if self.main() || !self.told || self.connection.stale() {
            return false;
        }
        let gone = |bar: &&mut Bar| bar.projects.ready && bar.name_held(bar.window_holds()).is_none();
        let Some(bar) = self.bar.as_mut().filter(gone) else { return false };
        if let Some(to) = bar.moved_to(bar.window_holds()).filter(|to| windows::with(self.connection.name(), to).is_none()) {
            bar.go_along(to.clone());
            windows::go_along(view, to);
            self.show(view);
            return false;
        }
        let name = windows::called(view);
        self.close_own(view, false);
        windows::tell_main(Word::Do(Box::new(move |main, view| main.say_gone(view, name))));
        true
    }

    /// Says in the main window that what one of its own was for is gone, and
    /// while that is closed in the one a person has before them as well: that
    /// may be the next to close. With none left in sight the main one is there
    /// again.
    pub(super) fn say_gone(&mut self, view: View, name: Option<String>) {
        let name = name.filter(|name| !name.is_empty()).map_or_else(|| "A workspace".to_owned(), |name| format!("“{}”", upkeep::short(&name)));
        let words = format!("{name} is gone. Its window closed.");
        windows::show_main(self.control);
        if let Some(there) = windows::in_sight().filter(|_| windows::main_away()) {
            let words = words.clone();
            let _ = windows::tell(there, Word::Do(Box::new(move |there, view| there.toast(view, None, words, None))));
        }
        self.toast(view, None, words, None);
    }
}

/// The main window shows what it is given with the word before this one.
fn tell_shown(computer: &str, holds: Holds) {
    let computer = computer.to_owned();
    windows::tell_main(Word::Do(Box::new(move |main, view| main.show_given(view, &computer, &holds))));
}
