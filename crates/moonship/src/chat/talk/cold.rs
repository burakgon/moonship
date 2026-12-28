//! A long conversation of Claude's of which nothing is kept at hand any more
//! (0.53): the next message has all of it read again. A client says so where
//! the message is sent, and there one choice is left: the message goes with
//! all of it, or once the conversation is compacted. What was chosen last
//! holds for this chat and for those after it. The message waits in its line
//! while that is done, and goes also where it was not.

use super::{Driver, Duration, Instant, J, Talk, Who, js};
use crate::settings::{self, Choice};

/// So many tokens are much, and so many ms after its last turn nothing of
/// them is kept, where Claude does not tell the moment.
pub(super) const MUCH: f64 = 200_000.0;
const AFTER: f64 = 3_600_000.0;
/// How long it is before the clock is looked at again: it goes on while this
/// computer sleeps, unlike what the program waits by.
pub(super) const LOOKS: f64 = 600_000.0;
/// So long an agent may take before a compacting it was asked for is seen.
const BEGINS: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub(super) struct Cold {
    /// What the conversation holds, while nothing of it is kept.
    tokens: Option<f64>,
    /// Whether it is compacted first: as chosen here, else as the settings
    /// said when it was asked for.
    first: Option<bool>,
    /// It is compacted for the messages that wait: the key it was asked by,
    /// and until when that is waited for.
    under_way: Option<(String, Instant)>,
    keys: u64,
}

impl Cold {
    pub(super) fn wake(&self) -> Option<Instant> {
        self.under_way.as_ref().map(|(_, until)| *until)
    }

    /// Whether the messages wait for it.
    pub(super) fn compacts(&self) -> bool {
        self.under_way.is_some()
    }

    /// The turn is over in which it was compacted, however it ended: whether
    /// one was.
    pub(super) fn over(&mut self) -> bool {
        self.under_way.take().is_some()
    }
}

impl Talk {
    /// Looks whether the conversation is long and nothing of it is kept, and
    /// when that has to be looked at again.
    pub(super) fn look_if_cold(&mut self) {
        self.cools = None;
        self.cold.tokens = self.goes_cold();
        if self.cold.tokens.is_some() && self.cold.first.is_none() {
            self.cold.first = Some(settings::current().chosen.on(Choice::First));
        }
    }

    fn goes_cold(&mut self) -> Option<f64> {
        if self.helper || self.running.is_some() || self.phase() != "quiet" || !self.lined().is_empty() || !self.compacts() || self.head.str("agent") != Some("claude") {
            return None;
        }
        let context = self.told.get("context")?;
        let (holds, kept) = (context.num("used").filter(|used| *used >= MUCH)?, context.num("kept"));
        let last = self.entries.iter().rfind(|entry| entry.kind == "turn" || entry.kind == "user" && entry.turn.is_none()).filter(|entry| entry.kind == "turn")?.id.clone();
        let item = self.item(&last).filter(|item| item.get("end").is_some())?;
        let left = kept.map_or_else(|| Some(item.num("began")? + item.num("ms")? + AFTER), Some)? - js::now_ms();
        if left > 0.0 {
            self.cools = Some(Instant::now() + Duration::from_millis(left.min(LOOKS) as u64));
            return None;
        }
        Some(holds)
    }

    /// What a client is told of it.
    pub(super) fn tell_cold(&self, state: &mut J, can: &mut Vec<J>) {
        let Some(tokens) = self.cold.tokens else { return };
        let cold = J::obj().with("tokens", tokens);
        state.set("cold", if self.cold.first == Some(true) { cold.with("first", true) } else { cold });
        can.push(J::from("shorten"));
    }

    /// `{"do":"shorten","first":true}`: its person chooses.
    pub(super) fn shorten(&mut self, who: &Who, request: &J) -> Result<J, String> {
        if who.inside {
            return Err("Moonship cannot tell a person from a program inside a Terminal, so nothing there can choose this.".into());
        }
        let Some(J::Bool(first)) = request.get("first").cloned() else { return Err("Say whether it is compacted first.".into()) };
        self.cold.first = Some(first);
        #[cfg(not(test))]
        std::thread::spawn(move || settings::path().map(|path| settings::write_setting(&path, Choice::First.name(), if first { "on" } else { "off" })));
        Ok(J::obj())
    }

    /// Has the conversation compacted before the message of `request` goes,
    /// where that was chosen: whether the message waits for it. A command is
    /// the agent's own, and one that begins anew takes nothing along.
    pub(super) fn shortens_first(&mut self, request: &J, driver: &mut dyn Driver) -> bool {
        if self.cold.first != Some(true) || self.goes_cold().is_none() || self.held.is_some() || driver.blocked() && !driver.asleep() {
            return false;
        }
        let words = request.str("text").unwrap_or_default().trim_start();
        if request.flag("anew") || words.starts_with(['/', '!']) {
            return false;
        }
        self.cold.keys += 1;
        let key = format!("cold-{}", self.cold.keys);
        let asks = J::obj().with("do", "compact");
        let begun = if driver.takes_a_moment("compact") { driver.asks(&key, "compact", &asks).map(drop) } else { driver.control("compact", &asks) };
        if begun.is_ok() {
            self.cold.tokens = None;
            self.cold.under_way = Some((key, Instant::now() + BEGINS));
        }
        begun.is_ok()
    }

