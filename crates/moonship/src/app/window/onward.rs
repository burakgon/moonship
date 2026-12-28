//! On to the next conversation once the person is done with the one in front:
//! they marked it Done or snoozed it, or sent a message with the word to go
//! on. First to one that waits for them, on any computer, else to the next
//! below in the list, as they chose.
use super::navigation::Standing;
use super::*;
use crate::rows::Row;

/// Where a window goes on to, and from where: only while that is still what
/// the person has in front, and they began nothing in it since.
#[derive(Clone)]
pub(super) struct Onward {
    to: (Connection, u32),
    from: (Connection, Standing),
    since: Instant,
}

impl Onward {
    /// The same way, asked for only now.
    pub(super) fn asked_now(self) -> Onward {
        Onward { since: Instant::now(), ..self }
    }
}

/// How long after the window went on by itself the key that puts a row away
/// is still the one that made it go: a person who means the next one as well
/// presses it that far apart.
const TWICE: Duration = Duration::from_millis(500);
/// How long what is pressed then is still for what was there before.
const BEFORE: Duration = crate::app::talk::CLICK;

/// What the window knows of its person as it goes on by itself.
#[derive(Default)]
pub(super) struct Steps {
    /// When they last began something here that is no matter of the list.
    began: Option<Instant>,
    /// When it last went on.
    went: Option<Instant>,
    /// Where it last went on to from a row put away, and when.
    led: Option<(Instant, Connection, u32)>,
}

impl Steps {
    fn began_since(&self, asked: Instant) -> bool {
        self.began.is_some_and(|at| at > asked)
    }

    fn went_within(&self, time: Duration, now: Instant) -> bool {
        self.went.is_some_and(|at| now.saturating_duration_since(at) < time)
    }

    /// Whether what is in front came there by a row put away, only just now.
    fn led_here(&self, front: (&Connection, Option<u32>), now: Instant) -> bool {
        self.led.as_ref().is_some_and(|(at, route, id)| now.saturating_duration_since(*at) < TWICE && route.same(front.0) && Some(*id) == front.1)
    }
}

/// A way on that waits until the computers did what was asked first.
pub(super) struct Awaited {
    pub done: mpsc::Receiver<Result<(), String>>,
    pub next: Onward,
    /// The command of the Undo that leads back to where this was gone from.
    pub undo: Option<isize>,
}

impl Viewer {
    /// The conversation to go on to from the one in front: the one that waits
    /// first for the person, or with `below`, where none does, the next in the
    /// list. None that goes out of the list with the rows `leaving`, that they
    /// put away before, or that another window has. This is asked before
    /// anything leaves: nobody knows afterwards what stood below.
    pub(super) fn onward(&self, leaving: &[(String, Row)], below: bool) -> Option<Onward> {
        let bar = self.bar.as_ref()?;
        let front = bar.selection().map(|id| bar.root(id));
        let waits = self.waits_among(|route, bar, id| {
            let here = route.same(&self.connection) && Some(bar.root(id)) == front;
            !here && bar.worth_going_to(id) && !bar.goes_with(id, route.name(), leaving) && self.window_with(route.name(), id).is_none()
        });
        let next = || {
            let (computer, id) = bar.next_in_list(leaving).filter(|_| below)?;
            Some((self.route_of(&computer)?, id))
        };
        Some(Onward { to: waits.or_else(next)?, from: (self.connection.clone(), self.standing()), since: Instant::now() })
    }

    /// Notes what the person begins here that is no matter of the list: words
    /// or a key for what is in front, a press on it, another command. Nothing
    /// takes them away from there then, however late a computer says that what
    /// they were done with is put away.
    pub(super) fn note_begun(&mut self, event: &Event) {
        let begins = match event {
            Event::Key(key) => key.kind == Some(KeyKind::Down),
            Event::Text(text) | Event::Paste(text) | Event::Marked { text, .. } => !text.is_empty(),
            Event::Picture(_) | Event::Files(_) | Event::Drop { .. } => true,
            Event::Mouse(mouse) => mouse.kind == MouseKind::Down && self.bar.as_ref().is_none_or(|bar| !bar.owns(mouse.x)),
            Event::Command(number) => !Command::numbered(*number).is_some_and(super::tidying::puts_away),
            _ => false,
        };
        if begins {
            self.tidying.steps.began = Some(Instant::now());
        }
    }

