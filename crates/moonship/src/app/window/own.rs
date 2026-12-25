//! What this window is among those of its program: what it says of itself
//! and hears from the others, and how one of a project or of a workspace
//! opens beside the main one, closes, and is there again at the next start.
mod leaving;
mod opening;
mod returning;

use super::*;
use crate::app::looked::called;
use crate::app::sidebar::{Action, Group, Holds};
use crate::app::windows::{AtStake, Front, InFront, Word};
use crate::notifications::Read;
use std::collections::HashSet;

/// For so long what is typed goes to the window that got what was in front
/// here, where the desktop did not give that one the keys yet.
const HANDS_ON: Duration = Duration::from_millis(500);

/// What a window has to do with the others.
#[derive(Default)]
pub(super) struct Among {
    /// Those on their way, which the main one opens.
    opening: Vec<opening::Opening>,
    /// The one that was given what was in front here, and when: what is
    /// typed is for that until it has the keys.
    handed: Option<(View, Instant)>,
    /// The other computers there are windows onto, for as long as they are
    /// saved.
    saved: HashSet<String>,
    /// The Terminal that was handed the front of a window that closed, while
    /// nobody was at this one.
    fronts: Option<u32>,
}

impl Viewer {
    /// Whether what is done once in the program is this window's to do.
    pub(super) fn main(&self) -> bool {
        self.role != Role::Own
    }

    /// Says what one sees here: which agents ring, and how, goes by the
    /// window in front. And how this one stands, for the next start, and
    /// what it holds up.
    pub(super) fn tell_sight(&self, view: View) {
        let panes = if self.awaits(view) { &[] } else { self.bar.as_ref().map_or(&[][..], Bar::panes) };
        windows::shows(view, self.control.then_some(self.visible), self.connection.name(), panes.iter().map(|pane| pane.id));
        if let Some(bar) = &self.bar {
            let front = bar.focus().map(|terminal| InFront { terminal, keeper: self.connection.numbered_by(), place: bar.front_place() });
            windows::stands(view, bar.name_held(bar.window_holds()).as_deref(), bar.shape(), front);
        }
        windows::at_stake(view, self.at_stake());
    }

    /// What there is in this window to lose as Moonship quits.
    fn at_stake(&self) -> AtStake {
        let files = self.unsaved_files();
        AtStake {
            files,
            pulls: self.unsent_pulls(),
            tasks: self.unmade_tasks(),
            servers: self.mcp_costs(),
            making: self.starting.underway(),
            leaving: self.still_leaving(),
            waits: files > 0 || self.unsent_pulls_listed() || self.unmade_tasks_listed() || self.unkept_servers_listed() || self.shipping.busy() || self.holds_a_close(),
            asks: self.confirmation.is_some(),
            documents: self.has_documents(),
            pages: self.own_pages().map(|(_, profile)| profile.to_owned()).collect(),
            loose: self.loose(),
        }
    }