    /// Whether the answer to `key` was that it is compacted, which nobody else
    /// waits for. Where it cannot be, the message goes all the same.
    pub(super) fn cold_came(&mut self, key: &str, begun: bool) -> bool {
        let ours = self.cold.under_way.as_ref().is_some_and(|(asked, _)| asked == key);
        if ours && !begun {
            self.cold.under_way = None;
        }
        ours
    }

    /// Nothing came of it, and nothing is under way.
    pub(super) fn cold_tick(&mut self, now: Instant) {
        let busy = self.running.is_some() || self.phase() != "quiet";
        if let Some((_, until)) = self.cold.under_way.as_mut().filter(|(_, until)| now >= *until) {
            if busy {
                *until = now + BEGINS;
            } else {
                self.cold.under_way = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::super::Event;
    use super::*;

    const HOUR: f64 = 3_600_000.0;

    fn left(agent: &str, used: f64, ago: f64, kept: Option<f64>) -> (Tried, Taker) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let mut t = talk(&format!("cold-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let mut d = Taker::default();
        d.turns = true;
        t.cold.first = Some(false);
        t.head.set("agent", agent);
        t.told.set("can", J::Arr(vec!["compact".into()]));
        let context = J::obj().with("used", used).with("of", 1_000_000.0);
        t.told.set("context", kept.iter().fold(context, |context, until| context.with("kept", js::now_ms() + until)));
        t.put(J::obj().with("id", "t1").with("kind", "turn").with("began", js::now_ms() - ago - 5000.0).with("ms", 5000.0).with("end", "done"));
        t.publish_state();
        (t, d)
    }

    fn told(t: &Talk) -> Option<String> {
        t.state().get("cold").map(J::text)
    }

    #[test]
    fn a_long_conversation_of_which_nothing_is_kept_says_so_and_leaves_no_note() {
        for (agent, used, ago, kept, says, looks) in [
            ("claude", 549_000.0, 2.0 * HOUR, None, true, false),
            ("claude", 549_000.0, HOUR / 2.0, None, false, true),
            // Claude tells the moment itself.
            ("claude", 549_000.0, HOUR / 2.0, Some(-1000.0), true, false),
            ("claude", 549_000.0, 2.0 * HOUR, Some(60_000.0), false, true),
            ("claude", 90_000.0, 2.0 * HOUR, None, false, false),
            ("codex", 549_000.0, 2.0 * HOUR, None, false, false),
        ] {
            let (t, _) = left(agent, used, ago, kept);
            let can = t.state().arr("can").iter().any(|can| can.as_str() == Some("shorten"));
            assert_eq!((told(&t).as_deref(), can, t.cools.is_some()), (says.then_some(r#"{"tokens":549000}"#), says, looks), "{agent} {used} {ago}");
            assert!(t.recent(9).iter().all(|item| item.str("kind") != Some("note")));
        }
    }

    #[test]
    fn a_message_goes_with_all_of_it_until_its_person_chose_to_have_it_compacted_first() {
        let (mut t, mut d) = left("claude", 549_000.0, 2.0 * HOUR, None);
        assert!(t.request(&person(), &request(r#"{"key":"k1","do":"shorten","first":true}"#), &mut d).contains(r#""ok":true"#));
        t.publish_state();
        assert_eq!(told(&t).as_deref(), Some(r#"{"tokens":549000,"first":true}"#));
        t.request(&person(), &request(r#"{"key":"k2","do":"send","text":"Go on"}"#), &mut d);
        assert_eq!((d.told_to.len(), d.sent.len(), t.queue().len()), (1, 0, 1));
        // What is said meanwhile comes after it.
        t.request(&person(), &request(r#"{"key":"k3","do":"send","text":"And the tests"}"#), &mut d);
        t.next(&mut d);
        assert!(d.sent.is_empty());
        // It goes also where the compacting failed.
        t.apply(Event::Set(request(r#"{"id":"t2","kind":"turn","began":1}"#)), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        assert_eq!((d.sent.first().map(String::as_str), t.held.clone()), (Some("Go on"), None));
        let (mut t, mut d) = left("claude", 549_000.0, 2.0 * HOUR, None);
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Go on"}"#), &mut d);
        assert_eq!((d.told_to.len(), d.sent.len()), (0, 1));
    }

    #[test]
    fn a_command_goes_as_it_is_and_so_does_a_message_where_nothing_came_of_the_compacting() {
        let (mut t, mut d) = left("claude", 549_000.0, 2.0 * HOUR, None);
        t.cold.first = Some(true);
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"/compact the tests"}"#), &mut d);
        assert_eq!((d.told_to.len(), d.sent.len()), (0, 1));
        let (mut t, mut d) = left("claude", 549_000.0, 2.0 * HOUR, None);
        t.cold.first = Some(true);
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Go on"}"#), &mut d);
        assert!(d.sent.is_empty() && t.wake().is_some());
        t.tick(Instant::now() + BEGINS + BEGINS);
        t.next(&mut d);
        assert_eq!(d.sent, ["Go on"]);
    }
}
