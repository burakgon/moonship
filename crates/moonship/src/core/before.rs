//! How an agent stood before every program here ended, once it is back.
//!
//! As it opens its conversation again a chat says what it came to last, and an
//! agent in its own program stands at its prompt. Each is a report as any
//! other, and was heard as that: a conversation that had been over for days
//! finished now, with a notification and a sound, and what nobody had read yet
//! counted as read, as nothing waited there any more. So how an agent stands at
//! rest is kept with what brings it back, and it stands so on, whatever it says
//! of that, until it does something: it is written to, asks, fails, or works
//! other than for a moment by itself as it comes back.
//!
//! A chat that was cut off in its turn says that it failed, or what it came to
//! before that turn, where the power went and nothing of it was on the disk. It
//! waits to be looked at, and rings nothing either: the list tells what was cut
//! off, and by what, and has it go on.
use super::*;
use crate::layout::Stood;
use vt::Status;

/// How long after its first word one that came back may still begin to work by
/// itself, as what opens its conversation again does: later it is at work for
/// somebody who reaches it without its Terminal. One that says nothing until it
/// works has this long since it was opened.
const OPENS: u64 = 10;

/// How long after its Terminal was opened one that came back may still say its
/// first words, also where many open at once: how often a Core that takes over
/// by then has to ask whether it did all it does by itself.
const COMES: u64 = 60;

/// What one that came back is still.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Before {
    phase: Phase,
    /// The second since which it is so; none where the version that kept it
    /// did not say how it stood.
    since: u64,
    /// The agent in its own program, and none of a chat.
    agent: Option<Agent>,
    /// A chat that was cut off in its turn.
    cut: bool,
    /// The second of its first word since it is back, or of when it was opened.
    from: u64,
    spoke: bool,
    /// How often it had begun to work as it was looked at last.
    began: u32,
}

/// Whether an agent stands as it did before the restart still, by what the Core
/// before this one left of it: it came to rest before its Terminal was `opened`.
/// Where nobody knows when it did, a `young` Terminal tells; one that was cut off
/// stands so since it is back. And one that `waits` to be looked at and is at work
/// is at work by itself, as it opens: for anybody else nothing would wait there.
fn of_before(stands: Option<(Phase, u64)>, opened: u64, young: bool, cut: bool, waits: bool) -> bool {
    match stands {
        Some((Phase::Rests | Phase::Failed, 0)) => young,
        Some((Phase::Rests | Phase::Failed, since)) => since < opened || cut,
        Some((Phase::Works, _)) => young && waits,
        _ => false,
    }
}

/// What a report of one that came back is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heard {
    /// What was so before.
    Old,
    News,
    /// News, and it was at work for that.
    Worked,
}

impl Before {
    /// Since when it is so at `now`, as what goes on there is `phase` by now.
    pub fn since(&self, phase: Option<Phase>, now: u64) -> u64 {
        if matches!(phase, Some(Phase::Rests | Phase::Failed)) { self.since } else { now }
    }

    /// What goes on there until it says so.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn agent(&self) -> Option<Agent> {
        self.agent
    }

    /// What it is that it says `status` at `now`. It had come to `came_to`, is at
    /// work since `works`, if it is, and began to work `began` times by now.
    fn hears(&mut self, status: Option<Status>, came_to: Option<Status>, works: Option<u64>, began: u32, now: u64) -> Heard {
        if !self.spoke && status.is_some_and(|status| status != Status::Working) {
            (self.from, self.spoke) = (now, true);
        }
        let anew = began > std::mem::replace(&mut self.began, began);
        let worked = match self.agent {
            // Nothing but what somebody says there has a chat work.
            None => anew,
            Some(_) => anew && now > self.from + OPENS || works.is_some_and(|since| wrote::goes_on(0, since, now)),
        };
        if worked {
            return Heard::Worked;
        }
        match status {
            Some(Status::Blocked) => Heard::News,
            Some(Status::Error) if !self.cut && self.since != 0 && came_to != Some(Status::Error) => Heard::News,
            _ => Heard::Old,
        }
    }
}

