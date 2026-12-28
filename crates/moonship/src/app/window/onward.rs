//! On to the next conversation once the person is done with the one in front:
//! they marked it Done or snoozed it, or sent a message with the word to go
//! on. First to one that waits for them, on any computer, else to the next
//! below in the list, as they chose.
use super::navigation::Standing;
use super::*;
use crate::rows::Row;

/// Where a window goes on to, and from where: only while that is still what
/// the person has in front.
#[derive(Clone)]
pub(super) struct Onward {
    to: (Connection, u32),
    from: (Connection, Standing),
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
        Some(Onward { to: waits.or_else(next)?, from: (self.connection.clone(), self.standing()) })
    }

    /// Goes there, unless the person went elsewhere meanwhile, or is on their
    /// way: then nothing moves. Gives the way back.
    pub(super) fn go_onward(&mut self, view: View, next: Onward) -> Option<Onward> {
        let (route, standing) = next.from;
        if !self.connection.same(&route) || !self.stands_still(view, standing) {
            return None;
        }
        let back = self.bar.as_ref().and_then(Bar::selection)?;
        let (to, id) = next.to;
        self.visit_terminal(view, &to, id);
        view.request_frame();
        Some(Onward { to: (route, back), from: (self.connection.clone(), self.standing()) })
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
                let back = self.go_onward(view, awaited.next);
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
