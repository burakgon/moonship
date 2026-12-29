//! A message sent while Claude works cuts nothing off (0.51). It goes with
//! `priority: "next"`: Claude Code reads it with the next result of a tool,
//! or as the answer that streams is over. So that this comes soon, what the
//! turn waits for in front, a command or a sub-agent, goes on in the
//! background meanwhile: the build runs on, and Claude reads. With `"now"`
//! it would throw away the answer that streams, and end what cannot go to
//! the background.
//!
//! As Claude Code does it (tried on 2.1.358): a sub-agent it moves at once,
//! a command only once it lists that as a task, three seconds after it
//! began, with `backgrounded: false` before. The next call of the same
//! message begins as soon as one is moved, where it waited for that one's
//! end: such a one stays in front. What begins with a slash it keeps for a
//! turn of its own, whatever ends: nothing is moved for that. And a Stop
//! leaves to Claude Code what it has not read, which would begin a turn with
//! it there and then: that is taken back first, and waits in the chat again.

use super::{Claude, Event};
use crate::chat::drive::Withdrawn;
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How soon it is asked once more to move what it does not know yet, and
/// for how long.
const AGAIN: Duration = Duration::from_secs(1);
const TRIES: Duration = Duration::from_secs(15);

/// What Claude is told of it as a conversation begins: Claude Code's result
/// says of whatever moves that the user did it.
pub(super) const TOLD: &str = "This conversation is a chat in Moonship. Where a result says “manually backgrounded by user”, Moonship moved that command or agent to the background so that you read a message of the user's sooner. It says nothing about what the user wants of it.";

const NOT_MOVED: &str = "Claude Code could not put it in the background.";

#[derive(Debug, Default)]
pub(super) struct Steered {
    /// What the agent itself called and has no result of yet, in its order.
    calls: Vec<Call>,
    /// Its message that streams: more calls may follow in it.
    streams: Option<String>,
    moves: Vec<Move>,
    /// The messages that no result of a tool has it read: commands of its
    /// own, by their uuids.
    alone: Vec<String>,
    /// Those the person wants back, by the request, each with its item.
    back: Vec<(String, String)>,
}

#[derive(Debug)]
struct Call {
    id: String,
    message: String,
    /// A command or a sub-agent, in front as far as is known.
    can_move: bool,
}

/// A tool that is to go to the background.
#[derive(Debug)]
struct Move {
    tool: String,
    /// The request it has not answered yet.
    asked: Option<String>,
    since: Instant,
    next: Instant,
    /// Whoever pressed for it, by the request's key.
    key: Option<String>,
}

impl Claude {
    /// The agent begins its message `message`, or has ended one.
    pub(super) fn streams(&mut self, message: Option<&str>) {
        self.steered.streams = message.map(str::to_owned);
        if message.is_none() {
            self.makes_way();
        }
    }

    /// The agent itself called tool `name` in its message `message`.
    pub(super) fn calls(&mut self, id: &str, name: &str, input: &J, message: &str) {
        if self.steered.calls.iter().any(|call| call.id == id) {
            return;
        }
        let can_move = matches!(name, "Bash" | "PowerShell" | "Agent" | "Task") && !input.flag("run_in_background");
        self.steered.calls.push(Call { id: id.to_owned(), message: message.to_owned(), can_move });
        self.makes_way();
    }

    /// The result of tool `id` came.
    pub(super) fn has_result(&mut self, id: &str) {
        self.steered.calls.retain(|call| call.id != id);
        self.moved(id, Err("It has ended already."));
        self.makes_way();
    }

    /// Claude Code lists tool `id` as a task: it can move it now, and what
    /// was called before it in the same message waits for nothing.
    pub(super) fn is_listed(&mut self, id: &str) {
        let now = Instant::now();
        for one in self.steered.moves.iter_mut().filter(|one| one.tool == id) {
            one.next = now;
        }
        self.makes_way();
        self.asks_to_move(now);
    }

    /// The messages sent into the turn that runs which Claude has not read,
    /// in their order.
    fn unread(&self) -> impl DoubleEndedIterator<Item = &String> {
        // The first began it, where one of ours did.
        let sent = self.ours.iter().skip(usize::from(!self.own));
        sent.filter(|uuid| self.sent.get(*uuid).is_some_and(|(_, started)| !started))
    }

