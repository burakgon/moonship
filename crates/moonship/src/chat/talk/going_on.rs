//! Going on when a plan starts anew. A conversation its plan stopped
//! sends "continue" once when the plan resets: where the person asked for
//! it, or where the setting `go-on-at-reset` says so for every one its
//! plan stops. Not if somebody wrote in between, nor while a turn runs.
//!
//! As T3 Code's usage-limit recovery
//! (`apps/server/src/orchestration-v2/usageLimitRecovery.ts`): once for
//! one reset, never for a reset more than a day gone, and a message the
//! person sends takes it off. Kept in the journal's head, so that a chat
//! whose program was replaced meanwhile still goes on.
use super::{J, Talk, js};
use crate::chat::drive::Driver;
use std::time::{Duration, Instant};

/// What is sent at the reset.
pub const WORDS: &str = "continue";
/// How long after the reset it goes: the agent's own clock may be a
/// little behind this computer's.
const AFTER: f64 = 20_000.0;
/// A reset this long gone is not gone on from, as T3 Code's 24 hours.
const LATE: f64 = 86_400_000.0;

/// When the conversation goes on, as ms since 1970, and how many messages
/// of a person it held then.
#[derive(Debug, Default)]
pub struct GoingOn {
    armed: Option<(f64, usize)>,
    /// The reset last told: told again, it arms nothing anew.
    seen: Option<f64>,
    /// The setting as a test fixes it; else as the settings file says.
    fixed: Option<bool>,
}

impl Talk {
    /// How many messages of a person the conversation holds.
    fn written(&self) -> usize {
        self.entries.iter().filter(|e| e.kind == "user").count()
    }

    /// When its plan starts anew, as its agent told it.
    fn resets(&self) -> Option<f64> {
        self.told.get("limit").and_then(|limit| limit.num("until"))
    }

    /// What its journal's head kept of an earlier program's arming.
    pub(super) fn going_kept(&mut self) {
        let kept = self.head.get("goOn").and_then(|on| Some((on.num("at")?, on.num("written")? as usize)));
        self.going.armed = kept.filter(|(_, written)| *written == self.written());
    }

    fn arm(&mut self, at: Option<f64>) {
        let written = self.written();
        self.going.armed = at.map(|at| (at, written));
        let kept = at.map_or(J::Null, |at| J::obj().with("at", at).with("written", written as f64));
        let change = J::obj().with("goOn", kept.clone());
        self.head.set("goOn", kept);
        let _ = self.journal.append(&change.text(), true);
    }

    /// Its agent told a limit: with the setting on, it goes on at the
    /// reset, once for each reset told.
    pub(super) fn limit_told(&mut self) {
        let Some(until) = self.resets() else { return };
        if self.going.seen == Some(until) {
            return;
        }
        self.going.seen = Some(until);
        if self.going.armed.is_none() && self.going.fixed.unwrap_or_else(|| crate::settings::current().go_on) {
            self.arm(Some(until));
        }
    }

    /// `{"do":"go-on","at":"reset"}` arms it for the reset its agent told;
    /// `"off"` takes that off.
    pub(super) fn go_on(&mut self, request: &J) -> Result<J, String> {
        match request.str("at").unwrap_or("reset") {
            "off" => {
                if self.going.armed.is_some() {
                    self.arm(None);
                }
                Ok(J::obj())
            }
            "reset" => {
                let until = self.resets().ok_or("Its agent told no time its plan starts anew: send a message once it has.")?;
                if until + LATE < js::now_ms() {
                    return Err("Its plan started anew more than a day ago: send a message to go on.".into());
                }
                self.arm(Some(until));
                Ok(J::obj().with("at", until))
            }
            other => Err(format!("Go on at the reset or off, not “{other}”.")),
        }
    }

    /// When it goes on, for the program's clock.
    pub(super) fn going_wake(&self) -> Option<Instant> {
        let (at, _) = self.going.armed?;
        let wait = (at + AFTER - js::now_ms()).max(0.0);
        Some(Instant::now() + Duration::from_millis(wait as u64))
    }

    /// Sends "continue" once its time came, unless somebody wrote since
    /// or a turn runs.
    pub(super) fn go_on_if_due(&mut self, driver: &mut dyn Driver) {
        let Some((at, written)) = self.going.armed else { return };
        let now = js::now_ms();
        if written != self.written() || self.running.is_some() || at + LATE < now {
            self.arm(None);
            return;
        }
        if now < at + AFTER {
            return;
        }
        self.arm(None);
        let key = format!("go-on-{}", at as u64);
        let request = J::obj().with("key", key.as_str()).with("text", WORDS);
        let who = super::Who { inside: false, by: String::new() };
        let _ = self.send(&who, &key, &request, driver);
    }

    /// Tells clients that it goes on, and that it can.
    pub(super) fn tell_going(&self, state: &mut J, can: &mut Vec<J>) {
        if self.told.get("limit").is_some_and(|limit| *limit != J::Null) {
            can.push(J::from("go-on"));
        }
        if let Some((at, written)) = self.going.armed
            && written == self.written()
        {
            state.set("goOn", J::obj().with("at", at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Event, Journal, Message, Who};
    use super::*;

    /// A driver that takes every message, and remembers its words.
    #[derive(Default)]
    struct Taker(Vec<String>);

    impl Driver for Taker {
        fn events(&mut self) -> Vec<Event> {
            Vec::new()
        }
        fn send(&mut self, message: &Message) -> Result<bool, String> {
            self.0.push(message.text.to_owned());
            Ok(false)
        }
        fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
            Ok(false)
        }
        fn stop(&mut self, _hard: bool) -> Result<(), String> {
            Ok(())
        }
        fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
            Ok(())
        }
        fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
            Ok(())
        }
        fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
            Ok(())
        }
        fn serves(&mut self, _session: &str) -> bool {
            true
        }
    }

    // An unwanted "continue" sets an agent to work on the person's files:
    // it goes once, and never over a message written meanwhile.
    #[test]
    fn it_goes_on_once_at_the_reset_and_not_after_somebody_wrote() {
        let dir = std::env::temp_dir().join(format!("ms-going-on-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let journal = Journal::create(&dir.join("c.jsonl"), &J::obj().with("agent", "test")).unwrap();
        let mut talk = Talk::with("0123456789abcdef0123456789abcdef", J::obj().with("agent", "test"), journal, Vec::new());
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        let until = js::now_ms() - AFTER - 1.0;
        talk.apply(Event::State(J::obj().with("limit", J::obj().with("until", until))), &mut driver);
        assert!(talk.state().arr("can").iter().any(|c| c.as_str() == Some("go-on")));
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        assert_eq!(talk.state().get("goOn").and_then(|on| on.num("at")), Some(until));
        talk.go_on_if_due(&mut driver);
        talk.go_on_if_due(&mut driver);
        assert_eq!(driver.0, [WORDS], "it did not go on once");
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        let who = Who { inside: false, by: String::new() };
        talk.send(&who, "mine", &J::obj().with("key", "mine").with("text", "Wait"), &mut driver).unwrap();
        talk.go_on_if_due(&mut driver);
        assert_eq!(driver.0, [WORDS, "Wait"], "it went on over a message written meanwhile");
        assert!(talk.state().get("goOn").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