    /// And in all of them.
    pub(super) fn all_at_stake(&self, view: View) -> AtStake {
        self.at_stake().and(windows::at_stake_elsewhere(view))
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
        let (mut seen, mut others) = (false, false);
        while let Some(word) = windows::word(view) {
            let about_all = matches!(word, Word::Settings | Word::Front | Word::Hush | Word::Give(_) | Word::Connect(..) | Word::Ended(_));
            if !about_all && !std::mem::replace(&mut seen, true) {
                others |= self.see_windows(view);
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
                    self.go_to_told(view, &computer, &notice);
                }
                Word::Settings => {
                    self.apply(view, windows::settings());
                    self.install_keys(view);
                }
                Word::Front => self.look_after_front(),
                Word::Hush => self.voice_hushed(view),
                Word::Page(number) => {
                    self.take_page(view, number);
                    self.page_event(view, number, pages::told::OPENED);
                }
                Word::Do(press) => press(self, view),
                Word::Connect(computer, from) => self.connect(view, computer, Some(from)),
                Word::Ended(says) => self.say_ended(view, says),
                Word::Give(to) => self.give(view, to),
                Word::Part { from, part, asked } => self.take_in(view, *part, asked, from == view),
                Word::Close { asked } => self.close_own(view, asked),
                Word::Say(line) => self.obey(view, &line),
            }
        }
        if self.closed {
            return;
        }
        if !seen {
            others |= self.see_windows(view);
        }
        if others {
            self.hand_front(view);
        }
        if self.main() {
            // The windows that closed go once they have nothing any more.
            drop(windows::closed());
            self.tend_openings(view);
            self.tend_returning(view);
            self.tend_removed(view);
            windows::keep(view);
        }
    }

    /// Takes in which windows there are: whether others than before.
    pub(super) fn see_windows(&mut self, view: View) -> bool {
        let others = self.bar.as_mut().is_some_and(|bar| bar.tell_windows(windows::held(view, self.connection.name())));
        if others {
            self.regained = true;
            self.show(view);
        }
        self.fleet.tell_windows(view);
        if std::mem::take(&mut self.gave_front) {
            self.go_on_here(view);
        }
        others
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
        let keys = front && windows::comes_in_front(to);
        match windows::tell(to, Word::Part { from: view, part: Box::new(part), asked: true }) {
            // What was begun here for it wakes that one from here on. It
            // shows before anything else does here.
            Ok(()) => {
                self.gave_front |= front;
                self.among.handed = keys.then(|| (to, Instant::now()));
                view.hand_wakes(to);
                to.hear();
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
        let opens = asked && !self.main();
        if opens && !shown {
            self.show_own(view);
        }
        self.show(view);
        if opens {
            windows::show(view, self.control);
        }
        // The window it is from can be taken down now.
        if let Some(main) = windows::with("", &Holds::Everything).filter(|_| !self.main()) {
            main.waker().wake();
        }
    }

    /// Nothing of what this window holds was in front where it was: it shows
    /// what it had in front when Moonship was closed, or what a press on its
    /// row would, the one looked at last of a project.
    fn show_own(&mut self, view: View) {
        let before = windows::had_in_front(view);
        let Some(bar) = &self.bar else { return };
        if let Some(id) = before.and_then(|had| bar.had_in_front(&had, &self.connection.numbered_by())) {
            return self.look_at(view, id);
        }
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
        let Some(id) = looked.filter(|_| std::mem::take(&mut self.regained)) else { return };
        let handed = self.among.fronts.take().filter(|&fronts| fronts == id);
        let left = self.bar.as_mut().and_then(|bar| bar.takes_front(id));
        // Not by asking for it as the front: a program may have asked for
        // another since, that this window has not heard of yet, and that one
        // would never come. It had been handed on before this word goes.
        if let Some(was) = handed.or(left) {
            let _ = self.requests.send((crate::rows::looked_for(id, was), None));
        }
    }

    /// The same while nobody is at this window, as another program is in
    /// front or the one that closed was: until somebody comes, a program that
    /// asks for what that one had in front would be no news to anybody.
    fn hand_front(&mut self, view: View) {
        if self.in_front(view) || self.awaits(view) {
            return;
        }
        if let Some((id, was)) = self.bar.as_mut().and_then(Bar::hands_front) {
            self.among.fronts = Some(id);
            let _ = self.requests.send((crate::rows::front_for(id, was), None));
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

    /// Whether the window in front holds what a notification of a computer
    /// tells of.
    pub(super) fn told_in_front(&self, route: &Connection, front: Option<&Front>, notice: &Read) -> bool {
        front.is_some_and(|front| front.has(route.name(), self.bar_at(route).map(|bar| window_of(bar, route.name(), notice))))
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

    /// The words of the control channel about windows: which there are, a
    /// line for one of them, and one of its own to open, behind the others.
    /// What goes from one to another, held back for as long as a file is
    /// there, and taken out and put in again in this one. And a job begun in
    /// this one, which has something to tell it for as long as a file is
    /// there.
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
                let computer = self.connection.name().to_owned();
                self.ask_for_window(view, &computer, if *kind == "project" { Holds::Project(of) } else { Holds::Workspace(of) }, true, true);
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