    /// The message `uuid` goes into the turn that runs, as `text`. What
    /// begins with a slash Claude Code keeps for a turn of its own, as it
    /// may be a command: true for a path, which it is to be told is none.
    pub(super) fn goes_in(&mut self, uuid: &str, text: &str) -> bool {
        let path = crate::chat::drive::begins_with_a_path(text);
        if text.starts_with('/') && !path {
            self.steered.alone.push(uuid.to_owned());
        }
        self.ours.push(uuid.to_owned());
        path
    }

    /// Whether Claude would read a message with the next result of a tool.
    fn would_read(&self) -> bool {
        self.unread().any(|uuid| !self.steered.alone.contains(uuid))
    }

    /// What runs in front goes to the background while a message waits to be
    /// read.
    pub(super) fn makes_way(&mut self) {
        if !self.working || self.stopping || self.compacting || !self.asks.is_empty() || !self.would_read() {
            return;
        }
        for tool in self.in_front() {
            self.moves(tool, None);
        }
    }

    /// What may go to the background, the oldest first.
    fn in_front(&self) -> Vec<String> {
        let calls = &self.steered.calls;
        let runs = |call: &Call| self.tasks.values().any(|task| task.tool == call.id);
        let behind = |call: &Call| self.behind.contains_key(&call.id) || self.tasks.values().any(|task| task.behind && task.tool == call.id);
        let free = |at: usize| calls[at + 1..].iter().all(|later| later.message != calls[at].message || runs(later));
        let may = |(at, call): &(usize, &Call)| call.can_move && !behind(call) && self.steered.streams.as_ref() != Some(&call.message) && free(*at);
        calls.iter().enumerate().filter(may).map(|(_, call)| call.id.clone()).collect()
    }

    /// Tool `tool` is to go to the background, for whoever asked with `key`
    /// or for a message.
    pub(super) fn moves(&mut self, tool: String, key: Option<&str>) {
        let now = Instant::now();
        match self.steered.moves.iter().position(|one| one.tool == tool) {
            Some(at) if self.steered.moves[at].key.is_none() => self.steered.moves[at].key = key.map(str::to_owned),
            Some(_) if key.is_none() => {}
            _ => self.steered.moves.push(Move { tool, asked: None, since: now, next: now, key: key.map(str::to_owned) }),
        }
        self.asks_to_move(now);
    }

    fn asks_to_move(&mut self, now: Instant) {
        for at in 0..self.steered.moves.len() {
            let one = &self.steered.moves[at];
            if one.asked.is_none() && now >= one.next {
                let tool = one.tool.clone();
                self.control("background_tasks", J::obj().with("tool_use_id", tool));
                self.steered.moves[at].asked = Some(format!("m{}", self.requests));
            }
        }
    }

    /// Whether `response` says how that went.
    pub(super) fn heard_of_moving(&mut self, response: &J) -> bool {
        let id = response.str("request_id");
        let Some(at) = self.steered.moves.iter().position(|one| one.asked.is_some() && one.asked.as_deref() == id) else { return false };
        let one = &mut self.steered.moves[at];
        one.asked = None;
        let tool = one.tool.clone();
        if response.str("subtype") == Some("error") {
            // One of before, which moves nothing by itself.
            self.stays_in_front(&tool);
        } else if response.get("response").and_then(|answer| answer.get("backgrounded")) != Some(&J::Bool(false)) {
            self.can_move_no_more(&tool);
            self.moved(&tool, Ok(()));
        } else if one.since.elapsed() >= TRIES {
            self.stays_in_front(&tool);
        } else {
            one.next = Instant::now() + AGAIN;
        }
        true
    }

    fn can_move_no_more(&mut self, tool: &str) {
        for call in self.steered.calls.iter_mut().filter(|call| call.id == tool) {
            call.can_move = false;
        }
    }