    /// Goes there, unless the person went elsewhere meanwhile, is on their way,
    /// or began something where they are: then nothing moves. Gives the way
    /// back.
    pub(super) fn go_onward(&mut self, view: View, next: Onward) -> Option<Onward> {
        let (route, standing) = next.from;
        if self.tidying.steps.began_since(next.since) || !self.connection.same(&route) || !self.stands_still(view, standing) {
            return None;
        }
        let back = self.bar.as_ref().and_then(Bar::selection)?;
        let (to, id) = next.to;
        self.visit_terminal(view, &to, id);
        let since = Instant::now();
        self.tidying.steps.went = Some(since);
        self.talks.led_to(&to, id, since);
        view.request_frame();
        Some(Onward { to: (route, back), from: (self.connection.clone(), self.standing()), since })
    }

    /// Whether what puts `rows` away is pressed twice: before the one in front
    /// is, or as the next one has only just come in its place, which is then
    /// the one in front.
    pub(super) fn put_away_twice(&self, rows: &[(String, Row)]) -> bool {
        let Some(bar) = &self.bar else { return false };
        let waits = self.tidying.onward.as_ref().is_some_and(|awaited| awaited.undo.is_some());
        (waits || self.tidying.steps.led_here((&self.connection, bar.selection()), Instant::now())) && bar.row_in_front().is_some_and(|front| rows.contains(&front))
    }

    /// Whether keys for the Terminal in front are still meant for what was
    /// there before it: the window went on to it by itself a moment ago, and
    /// its agent asks what one key answers.
    pub(super) fn meant_before(&self) -> bool {
        self.tidying.steps.went_within(BEFORE, Instant::now())
            && self.bar.as_ref().is_some_and(|bar| bar.focus().is_some_and(|id| bar.state(id) == crate::app::sidebar::State::Waiting))
    }

    /// The way on from the rows that are put away, where the one in front is
    /// among them and nothing stands over it.
    pub(super) fn onward_from_rows(&self, leaving: &[(String, Row)]) -> Option<Onward> {
        if !self.settings.next_after_done || self.middle_open() || self.starting.writing() {
            return None;
        }
        let front = self.bar.as_ref()?.row_in_front()?;
        leaving.contains(&front).then(|| self.onward(leaving, true))?
    }

    /// Goes on once the computers did what was asked of them, and says why not
    /// where one did not: then all stays as it is.
    pub(super) fn tend_onward(&mut self, view: View) {
        let Some(awaited) = &self.tidying.onward else { return };
        let told = match awaited.done.try_recv() {
            Ok(told) => told,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(String::new()),
        };
        let Some(awaited) = self.tidying.onward.take() else { return };
        match told {
            Ok(()) => {
                let to = awaited.next.to.clone();
                let back = self.go_onward(view, awaited.next);
                // Led back by an Undo, what is there may be put away at once.
                self.tidying.steps.led = back.as_ref().filter(|_| awaited.undo.is_some()).map(|_| (Instant::now(), to.0, to.1));
                if let Some(undo) = awaited.undo {
                    self.tidying.leads_back(undo, back);
                }
            }
            Err(reason) if reason.is_empty() => {}
            Err(reason) => self.toast_failed(view, reason),
        }
        view.request_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_begun_after_it_was_asked_counts_and_what_is_pressed_right_after_it_went_does_not() {
        let asked = Instant::now();
        let after = |ms: u64| asked + Duration::from_millis(ms);
        let mut steps = Steps::default();
        assert!(!steps.began_since(asked) && !steps.went_within(TWICE, asked));
        // The key that asks for it is told before it is asked for.
        steps.began = Some(asked);
        assert!(!steps.began_since(asked));
        steps.began = Some(after(1));
        assert!(steps.began_since(asked) && !steps.began_since(after(1)));
        steps.went = Some(after(900));
        assert!(steps.went_within(BEFORE, after(1200)) && !steps.went_within(BEFORE, after(1300)));
        // It counts as pressed twice only where the row put away led to, and
        // not where its person went from there.
        let here = Connection::new(None, false);
        assert!(!steps.led_here((&here, Some(4)), after(900)));
        steps.led = Some((after(900), here.clone(), 4));
        assert!(steps.led_here((&here, Some(4)), after(1399)) && !steps.led_here((&here, Some(4)), after(1400)));
        assert!(!steps.led_here((&here, Some(5)), after(1000)) && !steps.led_here((&here, None), after(1000)));
    }
}
