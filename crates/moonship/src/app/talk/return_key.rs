//! What the key that sends does besides. With nothing written it sends what
//! is held, or goes on with a turn that broke off, as the buttons for these
//! do. With ⌥ and ⌘ it sends what is written and leads on to the next waiting
//! agent.

use super::sending;
use super::view::{Talk, Want};
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// The action of a note with which a turn that broke off goes on.
const CARRY_ON: &str = "carry-on";
/// How far back that note is looked for: it stands at the end.
const LOOKS: usize = 24;
/// For how long after a message went the key means nothing else: the second of
/// two presses was meant for that message.
const AFTER: Duration = Duration::from_secs(1);

/// What Return goes on with where nothing is written.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum GoesOn {
    /// What waits, and is held.
    Held,
    /// A turn that broke off, by the note that says so, and the note's action.
    Turn { note: String, name: String },
}

impl Talk {
    /// What Return goes on with now. Nothing while words or a card stand
    /// there, while the agent works, or while something of the kind is on its
    /// way.
    pub(super) fn goes_on(&self) -> Option<GoesOn> {
        let on_its_way = || self.asked.iter().any(|(_, request)| matches!(request.str("do"), Some("send" | "go" | "act" | "now")));
        if !self.composer.empty() || self.composer.editing.is_some() || self.open_ask().is_some() || self.working() || on_its_way() {
            return None;
        }
        if self.conv.held().is_some() && !self.queued().is_empty() {
            return Some(GoesOn::Held);
        }
        self.conv.items.iter().rev().take(LOOKS).take_while(|item| item.kind != "user").find_map(|item| {
            let offers = item.j.get("action").into_iter().chain(item.j.arr("actions")).find(|action| action.str("id") == Some(CARRY_ON))?;
            Some(GoesOn::Turn { note: item.id.clone(), name: offers.str("name").unwrap_or("Continue").to_owned() })
        })
    }

    /// Goes on as Return in the empty field asks; whether there was anything
    /// to go on with. The second press of a double one does nothing.
    pub(super) fn return_goes_on(&mut self) -> bool {
        let Some(goes) = self.goes_on() else { return false };
        if self.went.is_some_and(|at| at.elapsed() < AFTER) {
            return true;
        }
        self.went = Some(Instant::now());
        self.ask(match goes {
            GoesOn::Held => J::obj().with("do", "go"),
            GoesOn::Turn { note, .. } => J::obj().with("do", "act").with("id", note).with("action", CARRY_ON),
        });
        self.has_sent();
        true
    }

