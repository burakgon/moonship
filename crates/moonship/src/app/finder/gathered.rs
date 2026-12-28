//! The conversations of every computer that answers, as Search lists them:
//! those of the project in front first, then all others together, the last
//! used first, whichever computer keeps them.
//!
//! Each computer tells its own when it can, so those of other projects are
//! held back until all did, or for a moment: they come at once, and no row
//! moves under a hand. A computer that takes longer has its own after all
//! others, under its name, until something is typed.
use super::{Belongs, PATIENCE};
use crate::app::connection::Connection;
use crate::app::conversations::{Conversation, Conversations};
use std::cmp::Reverse;

#[derive(Default)]
pub(super) struct Gathered {
    /// Of each computer asked, the one in front first: none before they are.
    of: Vec<Conversations>,
    /// Those of other projects are held back still.
    held: bool,
}

/// The conversations as they are listed, each with the place of its computer
/// among those asked.
pub(super) struct Order<'a> {
    pub rows: Vec<(usize, &'a Conversation)>,
    /// How many of them, the first, are of the project in front.
    pub here: usize,
    /// Where those of a computer begin that told its own late: a place among
    /// `rows`, and the computer's.
    pub late: Vec<(usize, usize)>,
}

impl Gathered {
    pub fn asked(&self) -> bool {
        !self.of.is_empty()
    }

    /// Those of the computer in front.
    pub fn front(&self) -> Option<&Conversations> {
        self.of.first()
    }

    /// The computer at a place among those asked, by its name.
    pub fn computer(&self, at: usize) -> &str {
        self.of.get(at).map_or("", |of| of.route.name())
    }

    pub fn route(&self, at: usize) -> Option<&Connection> {
        self.of.get(at).map(|of| &of.route)
    }

    /// Has just these computers' listed, the one in front first: `ask` asks
    /// one that was not yet, and what one that is gone told is dropped.
    /// Whether they are others than before.
    pub fn follow(&mut self, routes: &[Connection], mut ask: impl FnMut(&Connection) -> Conversations) -> bool {
        if self.of.iter().map(|of| &of.route).eq(routes) {
            return false;
        }
        self.held |= self.of.is_empty();
        let mut before = std::mem::take(&mut self.of);
        self.of = routes
            .iter()
            .map(|route| match before.iter().position(|of| of.route == *route) {
                Some(at) => before.swap_remove(at),
                None => ask(route),
            })
            .collect();
        self.held = self.held && self.holds();
        true
    }

    /// One of a computer's is there no more: whether it was listed.
    pub fn leave_out(&mut self, route: &Connection, gone: &Conversation) -> bool {
        self.of.iter_mut().fold(false, |any, of| of.leave_out(route, gone) | any)
    }

    /// Asks again the computers that could not tell, once they are followed.
    pub fn forget_failed(&mut self) {
        self.of.retain(|of| of.error.is_none());
    }

    /// Takes what came: whether anything is listed otherwise by it.
    pub fn poll(&mut self) -> bool {
        let mut came = false;
        for (at, of) in self.of.iter_mut().enumerate() {
            if of.poll() {
                of.late = at > 0 && !self.held;
                came = true;
            }
        }
        let held = self.held && self.holds();
        std::mem::replace(&mut self.held, held) != held || came
    }

    /// Whether those of other projects wait for a computer: for the one in
    /// front as long as it takes, for another a moment.
    fn holds(&self) -> bool {
        let soon = |of: &Conversations| of.waits() && of.asked.is_some_and(|at| at.elapsed() < PATIENCE);
        self.front().is_some_and(Conversations::waits) || self.of.iter().any(soon)
    }

    /// Whether a computer has its own still to tell.
    pub fn waits(&self) -> bool {
        self.of.iter().any(Conversations::waits)
    }

    /// Puts those a computer told late among the others, as the list is
    /// another one now anyway. Whether there were any.
    pub fn settle(&mut self) -> bool {
        self.of.iter_mut().fold(false, |any, of| std::mem::take(&mut of.late) | any)
    }

