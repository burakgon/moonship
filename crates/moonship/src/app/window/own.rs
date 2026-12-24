//! What this window is among those of its program: what it says of itself
//! and hears from the others, and how one of a project or of a workspace
//! opens beside the main one and closes again.
use super::*;
use crate::app::sidebar::{Action, Group, Holds};
use crate::app::windows::{Front, Word};
use crate::notifications::Read;

impl Viewer {
    /// Whether what is done once in the program is this window's to do.
    pub(super) fn main(&self) -> bool {
        self.role != Role::Own
    }

    /// Says what one sees here: which agents ring, and how, goes by the
    /// window in front.
    pub(super) fn tell_sight(&self, view: View) {
        let panes = self.bar.iter().flat_map(|bar| bar.panes()).map(|pane| pane.id);
        windows::shows(view, self.control.then_some(self.visible), self.connection.name(), panes);
    }

    /// Takes in which windows there are, lets go of those that closed, and
    /// does what the others told this one.
    pub(super) fn tend_windows(&mut self, view: View) {
        if self.bar.as_mut().is_some_and(|bar| bar.tell_windows(windows::held(self.connection.name()))) {
            self.regained = true;
            self.show(view);
        }
        self.fleet.tell_windows();
        if self.main() {
            self.let_go_of_closed(view);
        }
        for word in windows::words(view) {
            match word {
                Word::Go(id) => {
                    self.asked_for(view);
                    self.visit_terminal(view, &self.connection.clone(), id);
                }
                Word::Told(notice) => {
                    self.asked_for(view);
                    self.go_to_notice(view, &notice);
                }
                Word::Settings => {
                    self.apply(view, windows::settings());
                    self.install_keys(view);
                }
                Word::Front => self.look_after_front(),
                Word::Say(line) => self.obey(view, &line),
            }
        }
    }

    /// The Core has one Terminal in front, for all windows. A window that
    /// closed left it on one that shows nowhere now: from here on it is what
    /// one looks at in this window.
    pub(super) fn take_front(&mut self, looked: Option<u32>) {
        if let Some(id) = looked
            && std::mem::take(&mut self.regained)
            && self.bar.as_mut().is_some_and(|bar| bar.takes_front(id))
        {
            let _ = self.requests.send((Request::Focus { id }, None));
        }
    }

    /// Another window was asked for what this one has: it makes room for
    /// that, as it comes forward.
    fn asked_for(&mut self, view: View) {
        if self.control {
            self.forwarded += 1;
        }
        self.clear_front(view);
    }

    /// Lets go of the windows that closed. What was begun in one and still
    /// goes on wakes the window that has its workspace now.
    fn let_go_of_closed(&mut self, view: View) {
        for (window, computer, held) in windows::closed() {
            let now = match &held {
                Holds::Workspace(id) => self.list_named(&computer).map_or(&Holds::Everything, |bar| bar.window_of(id)),
                Holds::Project(_) | Holds::Everything => &Holds::Everything,
            };
            window.view().hand_wakes(windows::with(&computer, now).unwrap_or(view));
        }
    }

    /// The list of a computer, in front here or not.
    fn list_named(&self, computer: &str) -> Option<&Bar> {
        if self.connection.name() == computer {
            return self.bar.as_ref();
        }
        self.fleet.every_bar().find(|(name, ..)| *name == computer).map(|(_, _, bar, _)| bar)
    }

    /// A window came to the front: the main one asks the system again for
    /// what may be another now.
    pub(super) fn look_after_front(&mut self) {
        if !self.main() {
            return windows::tell_main(Word::Front);
        }
        self.notifications.refresh();
        if let Some(updater) = &self.updater {
            updater.inspect();
        }
    }

    /// Those of a computer's Terminals that the window in front does not
    /// hold: all of them while none is in front.
    pub(super) fn not_in_front(&self, route: &Connection, ids: &[u32]) -> Vec<u32> {
        let (front, bar) = (windows::front(), self.bar_at(route));
        let there = |id: u32| front.as_ref().is_some_and(|front| front.has(route.name(), bar.and_then(|bar| bar.window_with(id))));
        ids.iter().copied().filter(|&id| !there(id)).collect()
    }

    /// Whether the window in front holds what a notification of the computer
    /// in front here tells of.
    pub(super) fn told_in_front(&self, front: Option<&Front>, notice: &Read) -> bool {
        let computer = self.connection.name();
        front.is_some_and(|front| front.has(computer, self.bar.as_ref().map(|bar| window_of(bar, computer, notice))))
    }