    /// The sign of the key that sends here now, as a button has it.
    pub(super) fn send_sign(&self) -> &'static str {
        sending::key_signed(sending::held_in(&self.composer.editor))
    }

    /// Sends what is written as the key that sends does, over an approval
    /// with its no or to wait its turn, and over a question as its answer, and
    /// leads on to the next waiting agent once it went, or is on its way with
    /// its files. What only leads on to the next question goes nowhere.
    pub(super) fn send_onward(&mut self) {
        // What is being said is part of it.
        if self.words_first(super::said::Asked::Onward) {
            return;
        }
        let went = if self.question_shown() {
            self.goes_over_question()
        } else if self.composer.empty() {
            return;
        } else if self.behind_the_card() || self.instead() {
            self.composer.empty()
        } else {
            let adds = self.return_adds() || !self.working();
            self.send(!adds)
        };
        if went || self.composer.once.is_some() {
            self.wants.push(Want::Onward);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears, tells};
    use super::super::sending::pressed;
    use super::*;

    const NOTE: &str = r#"{"set":[{"id":"u1","kind":"user","text":"Mend the parser","state":"sent"},{"id":"t1","kind":"turn","end":"failed"},{"id":"n1","kind":"note","turn":"t1","tone":"warn","text":"Claude is overloaded right now.","action":{"id":"carry-on","name":"Continue"}}]}"#;

    /// What was asked, without the keys.
    fn asked(talk: &Talk) -> Vec<String> {
        talk.asked
            .iter()
            .map(|(_, request)| {
                let mut request = request.clone();
                request.remove("key");
                request.text()
            })
            .collect()
    }

    /// Return with nothing written goes on with a turn that broke off, once;
    /// words, a card, and what was sent a moment ago have the key first.
    #[test]
    fn return_in_the_empty_field_goes_on_with_a_turn_that_broke_off() {
        let mut talk = chat();
        assert!(!talk.return_goes_on() && talk.asked.is_empty());
        hears(&mut talk, &[NOTE.into()]);
        assert_eq!(talk.goes_on(), Some(GoesOn::Turn { note: "n1".into(), name: "Continue".into() }));
        talk.composer.set("and the lexer");
        assert_eq!(talk.goes_on(), None);
        talk.composer.set("");
        hears(&mut talk, &tells("a1", r#""of":"allow","title":"Run this?","code":"ls","choices":[]"#, "open"));
        assert_eq!(talk.goes_on(), None);
        hears(&mut talk, &tells("a1", r#""of":"allow","title":"Run this?","code":"ls","choices":[]"#, "done"));
        // The second of two presses was for the message before.
        talk.went = Some(Instant::now());
        assert!(talk.return_goes_on() && talk.asked.is_empty());
        talk.went = None;
        assert!(talk.return_goes_on());
        assert_eq!(asked(&talk), [r#"{"do":"act","id":"n1","action":"carry-on"}"#]);
        assert!(!talk.return_goes_on() && talk.asked.len() == 1);
        // Nothing of a turn before the last words.
        let mut talk = chat();
        hears(&mut talk, &[NOTE.into(), r#"{"set":[{"id":"u2","kind":"user","text":"Leave it","state":"sent"}]}"#.into()]);
        assert_eq!(talk.goes_on(), None);
    }

    /// What was held goes by it too, and not where the chat waits for a folder
    /// or for the person.
    #[test]
    fn return_in_the_empty_field_sends_what_is_held() {
        let waits = |held: &str| {
            let mut talk = chat();
            hears(&mut talk, &[r#"{"set":[{"id":"w1","kind":"user","text":"List the issues","state":"waiting"}]}"#.into(), format!(r#"{{"state":{{"can":["queue"],"held":"{held}","queue":["w1"]}}}}"#)]);
            talk
        };
        for held in ["clone", "edit", "trust", "folder"] {
            assert_eq!(waits(held).goes_on(), None, "{held}");
        }
        let mut talk = waits("The last turn failed.");
        assert!(talk.return_goes_on());
        assert_eq!(asked(&talk), [r#"{"do":"go"}"#]);
    }

    /// Return with ⌥ and ⌘ sends and leads on; where nothing went nothing
    /// moves.
    #[test]
    fn a_message_sent_onward_asks_the_window_to_go_on() {
        let onward = |talk: &Talk| talk.wants.iter().filter(|want| matches!(want, Want::Onward)).count();
        let mut talk = chat();
        talk.send_onward();
        assert_eq!((onward(&talk), talk.asked.len()), (0, 0));
        talk.composer.set("Look at the bench");
        talk.send_onward();
        assert_eq!((onward(&talk), talk.composer.text()), (1, ""));
        assert!(asked(&talk)[0].starts_with(r#"{"do":"send","text":"Look at the bench""#), "{:?}", asked(&talk));
        // Over an approval they are its no, and it leads on as well.
        let mut talk = chat();
        hears(&mut talk, &tells("a1", r#""of":"allow","title":"Run this?","code":"ls","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]"#, "open"));
        talk.composer.set("Only the cache");
        talk.send_onward();
        assert_eq!((onward(&talk), talk.composer.text()), (1, ""));
        assert_eq!(asked(&talk), [r#"{"do":"answer","ask":"a1","choice":"no","words":"Only the cache"}"#]);
        assert!(sending::sends(&pressed(0x24, 0), false));
    }
}
