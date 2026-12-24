//! What this window is among those of its program: what it says of itself
//! and hears from the others, and how one of a project or of a workspace
//! opens beside the main one and closes again.
mod stub;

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
        let panes = if self.awaits(view) { &[] } else { self.bar.as_ref().map_or(&[][..], Bar::panes) };
        windows::shows(view, self.control.then_some(self.visible), self.connection.name(), panes.iter().map(|pane| pane.id));
    }

    /// Whether what this window opened for is still on its way to it: there
    /// is nothing to show before that.
    pub(super) fn awaits(&self, view: View) -> bool {
        !self.main() && windows::awaits(view)
    }

    /// Does what the others told this window, and takes in which windows
    /// there are. What another is to be given of it goes before that, while
    /// the list has it here yet.
    pub(super) fn tend_windows(&mut self, view: View) {
        let mut seen = false;
        while let Some(word) = windows::word(view) {
            let about_all = matches!(word, Word::Settings | Word::Front | Word::Hush | Word::Give(_) | Word::Connect(_) | Word::Ended(_));
            if !about_all && !std::mem::replace(&mut seen, true) {
                self.see_windows(view);
            }
            // What it asks for went on to another window since.
            if let Some(there) = self.window_asked(view, &word) {
                let _ = windows::tell(there, word);
                windows::bring_forward(there, self.control);
                continue;
            }
            match word {
                Word::Go(route, id) => {
                    self.asked_for(view);
                    self.visit_terminal(view, &route, id);
                }
                Word::Told(computer, notice) => {
                    self.asked_for(view);
                    if !self.machine_blocked() && self.go_to(view, &computer) {
                        self.go_to_notice(view, &notice);
                    }
                }
                Word::Settings => {
                    self.apply(view, windows::settings());
                    self.install_keys(view);
                }
                Word::Front => self.look_after_front(),
                Word::Hush => self.voice_hushed(view),
                Word::Page(number) => {
                    self.take_page(view, number);
                    self.page_told(view, number, pages::told::OPENED);
                }
                Word::Do(press) => press(self, view),
                Word::Connect(computer) => self.connect(view, computer),
                Word::Ended(says) => self.say_ended(view, says),
                Word::Give(to) => self.give(view, to),
                Word::Part { from, part, asked } => self.take_in(view, *part, asked, from == view),
                Word::Say(line) => self.obey(view, &line),
            }
        }
        if !seen {
            self.see_windows(view);
        }
        // The windows that closed go once they have nothing any more.
        if self.main() {
            drop(windows::closed());
        }
    }

    /// Takes in which windows there are.
    pub(super) fn see_windows(&mut self, view: View) {
        if self.bar.as_mut().is_some_and(|bar| bar.tell_windows(windows::held(view, self.connection.name()))) {
            self.regained = true;
            self.show(view);
        }
        self.fleet.tell_windows(view);
        if std::mem::take(&mut self.gave_front) {
            self.go_on_here(view);
        }
    }

    /// Once this window of its own knows its list, what it is for is to come
    /// from the one that has it.
    pub(super) fn ask_for_its_own(&self, view: View) {
        let Some(bar) = self.bar.as_ref().filter(|bar| !self.main() && self.told && bar.projects.ready) else { return };
        let project = match bar.window_holds() {
            Holds::Workspace(id) => bar.projects.find(id).filter(|ws| !ws.temp).map(|ws| ws.root.clone()),
            Holds::Project(_) | Holds::Everything => None,
        };
        windows::ready(view, project);
    }

    /// Gives the window that opened for it what this one has. Where that
    /// closed meanwhile all stays, or is put back where it was.
    fn give(&mut self, view: View, to: View) {
        let Some((route, holds)) = windows::wants(to) else { return };
        // By the way this window has there: the other goes over to the same,
        // or was there first.
        let route = self.route_of(route.name()).unwrap_or(route);
        let part = self.take_part(view, &route, &holds);
        let front = part.was_front();
        match windows::tell(to, Word::Part { from: view, part: Box::new(part), asked: true }) {
            // What was begun here for it wakes that one from here on.
            Ok(()) => {
                self.gave_front |= front;
                view.hand_wakes(to);
            }
            Err(Word::Part { part, .. }) => {
                self.put_part(view, *part, true);
            }
            Err(_) => {}
        }
    }

    /// Takes in what another window had: in front, as it was there, where
    /// this one opened for it, or gave it to one that closed before it had
    /// it.
    fn take_in(&mut self, view: View, part: Part, asked: bool, back: bool) {
        let shown = self.put_part(view, part, asked || back);
        if asked && !shown {
            self.show_own(view);
        }
        self.show(view);
        // The window it is from can be taken down now.
        if let Some(main) = windows::with("", &Holds::Everything).filter(|_| !self.main()) {
            main.waker().wake();
        }
    }

    /// Nothing of what this window holds was in front where it was: it shows
    /// what a press on its row would, the one looked at last of a project.
    fn show_own(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let looked = self.trail.recent(|_| true).map(|spot| spot.terminal).or_else(|| bar.focus());
        let workspace = match bar.window_holds() {
            Holds::Workspace(id) => Some(id.clone()),
            Holds::Project(_) | Holds::Everything => looked.and_then(|id| bar.workspace_id(id)).map(str::to_owned),
        };
        let computer = self.connection.name().to_owned();
        if let Some(id) = workspace.filter(|id| bar.projects.find(id).is_some_and(|ws| bar.workspace_terminal(ws).is_some()) || bar.page_to_resume(id).is_some())
            && !self.resume_page(view, &computer, &id)
        {
            self.resume_workspace(view, &id);
        }
    }

    /// What was in front went to a window of its own: the place before it is
    /// in front again, else the first of the list.
    fn go_on_here(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let Some(spot) = self.trail.recent(|spot| bar.window_with(spot.terminal) == Some(bar.window_holds())) else { return };
        self.look_at(view, spot.terminal);
        if let Some(key) = spot.document {
            self.show_document(view, key);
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
    pub(super) fn asked_for(&mut self, view: View) {
        if self.control {
            self.forwarded += 1;
        }
        self.clear_front(view);
    }

    /// The list of a computer, in front here or not.
    pub(super) fn list_named(&self, computer: &str) -> Option<&Bar> {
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
    pub(super) fn asked_elsewhere(&self, view: View, number: u32) -> Option<(View, Word)> {
        let word = match (self.tidying.told_as(number), self.delivered.get(&number)) {
            (Some((computer, notice)), _) => Word::Told(computer.to_owned(), Box::new(notice.clone())),
            (None, Some(sent)) => Word::Go(sent.route.clone(), sent.terminal),
            (None, None) if !self.connection.remote() => Word::Go(self.connection.clone(), number),
            (None, None) => return None,
        };
        Some((self.window_asked(view, &word)?, word))
    }

    /// The other window that has what a word asks to be shown.
    fn window_asked(&self, view: View, word: &Word) -> Option<View> {
        let (computer, holds) = match word {
            Word::Go(route, id) => (route.name(), self.bar_at(route)?.window_with(*id)?),
            Word::Told(computer, notice) => (computer.as_str(), window_of(self.list_named(computer)?, computer, notice)),
            _ => return None,
        };
        windows::with(computer, holds).filter(|there| *there != view)
    }

    /// Opens a window of its own, for a project or a workspace of the
    /// computer in front here. Its number.
    fn open_own(&mut self, view: View, holds: Holds) -> Result<u32, String> {
        if windows::with(self.connection.name(), &holds).is_some() {
            return Err("it has a window of its own".into());
        }
        let connection = self.connection.clone();
        let writer = connection.stream(false).map_err(|e| e.to_string())?;
        let told = sidebar::Shared::default();
        let mut bar = Bar::new(told.clone()).holding(holds.clone());
        bar.away = connection.remote();
        bar.groups_changed(connection.name(), vec![group(&connection)]);
        let size = self.bar.as_ref().map_or(APP_SIZE, |from| {
            bar.begin_as(from);
            from.opens_at(&holds)
        });
        let mode = if self.control { Mode::Control } else { Mode::Normal };
        let (window, _, waker, _) = open(mode, size, Role::Own, writer, connection.clone(), Some(bar), |_, _, _| Vec::new())?;
        if desktop::browser::available() {
            window.view().browser("bind")?;
        }
        if !self.control {
            // Where it was left, for what it holds: never in a test, which
            // must leave the user's defaults alone.
            if !window.remember_frame(&apart::frame_name(connection.name(), &holds))? {
                window.stand_beside(view);
            }
            window.show();
        }
        let line = connection.line(&waker);
        let number = windows::add(window, line.clone(), holds);
        std::thread::spawn(move || sidebar::follow(&told, &line, false));
        Ok(number)
    }

    /// Closes this window of its own. Nothing it held ends: another window
    /// has it again, as it was here.
    pub(super) fn close_own(&mut self, view: View) {
        self.closed = true;
        // From now on it has the keys no more, also for a program that is
        // told so and for the system, which held them for Moonship alone.
        self.key = false;
        self.hold_keys();
        self.tell_focus(view);
        let part = self.take_all(view);
        // Where one talks for no field of its own that ends with it.
        self.voice.cancel();
        view.release_private_pasteboard();
        for _ in 0..windows::close(view, part) {
            reply(Err("its window closed".into()));
        }
    }

    /// The words of the control channel about windows: which there are, a
    /// line for one of them, and one of its own to open. What goes from one
    /// to another, held back for as long as a file is there, and taken out
    /// and put in again in this one. And a job begun in this one, which has
    /// something to tell it for as long as a file is there.
    pub(super) fn obey_windows(&mut self, view: View, line: &str) {
        let words: Vec<&str> = line.splitn(3, ' ').collect();
        match words.as_slice() {
            ["windows"] => reply_text(&windows::describe()),
            ["window", number, line] => match number.parse().ok().and_then(windows::numbered) {
                Some(there) => {
                    let _ = windows::tell(there, Word::Say((*line).to_owned()));
                }
                None => reply(Err(format!("no window {number}"))),
            },
            ["hold-back", what @ ("give" | "part"), file] => {
                windows::hold_back(*what == "part", PathBuf::from(file));
                reply(Ok(()));
            }
            ["round-trip", kind @ ("project" | "workspace"), of] => {
                let of = (*of).to_owned();
                let route = self.connection.clone();
                let part = self.take_part(view, &route, &if *kind == "project" { Holds::Project(of) } else { Holds::Workspace(of) });
                self.put_part(view, part, true);
                self.show(view);
                reply(Ok(()));
            }
            ["open-window", kind @ ("project" | "workspace"), of] => {
                let of = (*of).to_owned();
                match self.open_own(view, if *kind == "project" { Holds::Project(of) } else { Holds::Workspace(of) }) {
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