impl Core {
    /// Notes how each agent stands that is at rest. It ends before the file is
    /// written for the last time as the computer goes down: how it stood then is
    /// kept as long as the way back into its conversation is.
    pub(super) fn note_stands(&mut self) {
        for (&id, t) in &self.terminals {
            if t.rest.sleeper.is_some() {
                self.stood.remove(&id);
                continue;
            }
            // Also while it is at work by itself, as it opens.
            if let Some(Before { phase, since, .. }) = t.rest.before {
                self.stood.insert(id, Stood { phase, since, came_to: self.layout.came_to(id), unseen: self.layout.unseen(id) });
                continue;
            }
            match self.layout.since_of(id) {
                Some((phase, _)) if at_work(Some(phase), t) => drop(self.stood.remove(&id)),
                Some((Phase::Rests | Phase::Failed, _)) if t.exit_status.is_none() => self.stood.extend(self.layout.stands(id).map(|stood| (id, stood))),
                _ => {}
            }
        }
    }

    /// Terminal `id` came back for `was` of `saved`: its agent stands as it did
    /// there. A shell alone has nothing that waits to be looked at, and what was
    /// posted there is unread on all the same.
    pub(super) fn stands_as_before(&mut self, id: u32, saved: &Layout, was: u32) {
        let cut = matches!(saved.since_of(was), Some((Phase::Works, _)));
        if cut {
            // It comes back in its conversation and goes on with nothing by
            // itself: the lists tell that it was cut off in what it did.
            self.list.rows.cut_off(id);
        }
        let Some(agent) = self.goes_back_into(id) else {
            return self.list.notices.hold(id);
        };
        let stood = match cut {
            // At its prompt, and nothing that it came to waits there.
            true if agent.is_some() => return,
            true => Stood { phase: Phase::Failed, since: seconds(), came_to: None, unseen: true },
            // A version of before did not say how it stood: what it posted does.
            false => saved.stands(was).unwrap_or(Stood { phase: Phase::Rests, since: 0, came_to: None, unseen: self.list.notices.waits_at(id).is_some() }),
        };
        self.layout.stand(id, stood);
        (self.layout_changed, self.memory_changed) = (true, true);
        self.stands_on(id, agent, seconds(), false);
    }

    /// The same of Terminal `id` for a Core that takes over: where it stands as
    /// before the restart still, or where its agent is at its prompt and waits to
    /// be looked at all the same.
    pub(super) fn stands_as_it_did(&mut self, id: u32) {
        let unseen = self.layout.unseen(id);
        if unseen {
            self.list.marked.insert(id);
        }
        let Some(t) = self.terminals.get(&id).filter(|t| !t.ended && t.exit_status.is_none() && t.rest.sleeper.is_none()) else { return };
        let (now, came_to) = (seconds(), self.layout.came_to(id));
        let says = speaks(id, t, &self.layout);
        let status = says.map(|record| does(record, t));
        let back = self.goes_back_into(id);
        let opened = sys::process(t.pid).map_or(0, |first| first.started / 1_000_000);
        let young = now < opened + COMES;
        let as_before = of_before(self.layout.since_of(id), opened, young, self.list.rows.is_cut(id), unseen || came_to.is_some());
        let from = if young { now } else { 0 };
        match (status, back) {
            // What works later than that does so for somebody.
            (_, Some(agent)) if as_before && (young || status != Some(Status::Working)) => {
                if self.layout.stands(id).is_none() {
                    let phase = if came_to == Some(Status::Error) { Phase::Failed } else { Phase::Rests };
                    self.layout.stand(id, Stood { phase, since: 0, came_to, unseen });
                }
                self.stands_on(id, agent, from, status.is_some_and(|status| status != Status::Working));
            }
            // Nothing was said there since it came back.
            (None, Some(agent)) if came_to.is_some() || self.returned.contains_key(&id) => self.stands_on(id, agent, now, false),
            // It needs no way back into its conversation for that.
            (Some(Status::Idle), back) if unseen => {
                let agent = back.unwrap_or_else(|| says.and_then(|record| record.app.as_deref()).and_then(Agent::offered));
                self.stands_on(id, agent, from, true);
            }
            _ => {}
        }
    }

