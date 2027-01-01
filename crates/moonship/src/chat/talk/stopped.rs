//! What comes back to the person who said it (0.55). In its own program an
//! agent gives words back that it did nothing for yet: Esc puts them into the
//! prompt again, and so does Up those that wait there. In a chat it is the
//! same: a Stop is answered with what the agent had not read, and, for a field
//! that is empty, with the message that began the turn, where nothing but
//! thoughts came of it; and one that waits to be read is taken back alone
//! (`drop`). Its words are the answer, for the field it was asked from, and it
//! stands in the conversation no more, nor in the agent's.
//!
//! The agent may have to be asked for each, so that the answer comes later. One
//! whose asker left meanwhile waits in the queue again.

use super::back::Back;
use super::*;

/// How long the agent may take to stop, or to give a message back.
const MOST: Duration = Duration::from_secs(10);
/// How long after a turn in a Terminal it may take until its prompt is looked
/// at, in which the message stands again.
const LOOKS: Duration = Duration::from_millis(2500);

/// A Stop that is to give back what was not processed.
#[derive(Debug)]
struct Taking {
    key: String,
    /// The message that began the turn too, whichever that is.
    first: Option<String>,
    /// The turn that ran as it was asked for, and when that was over.
    turn: Option<String>,
    over: Option<Instant>,
    /// What the agent gave back since, and what it was asked for and did not
    /// say yet.
    back: Vec<String>,
    asked: Vec<String>,
    until: Instant,
}

/// A message the agent is asked for.
#[derive(Debug)]
struct Wanted {
    id: String,
    key: String,
    until: Instant,
}

#[derive(Debug, Default)]
pub(super) struct Returns {
    taking: Option<Taking>,
    wanted: Vec<Wanted>,
}

impl Talk {
    /// `stop` for a person whose client takes words back, with the message
    /// that began the turn where `all`: its answer, or none where that comes
    /// once the turn is over.
    pub(super) fn stop_and_take(&mut self, who: &Who, key: &str, request: &J, all: bool, driver: &mut dyn Driver) -> Option<Result<J, String>> {
        // Asked again, as by a client whose line was lost.
        if self.returns.taking.as_ref().is_some_and(|taking| taking.key == key) {
            return None;
        }
        // Another Stop of the same turn: the first gets the words.
        let again = self.returns.taking.is_some();
        if !again {
            let turn = self.running.clone();
            let first = turn.as_deref().filter(|_| all).and_then(|turn| self.began_by(turn));
            self.returns.taking = Some(Taking { key: key.to_owned(), first, turn, over: None, back: Vec::new(), asked: Vec::new(), until: Instant::now() + MOST });
            self.one_not_gone();
            if driver.follows() {
                self.out_of_its_prompt(driver);
            }
        }
        // One that is on its way into a prompt at rest may begin a turn yet.
        let begins = self.running.is_none() && self.returns.taking.as_ref().is_some_and(|taking| !taking.asked.is_empty());
        let stopped = if begins { driver.stop(request.flag("hard")) } else { Ok(()) };
        let stopped = stopped.and_then(|()| self.stop(request.flag("hard"), false, driver));
        if stopped.is_ok() && self.stopping.is_some() {
            self.stopper.get_or_insert_with(|| who.clone());
        }
        if again || stopped.is_err() {
            self.returns.taking.take_if(|_| !again);
            return Some(stopped);
        }
        None
    }

    /// One whose files are still being kept, while nothing runs yet: it has
    /// not gone, and does not.
    fn one_not_gone(&mut self) {
        if self.running.is_some() || self.changing.is_some() || self.gated.as_ref().is_none_or(|item| sender(item).is_some()) {
            return;
        }
        let Some(id) = self.gated.take().and_then(|item| item.str("id").map(str::to_owned)) else { return };
        self.user_state(&id, "waiting", None);
        self.returns.taking.iter_mut().for_each(|taking| taking.back.push(id.clone()));
    }

    /// In a Terminal what waits there would go as the next turn, and what is
    /// being typed would begin one, or go into the next.
    fn out_of_its_prompt(&mut self, driver: &mut dyn Driver) {
        let mut back = Vec::new();
        for id in self.not_read_yet() {
            match driver.withdraw(&id) {
                Withdrawn::Done => back.push(id),
                Withdrawn::Asked => self.returns.taking.iter_mut().for_each(|taking| taking.asked.push(id.clone())),
                Withdrawn::No | Withdrawn::Not(_) => {}
            }
        }
        // The last first, each before the one that came after it.
        for id in back.into_iter().rev() {
            self.apply(Event::Unread(id), driver);
        }
    }

    /// Whether what comes back is still being taken: it goes nowhere else.
    pub(super) fn takes_back(&self) -> bool {
        self.returns.taking.is_some()
    }

