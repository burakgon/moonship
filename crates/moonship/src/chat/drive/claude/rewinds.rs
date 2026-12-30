//! Going back inside the program that runs (0.55). A copy of the conversation
//! has Claude Code begin anew for every going back; its own `rewind_conversation`
//! (2.1.358) takes a message of the person's out of it in a few thousandths of a
//! second, with all that came after: the conversation keeps its id, and what
//! works in the background goes on.
//!
//! As Claude Code does it (tried on 2.1.358): it takes the last message alone,
//! so that one further back goes after those behind it, each by itself; one that
//! was read while it worked is named by the id it was sent with, and what a tool
//! gave before it stays. Behind a compaction it takes none: there, and in one of
//! before that knows nothing of it, the copy is what is left. A line of the
//! transcript says what went, and the records stay: an undo goes on with a copy
//! of them ([`cut::as_it_stood`]).
//!
//! What a message that goes set to work in the background is stopped, and Claude
//! hears nothing of it: a command before the message goes, which is told of its
//! end with the next one else; a sub-agent after that, whose end begins a turn.

use super::{Claude, Event, cut, transcript, uuid_of};
use crate::chat::drive::Driver;
use crate::chat::js::J;
use crate::chat::talk::Back;
use crate::sys::{POLLIN, PollFd};
use std::time::{Duration, Instant};

/// How long it is waited for all of it: nothing else is done meanwhile.
const MOST: Duration = Duration::from_secs(3);
/// More messages than these go with a copy.
const FAR: usize = 200;
/// What the undo of one inside the program needs: how long the transcript was
/// before.
const WITHIN: &str = "within";

/// The requests under way, each with what came of it.
#[derive(Debug, Default)]
pub(super) struct Rewinds {
    asked: Vec<(String, Option<J>)>,
    /// The conversation that goes on in a copy of it with the next message.
    pub was: Option<String>,
}

/// The id by which Claude Code knows a message of the person's: the one it was
/// sent with, or that of its record, where it was typed in its Terminal.
pub(super) fn known_as(message: &J) -> Option<String> {
    let typed = || message.str("id").and_then(|id| id.strip_prefix("u-")).filter(|id| crate::resume::uuid(id)).map(str::to_owned);
    message.str("key").map(uuid_of).or_else(typed)
}

impl Claude {
    /// Goes back to before the message of `back` in the program that runs. What
    /// an undo needs of that; else whether a part of it is done already, as that
    /// undo needs it too.
    pub(super) fn goes_back_within(&mut self, back: &Back) -> Result<J, Option<J>> {
        if self.process.is_none() || !self.ready || !self.begun || self.fork.is_some() || self.compacting || back.said.len() > FAR {
            return Err(None);
        }
        let Some(said) = back.said.iter().map(known_as).collect::<Option<Vec<_>>>().filter(|said| !said.is_empty()) else { return Err(None) };
        // Without its size there is no undo, which nobody is offered where it
        // goes silently.
        let size = transcript(&self.session).and_then(|file| file.metadata().ok()).map(|file| file.len());
        if size.is_none() && !back.silent {
            return Err(None);
        }
        let kept = J::obj().with(WITHIN, size.unwrap_or_default());
        let until = Instant::now() + MOST;
        let (agents, commands): (Vec<String>, Vec<String>) = self.behind.keys().filter(|step| back.gone.contains(step)).cloned().partition(|step| matches!(self.behind[step].name.as_str(), "Agent" | "Task" | "Workflow"));
        self.stops_behind(&commands);
        self.hears_all(until);
        let mut went = false;
        for uuid in said.iter().rev() {
            self.asks_back("rewind_conversation", J::obj().with("target_message_uuid", uuid.as_str()).with("interrupt_if_running", true));
            // One that it does not know, as it never read it, is not in the
            // way of those before it.
            let last = self.hears_all(until).pop().flatten().is_some_and(|answer| answer.flag("rewound"));
            went |= last;
            if !last && Some(uuid) == said.first() {
                return Err(went.then_some(kept));
            }
        }
        self.stops_behind(&agents);
        self.rewinds.asked.clear();
        self.forgets(&back.gone);
        Ok(kept)
    }