    /// The `agent` of Terminal `id`, none of a chat, is as the layout has it from
    /// here on. What it does by itself as it opens it does soon after the second
    /// `from`, or after its first word, where it did not say one.
    fn stands_on(&mut self, id: u32, agent: Option<Agent>, from: u64, spoke: bool) {
        let Some(stood) = self.layout.stands(id) else { return };
        let posted = self.list.notices.waits_at(id);
        let failed = || posted.is_some_and(|notice| matches!(notice.kind, crate::notifications::Kind::Failed | crate::notifications::Kind::Limit));
        // A chat says it itself, and an agent that is back at its prompt does not.
        let unread = (agent.is_some() && stood.unseen).then(|| {
            let came_to = stood.came_to.unwrap_or_else(|| if failed() { Status::Error } else { Status::Done });
            (came_to, posted.map_or_else(String::new, |notice| notice.body.clone()))
        });
        let cut = agent.is_none() && self.list.rows.is_cut(id);
        let Some(t) = self.terminals.get_mut(&id) else { return };
        t.rest.before = Some(Before { phase: stood.phase, since: stood.since, agent, cut, from, spoke, began: t.screen.times_worked() });
        t.rest.unread = unread;
        if stood.unseen {
            self.list.marked.insert(id);
        }
    }

    /// Whose conversation Terminal `id` goes back into, as that said or as it
    /// was brought back: none in it of a chat.
    fn goes_back_into(&self, id: u32) -> Option<Option<Agent>> {
        Some(self.ways_back_of(id).first()?.first().and_then(|name| Agent::offered(name)))
    }

    /// Whether the agent in Terminal `id`, which says `status` of itself now, is
    /// as it was before it came back still: none of that is news then.
    pub(super) fn is_as_before(&mut self, id: u32, status: Option<Status>) -> bool {
        let came_to = self.layout.came_to(id);
        let works = self.layout.since_of(id).filter(|(phase, _)| *phase == Phase::Works).map(|(_, since)| since);
        let Some(t) = self.terminals.get_mut(&id) else { return false };
        let Some(before) = &mut t.rest.before else { return false };
        let heard = before.hears(status, came_to, works, t.screen.times_worked(), seconds());
        if heard != Heard::Old {
            t.rest.before = None;
            // Its turn may be over already: that is news, whatever it came to.
            if heard == Heard::Worked && status != Some(Status::Working) {
                self.layout.judge(id, Some(Status::Working));
            }
            return false;
        }
        // What a chat says is what it came to, also where nobody knew that.
        if before.agent.is_none() && matches!(status, Some(Status::Done | Status::Error)) && status != came_to {
            self.memory_changed |= self.layout.came_to_before(id, status);
        }
        true
    }

    /// Somebody writes to what is in Terminal `id`, or it calls for them: what
    /// it says from here on is of that.
    pub(super) fn is_no_more_as_before(&mut self, id: u32) {
        if let Some(t) = self.terminals.get_mut(&id) {
            t.rest.before = None;
        }
    }