    /// The message of a person's that began `turn`, right before it.
    pub(super) fn began_by(&self, turn: &str) -> Option<String> {
        let at = *self.ids.get(turn)?;
        let before = self.entries[..at].iter().rev().find(|entry| entry.kind != "note")?;
        let item = self.item(&before.id).filter(|item| before.kind == "user" && item.str("turn").is_none())?;
        sender(&item).is_none().then(|| before.id.clone())
    }

    /// Whether `turn` was stopped with nothing in it but thoughts, or is gone.
    fn nothing_came(&self, turn: &str) -> bool {
        let Some(item) = self.item(turn) else { return true };
        // A message it had not read is none of what came of it.
        let unread = |entry: &Entry| entry.kind == "user" && self.item(&entry.id).is_some_and(|item| unread::is(&item));
        let more = |entry: &Entry| entry.turn.as_deref() == Some(turn) && !matches!(entry.kind.as_str(), "thought" | "note") && !unread(entry);
        let last = self.entries.iter().rev().find(|entry| entry.kind == "turn").is_some_and(|entry| entry.id == turn);
        last && item.str("end") == Some("stopped") && !self.entries.iter().any(more)
    }

    /// The agent gave message `id` back. True where a person asked for it
    /// alone, who has its words now; else it waits in the queue again, and is
    /// the answer to a Stop that waits for such.
    pub(super) fn came_back(&mut self, id: &str) -> bool {
        let keys: Vec<String> = self.returns.wanted.extract_if(.., |wanted| wanted.id == id).map(|wanted| wanted.key).collect();
        self.returns.taking.iter_mut().for_each(|taking| taking.asked.retain(|asked| asked != id));
        if keys.is_empty() {
            self.returns.taking.iter_mut().for_each(|taking| taking.back.push(id.to_owned()));
            return false;
        }
        let words = self.takes_back_out(id).map(|words| words.unwrap_or_else(J::obj));
        for key in keys {
            self.later.tell(&key, words.clone().map_err(Into::into));
        }
        true
    }

    /// It read message `id` before it could give that back.
    pub(super) fn kept_it(&mut self, id: &str) {
        self.returns.taking.iter_mut().for_each(|taking| taking.asked.retain(|asked| asked != id));
        for wanted in self.returns.wanted.extract_if(.., |wanted| wanted.id == id).collect::<Vec<_>>() {
            let why = self.has_it();
            self.later.tell(&wanted.key, Err(why.into()));
        }
    }

    pub(super) fn has_it(&self) -> String {
        format!("{} has it already, so it cannot be taken back.", self.named())
    }

    /// The agent, as a sentence begins with it.
    pub fn named(&self) -> &str {
        self.head.str("name").filter(|name| !name.is_empty()).unwrap_or("The agent")
    }

    /// The agent is asked for message `id`: whoever asked with `key` is
    /// answered as it says.
    pub(super) fn wants_back(&mut self, id: &str, key: &str) {
        if !self.returns.wanted.iter().any(|wanted| wanted.key == key) {
            self.returns.wanted.push(Wanted { id: id.to_owned(), key: key.to_owned(), until: Instant::now() + MOST });
        }
    }

    /// Whoever asked with `keys` is gone.
    pub(super) fn takers_left(&mut self, keys: &[String]) {
        self.returns.taking.take_if(|taking| keys.contains(&taking.key));
        self.returns.wanted.retain(|wanted| !keys.contains(&wanted.key));
    }

    /// When it is to be looked at again.
    pub(super) fn returns_wake(&self) -> Option<Instant> {
        let taking = self.returns.taking.as_ref().map(|taking| taking.over.map_or(taking.until, |over| over + LOOKS));
        self.returns.wanted.iter().map(|wanted| wanted.until).chain(taking).min()
    }

    /// Message `id`, a person's, out of the conversation: its words and files,
    /// for the field. It stays as it is where the disk does not take that it is
    /// gone: it would be there again with the next program.
    pub(super) fn takes_out(&mut self, id: &str) -> Result<Option<J>, String> {
        let Some(item) = self.item(id).filter(|item| item.str("kind") == Some("user")) else { return Ok(None) };
        if self.not_sent(id).is_some() {
            self.put_away(id)?;
        } else {
            self.let_out(&[id.to_owned(), mark_of(id), format!("bypath-{id}")])?;
        }
        if let Some(key) = item.str("key") {
            self.sends.remove(key);
        }
        self.chosen_anew(id);
        self.hold_ends();
        Ok(Some(words_of(&item)))
    }

    /// The same of one that its agent has given back, which goes to it no
    /// more: where it cannot be taken out it stands there as not sent.
    pub(super) fn takes_back_out(&mut self, id: &str) -> Result<Option<J>, String> {
        let words = self.takes_out(id);
        if let Err(why) = &words {
            self.user_state(id, "failed", Some(why));
        }
        words
    }

    /// Whether a Stop has something to stop.
    pub fn can_be_stopped(&self) -> bool {
        self.running.is_some() || self.told.flag("follows") && matches!(self.told.str("phase"), Some("working" | "asking"))
    }