    /// Claude Code is to stop these steps in the background.
    fn stops_behind(&mut self, steps: &[String]) {
        for task in steps.iter().filter_map(|step| self.task_of(step)).collect::<Vec<_>>() {
            self.asks_back("stop_task", J::obj().with("task_id", task));
        }
    }

    fn asks_back(&mut self, what: &str, more: J) {
        self.control(what, more);
        self.rewinds.asked.push((format!("m{}", self.requests), None));
    }

    /// Whether `response` is of one of these requests.
    pub(super) fn heard_of_going_back(&mut self, response: &J) -> bool {
        let id = response.str("request_id").unwrap_or_default();
        let Some((_, answer)) = self.rewinds.asked.iter_mut().find(|(asked, _)| asked == id) else { return false };
        *answer = Some(response.get("response").cloned().unwrap_or_default());
        true
    }

    /// What Claude Code says until it has answered all that it was asked: those
    /// answers, each none where it did not come by then.
    fn hears_all(&mut self, until: Instant) -> Vec<Option<J>> {
        while self.rewinds.asked.iter().any(|(_, answer)| answer.is_none()) {
            let left = until.saturating_duration_since(Instant::now());
            let Some(process) = self.process.as_ref().filter(|process| !left.is_zero() && process.closed().is_none()) else { break };
            let mut fds: Vec<PollFd> = process.fds().into_iter().map(|fd| PollFd { fd, events: POLLIN, revents: 0 }).collect();
            if crate::sys::poll(&mut fds, left).is_err() {
                break;
            }
            for fd in fds.into_iter().filter(|fd| fd.revents != 0) {
                for line in self.process.as_mut().map(|process| process.read(fd.fd)).unwrap_or_default() {
                    self.frame(&line);
                }
            }
        }
        std::mem::take(&mut self.rewinds.asked).into_iter().map(|(_, answer)| answer).collect()
    }

    /// The items `gone` are not of this conversation any more: nothing that is
    /// told of them is told on.
    fn forgets(&mut self, gone: &[String]) {
        let goes = |id: &str| gone.iter().any(|gone| gone == id);
        self.behind.retain(|step, _| !goes(step));
        self.ended.retain(|step, _| !goes(step));
        self.early.retain(|step, _| !goes(step));
        self.tools.retain(|step, _| !goes(step));
        self.said_inside.retain(|step, _| !goes(step));
        self.sent.retain(|_, (item, _)| !goes(item));
        self.events.retain(|event| !matches!(event, Event::Set(item) if item.str("id").is_some_and(goes) || item.str("turn").is_some_and(goes)));
    }

    /// Undoes one inside the program, or a part of one, where `was` tells of it:
    /// the conversation goes on in a copy of what it was.
    pub(super) fn undoes_within(&mut self, was: &J) -> Option<Result<(), String>> {
        let size = was.get("kept")?.num(WITHIN)?;
        let session = was.str("session").unwrap_or_default();
        let new = uuid_of(&crate::chat::journal_id());
        let copied = transcript(session).ok_or("Claude Code has no record of that conversation on this computer.".to_owned()).and_then(|file| cut::as_it_stood(&file, size.max(0.0) as u64, &new).map_err(|error| format!("That conversation could not be copied ({error}).")));
        match copied {
            Ok(Some(_)) => {}
            Ok(None) => return Some(Err("Nothing was said in that conversation.".into())),
            Err(why) => return Some(Err(why)),
        }
        crate::chat::left::note("claude", session, &new);
        self.rest();
        self.guesses_no_more();
        self.leaves_copy();
        self.session = new.clone();
        (self.begun, self.resume, self.fork) = (true, true, None);
        (self.fresh, self.tried_fresh, self.tried_resume) = (false, false, false);
        self.events.push(Event::Session(new));
        Some(Ok(()))
    }
}