    fn stays_in_front(&mut self, tool: &str) {
        // One that waits for the end of another call has not begun: it is
        // asked about again once it can have.
        let calls = &self.steered.calls;
        let at = calls.iter().position(|call| call.id == tool);
        if !at.is_some_and(|at| calls[..at].iter().any(|before| before.message == calls[at].message)) {
            self.can_move_no_more(tool);
        }
        self.moved(tool, Err(NOT_MOVED));
    }

    /// Nothing more is asked of tool `tool`; whoever pressed for it hears
    /// `how` it went.
    fn moved(&mut self, tool: &str, how: Result<(), &str>) {
        let (over, on) = std::mem::take(&mut self.steered.moves).into_iter().partition(|one| one.tool == tool);
        self.steered.moves = on;
        self.told_of(over, how);
    }

    fn told_of(&mut self, over: Vec<Move>, how: Result<(), &str>) {
        for key in over.into_iter().filter_map(|one| one.key) {
            self.events.push(Event::Answer(key, how.map(|()| J::obj()).map_err(|why| why.to_owned().into())));
        }
    }

    /// The turn is over, or its program: nothing stands in front any more.
    pub(super) fn steered_ends(&mut self, why: &str) {
        let Steered { moves, mut alone, back, .. } = std::mem::take(&mut self.steered);
        alone.retain(|uuid| self.sent.contains_key(uuid));
        (self.steered.alone, self.steered.back) = (alone, back);
        self.told_of(moves, Err(why));
    }

    /// A Stop: what Claude has not read is not read any more. The last
    /// first, as each goes back before those that came after it.
    pub(super) fn takes_the_unread_back(&mut self) {
        for uuid in self.unread().rev().cloned().collect::<Vec<_>>() {
            self.control("cancel_async_message", J::obj().with("message_uuid", uuid));
        }
    }

    /// The person wants the message back that stands as `item`, sent into the
    /// turn that runs (0.55): Claude Code is asked for it, where it has not read
    /// it.
    pub(super) fn asks_for_one_back(&mut self, item: &str) -> Withdrawn {
        let is = |uuid: &&String| self.sent.get(*uuid).is_some_and(|(id, _)| id == item);
        let Some(uuid) = self.unread().find(is).cloned() else { return Withdrawn::No };
        // Not given to it yet, as it starts or waits for its servers.
        if let Some(at) = self.held.iter().position(|line| line.starts_with(r#"{"type":"user""#) && line.contains(&uuid)) {
            self.held.remove(at);
            self.sent.remove(&uuid);
            self.ours.retain(|ours| *ours != uuid);
            self.steered.alone.retain(|alone| *alone != uuid);
            self.ran_comes_back(&uuid);
            return Withdrawn::Done;
        }
        self.control("cancel_async_message", J::obj().with("message_uuid", uuid));
        self.steered.back.push((format!("m{}", self.requests), item.to_owned()));
        Withdrawn::Asked
    }

    /// Whether `response` says whether it is to be had. Where it is, its
    /// lifecycle tells that it came back.
    pub(super) fn heard_of_one_back(&mut self, response: &J) -> bool {
        let id = response.str("request_id");
        let Some(at) = self.steered.back.iter().position(|(asked, _)| Some(asked.as_str()) == id) else { return false };
        let (_, item) = self.steered.back.remove(at);
        if !response.get("response").is_some_and(|answer| answer.flag("cancelled")) {
            self.events.push(Event::Kept(item));
        }
        true
    }

    /// Its program is gone: whatever it was asked for is not given back.
    pub(super) fn none_comes_back(&mut self) {
        self.events.extend(std::mem::take(&mut self.steered.back).into_iter().map(|(_, item)| Event::Kept(item)));
    }

    pub(super) fn steered_wake(&self) -> Option<Instant> {
        self.steered.moves.iter().filter(|one| one.asked.is_none()).map(|one| one.next).min()
    }

    pub(super) fn steered_tick(&mut self, now: Instant) {
        if self.steered.moves.is_empty() {
            return;
        }
        // Read by now, or taken back: nothing waits for it to go.
        if self.stopping || !self.would_read() {
            self.steered.moves.retain(|one| one.key.is_some());
        }
        self.asks_to_move(now);
    }
}

#[cfg(test)]
mod tests;