    /// Nothing stands as before where the agent is over that came back: what is
    /// left there is a shell as any.
    pub(super) fn let_go_of_before(&mut self) {
        self.keep_returned();
        let over: Vec<u32> = self.terminals.iter().filter(|(id, t)| t.rest.before.is_some() && !self.stays_back(**id)).map(|(&id, _)| id).collect();
        for id in over {
            self.is_no_more_as_before(id);
            self.judge(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Heard::{News, Old, Worked};
    use Status::{Blocked, Done, Error, Idle, Working};

    /// One that came to rest at second 100, and is back since 1000.
    fn of(agent: Option<Agent>) -> Before {
        Before { phase: Phase::Rests, since: 100, agent, cut: false, from: 1000, spoke: false, began: 0 }
    }

    #[test]
    fn an_agent_at_its_prompt_is_as_before_whatever_it_does_by_itself_as_it_opens() {
        // It takes its time until it says something, as where many open at once.
        let mut claude = of(Agent::offered("claude"));
        for (now, status, works, began) in [(1000, None, None, 0), (1020, Some(Idle), None, 0), (1024, Some(Working), None, 1), (1025, Some(Idle), Some(1024), 1), (1026, Some(Done), None, 1), (1050, Some(Idle), None, 1)] {
            assert_eq!(claude.hears(status, Some(Done), works, began, now), Old, "{now}");
        }
        assert_eq!((claude.since(Some(Phase::Rests), 1050), claude.since(Some(Phase::Works), 1050)), (100, 1050));
        // Reached by somebody who types nowhere here: as it begins, or as it is
        // done where the Core had much to do and heard both at once.
        assert_eq!(claude.clone().hears(Some(Working), Some(Done), None, 2, 1031), Worked);
        assert_eq!(claude.hears(Some(Done), Some(Done), None, 2, 1031), Worked);
        // And of one that says nothing of that it is at its prompt.
        let quiet = of(Agent::offered("claude"));
        assert_eq!(quiet.clone().hears(Some(Working), Some(Done), None, 1, 1005), Old);
        assert_eq!(quiet.clone().hears(Some(Working), Some(Done), None, 1, 1011), Worked);
    }

    /// What a Core that takes over makes of what the one before it left.
    #[test]
    fn what_came_to_rest_before_its_terminal_was_opened_stands_as_before() {
        let (rests, failed, works) = (|since| Some((Phase::Rests, since)), |since| Some((Phase::Failed, since)), |since| Some((Phase::Works, since)));
        for young in [true, false] {
            assert!(of_before(rests(100), 1000, young, false, false) && of_before(failed(999), 1000, young, false, true));
            // Any other came to rest here, also in the second in which it was opened.
            assert!(!of_before(rests(1000), 1000, young, false, true) && !of_before(failed(1001), 1000, young, false, true));
            assert!(of_before(failed(1001), 1000, young, true, true), "a chat that was cut off");
            assert_eq!(of_before(rests(0), 1000, young, false, true), young, "a version of before did not say since when");
            assert_eq!(of_before(works(1002), 1000, young, false, true), young, "by itself, as it opens");
            assert!(!of_before(works(1002), 1000, young, false, false), "at work for somebody");
            assert!(!of_before(Some((Phase::Asks, 1002)), 1000, young, false, true) && !of_before(None, 1000, young, false, true));
        }
    }

    #[test]
    fn what_goes_on_for_long_as_it_opens_is_work() {
        let mut claude = of(Agent::offered("claude"));
        assert_eq!(claude.hears(Some(Working), None, None, 1, 1000), Old);
        assert_eq!(claude.hears(Some(Working), None, Some(1000), 1, 1000 + 29), Old);
        assert_eq!(claude.hears(Some(Idle), None, Some(1000), 1, 1000 + 30), Worked);
    }

    #[test]
    fn what_it_asks_or_fails_in_is_news_and_a_failure_of_before_is_none() {
        for agent in [None, Agent::offered("claude")] {
            assert_eq!(of(agent).hears(Some(Blocked), Some(Done), None, 0, 1000), News);
            assert_eq!(of(agent).hears(Some(Error), Some(Done), None, 0, 1000), News);
            assert_eq!(of(agent).hears(Some(Error), None, None, 0, 1000), News);
            assert_eq!(of(agent).hears(Some(Error), Some(Error), None, 0, 1000), Old);
            // A version of before did not keep what it had come to.
            assert_eq!(Before { since: 0, ..of(agent) }.hears(Some(Error), None, None, 0, 1000), Old);
        }
    }

    /// As it only starts its agent, for a panel that a person opens, it says that
    /// it works and begins none.
    #[test]
    fn a_chat_says_what_it_came_to_and_rings_by_what_it_is_told() {
        let mut chat = of(None);
        for status in [None, Some(Working), Some(Done), Some(Idle)] {
            assert_eq!(chat.hears(status, None, Some(1000), 0, 1100), Old);
        }
        assert_eq!(chat.hears(Some(Done), Some(Done), None, 1, 1101), Worked);
    }

    #[test]
    fn a_chat_that_was_cut_off_rings_by_what_it_is_told_alone() {
        let cut = Before { phase: Phase::Failed, since: 1000, cut: true, ..of(None) };
        for status in [None, Some(Error), Some(Done), Some(Idle)] {
            assert_eq!(cut.clone().hears(status, None, None, 0, 1001), Old, "{status:?}");
        }
        assert_eq!(cut.clone().hears(Some(Working), None, None, 1, 1001), Worked);
        assert_eq!(cut.clone().hears(Some(Blocked), None, None, 0, 1001), News);
    }
}