    /// The agent is stopped so that its conversation goes back: what waits
    /// stays for the person's word, and so does what was about to go.
    pub fn stops_to_go_back(&mut self, driver: &mut dyn Driver) -> Result<(), String> {
        if self.running.is_none() && self.changing.is_none()
            && let Some(id) = self.gated.take().and_then(|item| item.str("id").map(str::to_owned))
        {
            self.user_state(&id, "waiting", None);
            self.hold(PAUSED);
        }
        self.stop(false, false, driver).map(drop)
    }

    /// The words of message `id`, where the agent was stopped before it read
    /// it: it goes from the conversation.
    pub fn not_read(&mut self, id: &str) -> Option<Result<J, String>> {
        self.item(id).filter(|item| matches!(item.str("state"), Some("failed" | "waiting")))?;
        let words = self.takes_out(id).transpose()?;
        self.goes_first |= words.is_ok();
        let session = self.head.str("session").filter(|_| self.told.flag("follows")).map(str::to_owned);
        Some(words.map(|words| session.into_iter().fold(words, |words, session| words.with("session", session))))
    }

    /// Answers the Stop that waits for words once its turn is over, and those
    /// that waited too long. Whether the agent went back for it.
    pub fn gives_back(&mut self, driver: &mut dyn Driver) -> bool {
        let now = Instant::now();
        for wanted in self.returns.wanted.extract_if(.., |wanted| now >= wanted.until).collect::<Vec<_>>() {
            let why = format!("{} did not give it back.", self.named());
            self.later.tell(&wanted.key, Err(why.into()));
        }
        let Some(mut taking) = self.returns.taking.take() else { return false };
        let over = taking.asked.is_empty() && taking.turn.as_ref().is_none_or(|turn| self.running.as_ref() != Some(turn));
        if !over && now < taking.until {
            self.returns.taking = Some(taking);
            return false;
        }
        // In a Terminal it stands in the prompt again, which is looked at in a
        // moment, and says of the message that it was not read.
        let first = taking.first.take_if(|_| over);
        let sent = first.as_deref().and_then(|id| self.item(id)).filter(|item| item.str("state") == Some("sent"));
        if driver.follows() && sent.is_some() && taking.turn.as_deref().is_some_and(|turn| self.nothing_came(turn)) && now < *taking.over.get_or_insert(now) + LOOKS {
            taking.first = first;
            self.returns.taking = Some(taking);
            return false;
        }
        let mut went = false;
        let mut words = Vec::new();
        if let Some((id, turn)) = first.zip(taking.turn.as_deref()) {
            let (back, first) = self.first_back(&id, turn, driver);
            went = back;
            self.goes_first |= first.is_some();
            words.extend(first);
        }
        // In the order they were said.
        taking.back.retain(|id| self.item(id).is_some_and(|item| item.str("state") == Some("waiting") && sender(&item).is_none()));
        taking.back.sort_by_key(|id| self.ids.get(id).copied());
        taking.back.dedup();
        for id in taking.back {
            words.extend(self.takes_out(&id).ok().flatten());
        }
        self.later.tell(&taking.key, Ok(together(&words)));
        went
    }

    /// The words of message `id`, which began `turn`, where nothing came of
    /// it: it goes with that, from the agent's conversation too, where that
    /// can. Whether the agent went back.
    fn first_back(&mut self, id: &str, turn: &str, driver: &mut dyn Driver) -> (bool, Option<J>) {
        let state = self.item(id).and_then(|item| item.str("state").map(str::to_owned));
        if state.as_deref() == Some("failed") {
            return (false, self.takes_out(id).ok().flatten());
        }
        // What its Terminal's program did with it is that one's to say.
        if state.is_none() || driver.follows() || !self.nothing_came(turn) {
            return (false, None);
        }
        let may = self.may_go_back(driver).and_then(|()| self.is_still(driver)).and_then(|()| self.back_point(id, driver, false));
        let words = self.item(id).map(|item| words_of(&item));
        let went = may.is_ok_and(|back| {
            let back = Back { silent: true, ..back };
            let went = driver.go_back(&back).is_ok();
            if went {
                self.remove(&back.gone);
                back.message.str("key").and_then(|key| self.sends.remove(key));
            }
            went
        });
        // An agent that does not go back has it in its conversation: it
        // stands there, and its words can be said otherwise.
        (went, words)
    }
}

fn words_of(message: &J) -> J {
    J::obj().with("text", message.str("text").unwrap_or_default()).with("files", J::Arr(message.arr("files").to_vec()))
}

/// The words of several messages as one.
fn together(all: &[J]) -> J {
    if all.is_empty() {
        return J::obj();
    }
    let words: Vec<&str> = all.iter().filter_map(|one| one.str("text")).filter(|text| !text.trim().is_empty()).collect();
    J::obj().with("text", words.join("\n\n")).with("files", J::Arr(all.iter().flat_map(|one| one.arr("files")).cloned().collect()))
}

#[cfg(test)]
mod tests;