    /// The window of its own that has what a press on the system's
    /// notification of this number asks for, and what that one is told.
    pub(super) fn asked_elsewhere(&self, number: u32) -> Option<(View, Word)> {
        let (computer, holds, word) = if let Some((computer, notice)) = self.tidying.told_as(number) {
            (computer, window_of(self.list_named(computer)?, computer, notice), Word::Told(Box::new(notice.clone())))
        } else {
            let (route, id) = match self.delivered.get(&number) {
                Some(sent) => (&sent.route, sent.terminal),
                None if !self.connection.remote() => (&self.connection, number),
                None => return None,
            };
            (route.name(), self.bar_at(route)?.window_with(id)?, Word::Go(id))
        };
        let there = windows::with(computer, holds).filter(|_| *holds != Holds::Everything)?;
        Some((there, word))
    }

    /// Opens a window of its own, for a project or a workspace of the
    /// computer in front here. Its number.
    fn open_own(&mut self, holds: Holds) -> Result<u32, String> {
        if windows::held(self.connection.name()).contains(&holds) {
            return Err("it has a window of its own".into());
        }
        let connection = Connection::new(self.connection.host().cloned(), false);
        let writer = connection.stream(false).map_err(|e| e.to_string())?;
        let told = sidebar::Shared::default();
        let mut bar = Bar::new(told.clone()).holding(holds.clone());
        bar.away = connection.remote();
        bar.groups_changed(connection.name(), vec![group(&connection)]);
        let mode = if self.control { Mode::Control } else { Mode::Normal };
        let (window, _, waker, _) = open(mode, APP_SIZE, Role::Own, writer, connection.clone(), Some(bar), |_, _, _| Vec::new())?;
        if !self.control {
            window.show();
        }
        let number = windows::add(window, connection.name(), holds);
        std::thread::spawn(move || sidebar::follow(&told, &waker, &connection, false));
        Ok(number)
    }

    /// Closes this window of its own. Nothing it held ends: the windows that
    /// stay have it again. What was written in it and not sent is kept, as
    /// at the end of the App.
    pub(super) fn close_own(&mut self, view: View) {
        self.end_closings(view);
        crate::app::line_notes::flush_waiting();
        self.keep_shipping_words();
        // From now on it has the keys no more, also for a program that is
        // told so and for the system, which held them for Moonship alone.
        self.key = false;
        self.hold_keys();
        self.tell_focus(view);
        self.connection.retire();
        view.release_private_pasteboard();
        windows::close(view);
    }

    /// The words of the control channel about windows: which there are, a
    /// line for one of them, and one of its own to open. And a job begun in
    /// this one, which has something to tell it for as long as a file is
    /// there.
    pub(super) fn obey_windows(&mut self, view: View, line: &str) {
        let words: Vec<&str> = line.splitn(3, ' ').collect();
        match words.as_slice() {
            ["windows"] => reply_text(&windows::describe()),
            ["window", number, line] => match number.parse().ok().and_then(windows::numbered) {
                Some(there) => windows::tell(there, Word::Say((*line).to_owned())),
                None => reply(Err(format!("no window {number}"))),
            },
            ["open-window", kind @ ("project" | "workspace"), of] => {
                let of = (*of).to_owned();
                match self.open_own(if *kind == "project" { Holds::Project(of) } else { Holds::Workspace(of) }) {
                    Ok(number) => reply_text(&number.to_string()),
                    Err(reason) => reply(Err(reason)),
                }
            }
            ["job", path] => {
                let (path, waker) = (PathBuf::from(path), view.waker());
                std::thread::spawn(move || {
                    while !path.exists() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    while path.exists() {
                        waker.wake();
                        std::thread::sleep(Duration::from_millis(10));
                    }
                });
                reply(Ok(()));
            }
            _ => reply(Err(format!("unknown control: {line}"))),
        }
    }
}

/// The heading of the one computer a window of its own shows, whose rows
/// are its list's to fill in.
pub(super) fn group(connection: &Connection) -> Group {
    let status = if connection.remote() { "online" } else { "local" };
    Group { name: connection.name().to_owned(), status: status.to_owned(), ..Group::local() }
}

/// The window that has what a notification of a computer tells of: its
/// Terminal while that is open, else its workspace.
fn window_of<'a>(bar: &'a Bar, computer: &str, notice: &Read) -> &'a Holds {
    let (computer, terminal) = (computer.to_owned(), notice.terminal);
    bar.leads_to(&match bar.has_terminal(terminal) {
        true => Action::Agent { computer, terminal },
        false => Action::Open { computer, workspace: notice.workspace.clone(), terminal: None },
    })
}