    /// All of them as they are listed.
    pub fn order(&self, belongs: &Belongs) -> Order<'_> {
        let (mut rows, mut others, mut late) = (Vec::new(), Vec::new(), Vec::new());
        for (at, of) in self.of.iter().enumerate() {
            // The project in front is on the computer in front.
            let (here, rest): (Vec<_>, Vec<_>) = of.rows.iter().map(|c| (at, c)).partition(|(_, c)| at == 0 && belongs.here(&c.folder));
            rows.extend(here);
            if of.late {
                late.push((at, rest));
            } else {
                others.extend(rest);
            }
        }
        let here = rows.len();
        if self.held {
            return Order { rows, here, late: Vec::new() };
        }
        others.sort_by_key(|(_, c)| Reverse(c.used));
        rows.append(&mut others);
        let late = late.into_iter().filter(|(_, rest)| !rest.is_empty());
        let late = late
            .map(|(at, mut rest)| {
                let from = rows.len();
                rows.append(&mut rest);
                (from, at)
            })
            .collect();
        Order { rows, here, late }
    }

    /// What the computers lack to list every conversation, a sentence each.
    pub fn lacks(&self) -> Vec<String> {
        self.of.iter().filter_map(|of| Some(of.looked.as_ref()?.lacks(of.route.name()))).flatten().collect()
    }

    /// The first computer that could not tell its own, by its name, with why.
    pub fn failed(&self) -> Option<(&str, &str)> {
        self.of.iter().find_map(|of| Some((of.route.name(), of.error.as_deref()?)))
    }
}

#[cfg(test)]
impl Gathered {
    /// As they are once these computers told theirs.
    pub fn of(of: Vec<Conversations>) -> Self {
        Self { of, held: false }
    }

