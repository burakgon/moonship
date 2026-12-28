//! What a turn of a chat with Claude Code waits for: the goal that is to hold
//! before it ends ([`goal`]), and an answer that does not come
//! ([`silence`]).
use super::{Claude, Event};
use crate::chat::drive::goal::{self, Goal};
use crate::chat::drive::silence;
use crate::chat::js::{J, now_ms};
use std::time::Instant;

#[derive(Debug, Default)]
pub(super) struct Awaited {
    goal: Option<Goal>,
    /// Whether the record was read for one that was set before.
    looked: bool,
    /// When Claude Code said something last, and whether it is told that
    /// nothing came since.
    heard: Option<Instant>,
    told: Option<String>,
}

impl Claude {
    /// Somebody looks, for the first time: a goal goes on with its
    /// conversation.
    pub(super) fn goal_of_before(&mut self) {
        if !std::mem::replace(&mut self.awaited.looked, true)
            && self.begun
            && let Some(record) = super::transcript(&self.session)
        {
            self.goal_is(goal::at_the_end(None, &record).filter(|goal| !goal.is_met()));
        }
    }

    fn goal_is(&mut self, goal: Option<Goal>) {
        if goal != self.awaited.goal {
            self.events.push(Event::State(J::obj().with("goal", goal.as_ref().map_or(J::Null, Goal::state))));
            self.awaited.goal = goal;
        }
    }

    /// Another message goes: one that was met is of before.
    pub(super) fn goal_goes_on(&mut self) {
        let goal = self.awaited.goal.clone().filter(|goal| !goal.is_met());
        self.goal_is(goal);
    }

    /// Another conversation begins.
    pub(super) fn no_goal(&mut self) {
        self.awaited.looked = true;
        self.goal_is(None);
    }

    /// A line of the person's as Claude Code took it, or its own that the goal
    /// does not hold yet.
    pub(super) fn heard_of_goal(&mut self, frame: &J) {
        let words = frame.get("message").and_then(|message| message.str("content").map(str::to_owned).or_else(|| message.arr("content").first()?.str("text").map(str::to_owned))).unwrap_or_default();
        let marked = |met: bool, text: &str| J::obj().with("type", goal::STATUS).with("sentinel", true).with("met", met).with("condition", text);
        let mut goal = self.awaited.goal.clone();
        if frame.flag("goal_not_met") {
            let Some((text, why)) = words.split_once("[").and_then(|(_, rest)| rest.split_once("]: ")) else { return };
            let unmet = J::obj().with("type", goal::STATUS).with("met", false).with("condition", text).with("reason", why);
            goal::heard(&mut goal, &unmet, now_ms());
        } else if let Some(given) = words.strip_prefix("<command-name>/goal</command-name>").and_then(|rest| rest.split_once("<command-args>")?.1.split_once("</command-args>")) {
            let given = given.0.trim();
            if given.is_empty() {
                return;
            }
            let ends = matches!(given, "clear" | "stop" | "off" | "reset" | "none" | "cancel");
            goal::heard(&mut goal, &marked(ends, given), now_ms());
        } else {
            return;
        }
        self.goal_is(goal);
    }

    /// That it does not hold yet, where Claude Code's `words` say so.
    pub(super) fn goal_not_yet(&self, words: &str) -> Option<String> {
        self.awaited.goal.as_ref().filter(|goal| !goal.is_met())?.not_yet(words)
    }

    /// A turn ended: only the record says that a goal was met.
    pub(super) fn goal_at_the_end(&mut self) {
        if self.awaited.goal.as_ref().is_some_and(|goal| !goal.is_met())
            && let Some(record) = super::transcript(&self.session)
        {
            self.goal_is(goal::at_the_end(self.awaited.goal.clone(), &record));
        }
    }

    /// Claude Code said something.
    pub(super) fn heard_from(&mut self) {
        self.awaited.heard = Some(Instant::now());
        if self.awaited.told.take().is_some() {
            self.events.push(Event::State(J::obj().with("doing", J::Null)));
        }
    }

    /// Since when it waits for the model, and for nothing else.
    fn waits_since(&self) -> Option<Instant> {
        let busy = self.compacting || self.retries || !self.asks.is_empty() || self.tools.keys().any(|id| !self.behind.contains_key(id));
        self.awaited.heard.filter(|_| self.working && self.ready && self.process.is_some() && !busy)
    }

    pub(super) fn silence_wake(&self) -> Option<Instant> {
        Some(silence::wake(self.waits_since()?, Instant::now()))
    }

    pub(super) fn silence_tick(&mut self, now: Instant) {
        let says = self.waits_since().and_then(|since| silence::says(since, now));
        if let Some(says) = says.filter(|says| self.awaited.told.as_ref() != Some(says)) {
            self.events.push(Event::State(J::obj().with("doing", says.as_str())));
            self.awaited.told = Some(says);
        }
    }

    #[cfg(test)]
    pub(super) fn nothing_since(&mut self, since: Instant) {
        self.awaited.heard = Some(since);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::Driver;
    use std::time::Duration;

    fn states(claude: &mut Claude, name: &str) -> Vec<String> {
        claude.events().into_iter().filter_map(|event| if let Event::State(state) = event { state.get(name).map(J::text) } else { None }).collect()
    }

    #[test]
    fn a_goal_is_told_as_it_is_set_not_met_and_ended() {
        let mut claude = Claude::new("c1", "/tmp", "s1", None, None, None);
        let took = |args: &str| format!(r#"{{"type":"user","isReplay":true,"uuid":"u","message":{{"role":"user","content":"<command-name>/goal</command-name>\n<command-message>goal</command-message>\n<command-args>{args}</command-args>"}}}}"#);
        claude.frame(&took("every test passes"));
        assert!(states(&mut claude, "goal")[0].starts_with(r#"{"text":"every test passes","since":"#));
        claude.frame(r#"{"type":"user","isSynthetic":true,"goal_not_met":true,"message":{"role":"user","content":[{"type":"text","text":"Stop hook feedback:\n[every test passes]: Two fail."}]}}"#);
        assert!(states(&mut claude, "goal")[0].ends_with(r#""checks":1,"why":"Two fail."}"#));
        claude.frame(&took("clear"));
        assert_eq!(states(&mut claude, "goal"), ["null"]);
        claude.frame(r#"{"type":"user","isReplay":true,"uuid":"u","message":{"role":"user","content":"What is a goal?"}}"#);
        assert!(states(&mut claude, "goal").is_empty());
    }

    #[test]
    fn an_answer_that_does_not_come_is_said_and_no_more_once_it_does() {
        let mut claude = Claude::new("c1", "/tmp", "s1", None, None, None);
        (claude.working, claude.ready) = (true, true);
        let since = Instant::now().checked_sub(Duration::from_secs(700)).unwrap();
        claude.nothing_since(since);
        // Nobody runs that could be waited for.
        claude.silence_tick(Instant::now());
        assert!(states(&mut claude, "doing").is_empty() && claude.silence_wake().is_none());
        claude.awaited.told = Some("No answer for 10 minutes".into());
        claude.heard_from();
        assert_eq!(states(&mut claude, "doing"), ["null"]);
    }
}
