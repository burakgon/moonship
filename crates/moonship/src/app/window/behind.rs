//! New work that starts behind the page it was written on: the page stays and
//! is empty for the next, a line says that the last began, with the way to it,
//! and of one that could not be made a line says so, with the way back to all
//! that was written for it.
use super::{navigation::Standing, starting::To, *};
use crate::app::{icons::Icon, new_work::On, new_workspace::NewWorkspace};

/// The first command the Open of such a line gives: each start has one.
const OPEN: isize = 1 << 23;
/// Of so many the lines may still stand.
const KEPT: usize = 16;
/// Later than this whoever pressed Open has gone on with something else.
const COMES: Duration = Duration::from_secs(10);

struct Begun {
    start: u64,
    command: isize,
    route: Connection,
    /// Its Terminal, once there is one.
    terminal: Option<u32>,
}

#[derive(Default)]
pub(super) struct Behind {
    begun: Vec<Begun>,
    /// Open was pressed on one whose Terminal the list has yet to hear of:
    /// where the window stood then.
    comes: Option<(Connection, u32, Standing, Instant)>,
}

impl Viewer {
    /// The page once more, after its work was started behind it: for the same
    /// project, with who and where as they were chosen on it, and with
    /// nothing written but what was before this. Of several agents that have
    /// one task the line leads to the first.
    pub(super) fn started_behind(&mut self, view: View, starts: &[u64], card: NewWorkspace) {
        let command = self.begins_behind(starts, &card.connection);
        let says = if starts.len() > 1 { format!("{} agents started in the background", starts.len()) } else { "Started in the background".to_owned() };
        self.toast(view, Some(Icon::Check), says, command.map(|command| ("Open", command)));
        let mut aim = card.aim.behind();
        aim.take_at_hand(&self.world(), true);
        let source = card.source.clone().filter(|source| matches!(&aim.on, On::Project(root) if *root == source.root));
        let to = card.work().map_or(To::Usual, |work| To::Work(work.clone()));
        self.compose_over(view, (aim, source, to), true, Some(card.chosen_on_it()));
    }

    /// These begin out of sight: what could not be made of them is said in a
    /// line. The command that leads to the first.
    pub(super) fn begins_behind(&mut self, starts: &[u64], route: &Connection) -> Option<isize> {
        let begun = &mut self.behind.begun;
        begun.drain(..begun.len().saturating_sub(KEPT.saturating_sub(starts.len())));
        let command = |start: u64| OPEN + (start % 1000) as isize;
        begun.extend(starts.iter().map(|&start| Begun { start, command: command(start), route: route.clone(), terminal: None }));
        starts.first().map(|&start| command(start))
    }

    /// Its Terminal is there.
    pub(super) fn made_behind(&mut self, start: u64, terminal: u32) {
        if let Some(one) = self.behind.begun.iter_mut().find(|one| one.start == start) {
            one.terminal = Some(terminal);
        }
    }

    /// It could not be made. The list says why, and may be out of sight.
    pub(super) fn failed_behind(&mut self, view: View, start: u64, name: &str) {
        let Some(command) = self.behind.begun.iter().find(|one| one.start == start).map(|one| one.command) else { return };
        self.withdraw(command);
        self.toast_failed(view, format!("Could not start “{name}”"));
        self.toast_leads("Open", command);
    }

    /// It was put away from the list: nothing leads to it any more.
    pub(super) fn forget_behind(&mut self, start: u64) {
        for one in self.behind.begun.extract_if(.., |one| one.start == start).collect::<Vec<_>>() {
            self.withdraw(one.command);
        }
    }

    /// The Open of such a line: to its Terminal, or while that is made to
    /// where it is waited for, or to the page with what could not be made.
    /// Whether it was one.
    pub(super) fn open_started(&mut self, view: View, command: isize) -> bool {
        let Some(at) = self.behind.begun.iter().position(|one| one.command == command) else { return false };
        let one = self.behind.begun.remove(at);
        self.leave_front(view);
        match one.terminal {
            Some(terminal) => {
                self.behind.comes = Some((one.route, terminal, self.standing(), Instant::now()));
                self.tend_behind(view);
            }
            None => self.open_start(view, one.start),
        }
        view.request_frame();
        true
    }

    pub(super) fn tend_behind(&mut self, view: View) {
        let Some((route, terminal, standing, since)) = self.behind.comes.take() else { return };
        if since.elapsed() > COMES || !self.stands_still(view, standing) {
            return;
        }
        if self.bar_at(&route).is_some_and(|bar| bar.ids().contains(&terminal)) {
            self.visit_terminal(view, &route, terminal);
        } else {
            self.behind.comes = Some((route, terminal, standing, since));
            view.waker().wake_after(Duration::from_millis(100));
        }
    }
}