    pub fn front_mut(&mut self) -> &mut Conversations {
        &mut self.of[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    type Answer = mpsc::Sender<Result<crate::app::conversations::Told, String>>;

    fn computer(name: &str) -> Connection {
        Connection::new(Some(crate::bridge::Destination::other(name)), false)
    }

    fn talk(title: &str, folder: &str, used: u64) -> Conversation {
        Conversation { title: title.into(), folder: folder.into(), used, ..Conversation::default() }
    }

    /// A computer asked `ago`, with what answers for it.
    fn waiting(route: &Connection, ago: Duration) -> (Answer, Conversations) {
        let (sent, answer) = mpsc::channel();
        let mut of = Conversations::waiting(answer);
        (of.route, of.asked) = (route.clone(), Instant::now().checked_sub(ago));
        (sent, of)
    }

    /// These computers, asked `ago`, each with what answers for it.
    fn asked(routes: &[Connection], ago: Duration) -> (Gathered, Vec<Answer>) {
        let (mut gathered, mut answers) = (Gathered::default(), Vec::new());
        let changed = gathered.follow(routes, |route| {
            let (sent, asked) = waiting(route, ago);
            answers.push(sent);
            asked
        });
        assert!(changed && gathered.asked() && gathered.waits());
        (gathered, answers)
    }

    fn titles(gathered: &Gathered) -> Vec<String> {
        let belongs = Belongs { here: vec!["/w/orbit".into()], ..Belongs::default() };
        gathered.order(&belongs).rows.iter().map(|(_, c)| c.title.clone()).collect()
    }

    fn here() -> Vec<Conversation> {
        vec![talk("Here", "/w/orbit", 9), talk("Mine", "/w/notes", 7), talk("Oldest", "/w/notes", 1)]
    }

    fn there() -> Vec<Conversation> {
        vec![talk("Newest", "/w/orbit", 10), talk("Theirs", "/w/atlas", 5)]
    }

    #[test]
    fn those_of_other_projects_come_together_once_every_computer_told_its_own() {
        let routes = [Connection::default(), computer("studio")];
        let (mut gathered, answers) = asked(&routes, Duration::ZERO);
        assert!(!gathered.poll() && titles(&gathered).is_empty());
        // The project in front is there at once, the rest a moment later.
        answers[0].send(Ok((here(), None))).unwrap();
        assert!(gathered.poll());
        assert_eq!(titles(&gathered), ["Here"]);
        answers[1].send(Ok((there(), None))).unwrap();
        assert!(gathered.poll() && !gathered.waits());
        assert_eq!(titles(&gathered), ["Here", "Newest", "Mine", "Theirs", "Oldest"]);
        assert!(!gathered.poll() && !gathered.settle());
        // Each is of its own computer, and the first ones of the project.
        let belongs = Belongs { here: vec!["/w/orbit".into()], ..Belongs::default() };
        let order = gathered.order(&belongs);
        assert_eq!((order.here, order.late.len()), (1, 0));
        assert_eq!(order.rows.iter().map(|(of, _)| gathered.computer(*of)).collect::<Vec<_>>(), ["local", "studio", "local", "studio", "local"]);
    }

    #[test]
    fn the_others_wait_a_moment_for_a_computer_and_as_long_as_it_takes_for_the_one_in_front() {
        let routes = [Connection::default(), computer("studio"), computer("attic")];
        let (mut gathered, answers) = asked(&routes, PATIENCE);
        answers[1].send(Ok((there(), None))).unwrap();
        assert!(gathered.poll());
        assert!(titles(&gathered).is_empty(), "Nothing shows before the computer in front told its own.");
        answers[0].send(Ok((here(), None))).unwrap();
        assert!(gathered.poll());
        assert_eq!(titles(&gathered), ["Here", "Newest", "Mine", "Theirs", "Oldest"]);
        // One that comes later stands after them, whenever it was used,
        // until the list is another one anyway.
        answers[2].send(Ok((vec![talk("Late", "/w/atlas", 8)], None))).unwrap();
        assert!(gathered.poll());
        assert_eq!(titles(&gathered), ["Here", "Newest", "Mine", "Theirs", "Oldest", "Late"]);
        assert_eq!(gathered.order(&Belongs::default()).late, [(5, 2)]);
        assert!(gathered.settle() && !gathered.settle());
        assert_eq!(titles(&gathered), ["Here", "Newest", "Late", "Mine", "Theirs", "Oldest"]);
        // The moment itself, with nothing that came.
        let (mut slow, answers) = asked(&routes[..2], Duration::ZERO);
        answers[0].send(Ok((here(), None))).unwrap();
        assert!(slow.poll() && !slow.poll());
        slow.of[1].asked = Instant::now().checked_sub(PATIENCE);
        assert!(slow.poll() && !slow.poll());
        assert_eq!(titles(&slow), ["Here", "Mine", "Oldest"]);
    }

    #[test]
    fn a_computer_that_came_since_is_asked_alone_and_one_that_is_gone_is_dropped() {
        let (studio, attic) = (computer("studio"), computer("attic"));
        let routes = [Connection::default(), studio.clone()];
        let (mut gathered, answers) = asked(&routes, Duration::ZERO);
        answers[0].send(Ok((here(), None))).unwrap();
        answers[1].send(Err("studio does not answer.".into())).unwrap();
        assert!(gathered.poll());
        assert_eq!(gathered.failed(), Some(("studio", "studio does not answer.")));
        assert!(!gathered.follow(&routes, |_| panic!("Each is asked once.")));
        let mut asked = Vec::new();
        assert!(gathered.follow(&[routes[0].clone(), attic.clone()], |route| {
            asked.push(route.name().to_owned());
            Conversations::told(route.clone(), there())
        }));
        assert_eq!(asked, ["attic"]);
        assert_eq!(gathered.failed(), None);
        assert_eq!(titles(&gathered).len(), 5);
        // What showed stays while another is asked.
        let mut answers = Vec::new();
        gathered.follow(&[routes[0].clone(), attic, studio.clone()], |route| {
            let (sent, asked) = waiting(route, Duration::ZERO);
            answers.push(sent);
            asked
        });
        assert!(gathered.waits() && !gathered.poll());
        assert_eq!(titles(&gathered).len(), 5);
        // One that failed is asked again once it is to be.
        gathered.front_mut().error = Some("It did not answer.".into());
        gathered.forget_failed();
        assert_eq!(gathered.front().map(|of| of.route.name()), Some("attic"));
    }
}
