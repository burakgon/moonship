//! `/plan` with words after it: they go once the chat's program has said that
//! the agent plans. In a Terminal it takes a while to, and while it works it
//! does not: words sent right behind the choice would be worked on as they
//! stand, and files changed at once. What is sent meanwhile goes after them.

use super::chips;
use super::sent::{LOST, not_sent};
use super::view::Talk;
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long the program's answer is waited for: longer than the program
/// waits for an agent in its Terminal.
const ANSWERS: Duration = Duration::from_secs(20);
/// After how long it is said that it is waited for: a chat of its own
/// answers at once.
const SAYS: Duration = Duration::from_millis(400);

/// What waits for the agent to plan.
#[derive(Debug)]
pub(super) struct Planning {
    /// The request that has it plan, by its key.
    asked: String,
    since: Instant,
    /// Whether it is said over the field that it is waited for.
    said: bool,
    /// The line as it was typed, until its words are among `behind`.
    typed: Option<J>,
    /// The messages, each as it is asked for then, with its key.
    behind: Vec<(String, J)>,
}

impl Talk {
    /// Has the agent plan by its mode `plan`, and sends `words` once it does;
    /// `typed` is the line they were typed in. Whether a message goes.
    pub(super) fn plan(&mut self, plan: &str, words: &str, typed: J, after: bool) -> bool {
        if self.planning.is_none() {
            let asked = self.choose("mode", plan);
            self.planning = Some(Planning { asked, since: Instant::now(), said: false, typed: None, behind: vec![] });
            for wait in [SAYS, ANSWERS] {
                self.waker.wake_after(wait + Duration::from_millis(5));
            }
        }
        if let Some(planning) = &mut self.planning {
            planning.typed = Some(typed);
        }
        self.composer.set(words);
        let goes = self.send(after);
        // Words that are a command themselves ran, or say why they do not.
        if let Some(planning) = &mut self.planning {
            planning.typed = None;
        }
        self.planning.take_if(|planning| planning.behind.is_empty());
        goes
    }

    /// Asks the program to take a message, after what waits for the agent to
    /// plan: its key.
    pub(super) fn ask_in_turn(&mut self, request: J) -> String {
        let key = self.new_key();
        let request = self.addressed(&key, request);
        match &mut self.planning {
            Some(planning) => planning.behind.push((key.clone(), request)),
            None => self.say(key.clone(), request),
        }
        key
    }

    /// The request with `key` that waits for the agent to plan, and the line
    /// it was typed in where that says more than its words.
    pub(super) fn waits_to_plan(&mut self, key: &str) -> Option<(J, Option<J>)> {
        let planning = self.planning.as_mut()?;
        let request = planning.behind.iter().find(|(k, _)| k == key)?.1.clone();
        Some((request, planning.typed.take()))
    }

    /// The program's answer to the request with `key`, or its `error`, where
    /// that was to have the agent plan. Whether it was.
    pub(super) fn plans(&mut self, key: &str, error: Option<&str>) -> bool {
        let Some(planning) = self.planning.take_if(|planning| planning.asked == key) else { return false };
        match error {
            Some(why) => self.not_planned(&planning, why, &format!("Your message was not sent: {why}")),
            None => planning.behind.into_iter().for_each(|(key, request)| self.say(key, request)),
        }
        true
    }

    /// The connection is gone: whether the agent plans is not known.
    pub(super) fn lost_planning(&mut self) {
        self.gives_up_planning(LOST);
    }

    /// A step of the wait at its time; whether to draw.
    pub(super) fn planning_tick(&mut self) -> bool {
        let Some(planning) = &mut self.planning else { return false };
        let waited = planning.since.elapsed();
        if waited >= ANSWERS {
            self.gives_up_planning("the chat did not answer.");
            return true;
        }
        waited >= SAYS && !std::mem::replace(&mut planning.said, true)
    }

    /// Whether the wait is said over the field.
    pub(super) fn planning_said(&self) -> bool {
        self.planning.as_ref().is_some_and(|planning| planning.said)
    }

    fn gives_up_planning(&mut self, why: &str) {
        let Some(planning) = self.planning.take() else { return };
        // Not asked again, and an answer that comes yet is nobody's.
        self.asked.retain(|(key, _)| *key != planning.asked);
        let why = not_sent(why);
        self.not_planned(&planning, &why, &why);
    }

    /// The agent does not plan: what waited for it is in the field again, as
    /// it was typed, with `why`, and none of it goes by itself.
    fn not_planned(&mut self, planning: &Planning, why: &str, on_the_card: &str) {
        let sent: Vec<J> = planning.behind.iter().filter_map(|(key, _)| self.composer.answered(key)).map(|sent| sent.draft).collect();
        let all = sent.iter().fold(J::obj(), |all, draft| chips::together(&all, draft));
        self.did_not_go(why.to_owned(), on_the_card, Some(&all));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{ANSWERS, SAYS};
    use super::super::asking::tests::heard::{chat, hears, refused};
    use super::super::composer::Composer;
    use super::super::line::Heard;
    use super::super::view::Talk;
    use crate::chat::js::J;
    use crate::chat::open::Offer;
    use std::time::Instant;

    const MODES: &str = r#"{"id":"default","access":"ask"},{"id":"acceptEdits","access":"edits"},{"id":"plan","plan":true}"#;

    /// A folder for the drafts of one test, gone with it.
    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(of: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("ms-planning-{of}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Folder(folder)
        }

        fn composer(&self) -> Composer {
            Composer::kept_in(&self.0, "c0ffee")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The state of an agent that has `modes` and accepts edits now.
    fn state(modes: &str, phase: &str) -> String {
        format!(r#"{{"state":{{"phase":"{phase}","options":[{{"id":"mode","value":"acceptEdits","choices":[{modes}]}}]}}}}"#)
    }

    /// Its chat.
    fn edits(folder: &Folder, modes: &str) -> Talk {
        let mut talk = chat();
        talk.composer = folder.composer();
        hears(&mut talk, &[state(modes, "quiet")]);
        talk
    }

    fn sends(talk: &mut Talk, line: &str) {
        talk.composer.set(line);
        talk.send(false);
        assert!(talk.composer.empty(), "{:?}", talk.composer.text());
    }

    /// What was asked of the program and is not answered: what for, with
    /// which words or value.
    fn asked(talk: &Talk) -> Vec<(&str, &str)> {
        talk.asked.iter().map(|(_, request)| (request.str("do").unwrap(), request.str("text").or(request.str("value")).unwrap_or_default())).filter(|(what, _)| *what != "draft").collect()
    }

    fn key(talk: &Talk, what: &str) -> String {
        talk.asked.iter().find(|(_, request)| request.str("do") == Some(what)).unwrap().0.clone()
    }

    /// The words wait for the program's answer, and what is sent meanwhile
    /// waits behind them: each goes once.
    #[test]
    fn words_to_plan_go_once_the_agent_plans_and_what_is_sent_meanwhile_after_them() {
        let folder = Folder::new("goes");
        let mut talk = edits(&folder, MODES);
        sends(&mut talk, "/plan fix the tests");
        assert_eq!(asked(&talk), [("option", "plan")]);
        // Return once more, with nothing in the field, sends nothing.
        talk.send(false);
        sends(&mut talk, "and the docs");
        talk.composer.set("half a thought");
        assert_eq!(asked(&talk), [("option", "plan")]);
        // Closed before the answer, the window has them for the next.
        let kept: Vec<String> = folder.composer().in_flight.iter().map(|sent| sent.draft.str("text").unwrap().to_owned()).collect();
        assert_eq!(kept, ["/plan fix the tests", "and the docs"]);
        let option = key(&talk, "option");
        hears(&mut talk, &[format!(r#"{{"re":"{option}","ok":true}}"#)]);
        assert_eq!(asked(&talk), [("send", "fix the tests"), ("send", "and the docs")]);
        assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("half a thought", None));
        for _ in 0..2 {
            let send = key(&talk, "send");
            hears(&mut talk, &[format!(r#"{{"re":"{send}","ok":true,"id":"i1"}}"#)]);
        }
        assert!(asked(&talk).is_empty() && folder.composer().in_flight.is_empty());
        // What is sent from now on goes at once.
        sends(&mut talk, "then this");
        assert_eq!(asked(&talk), [("send", "then this")]);
    }

    /// A second line to plan while the first waits asks for nothing more, and
    /// goes after it.
    #[test]
    fn a_second_line_to_plan_waits_with_the_first() {
        let folder = Folder::new("second");
        let mut talk = edits(&folder, MODES);
        sends(&mut talk, "/plan fix the tests");
        sends(&mut talk, "/plan then the docs");
        assert_eq!(asked(&talk), [("option", "plan")]);
        let option = key(&talk, "option");
        hears(&mut talk, &[refused(&option, "It works now: stop it first.")]);
        assert_eq!(talk.composer.text(), "/plan fix the tests\n\n/plan then the docs");
        talk.composer.clear();
        sends(&mut talk, "/plan fix the tests");
        sends(&mut talk, "/plan then the docs");
        let option = key(&talk, "option");
        hears(&mut talk, &[format!(r#"{{"re":"{option}","ok":true}}"#)]);
        assert_eq!(asked(&talk), [("send", "fix the tests"), ("send", "then the docs")]);
    }

    /// A Terminal's agent takes a while: it is said what is waited for, and
    /// where no answer comes the line is in the field again.
    #[test]
    fn the_wait_for_planning_is_said_and_has_an_end() {
        let folder = Folder::new("waits");
        let mut talk = edits(&folder, MODES);
        sends(&mut talk, "/plan fix the tests");
        assert!(!talk.poll() && talk.changing_words().is_none(), "a chat of its own answers at once");
        let ago = |talk: &mut Talk, time| talk.planning.as_mut().unwrap().since = Instant::now().checked_sub(time).unwrap();
        ago(&mut talk, SAYS);
        assert!(talk.poll() && !talk.poll());
        assert_eq!(talk.changing_words(), Some("Turning on Plan First…"));
        let option = key(&talk, "option");
        ago(&mut talk, ANSWERS);
        assert!(talk.poll() && talk.changing_words().is_none());
        assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("/plan fix the tests", Some("What you wrote was not sent: the chat did not answer.")));
        hears(&mut talk, &[format!(r#"{{"re":"{option}","ok":true}}"#)]);
        assert!(asked(&talk).is_empty(), "{:?}", asked(&talk));
    }

    /// Refused, or with no connection: all is in the field again, the line as
    /// it was typed, with why, and none of it goes by itself later.
    #[test]
    fn where_planning_does_not_come_the_line_is_in_the_field_as_it_was_typed() {
        for how in ["refused", "lost", "lost before"] {
            let folder = Folder::new(&how.replace(' ', "-"));
            let mut talk = edits(&folder, MODES);
            let lost = |talk: &mut Talk| talk.hear(vec![Heard::Lost("The connection to the chat was lost.".into())]);
            let mut whole = "/plan fix the tests";
            if how == "lost before" {
                lost(&mut talk);
                talk.composer.set("/plan fix the tests");
                talk.send(false);
            } else {
                sends(&mut talk, "/plan fix the tests");
                sends(&mut talk, "and the docs");
                talk.composer.set("half a thought");
                whole = "/plan fix the tests\n\nand the docs\n\nhalf a thought";
            }
            let option = talk.asked.iter().find(|(_, request)| request.str("do") == Some("option")).map(|(key, _)| key.clone());
            let why = match how {
                "refused" => {
                    hears(&mut talk, &[refused(option.as_deref().unwrap(), "It works now: stop it first.").replace('}', r#","offer":"terminal"}"#)]);
                    assert_eq!(talk.offer(), Some(Offer::Terminal));
                    "It works now: stop it first."
                }
                _ => {
                    if how == "lost" {
                        lost(&mut talk);
                    }
                    "What you wrote was not sent: the connection to the chat was lost before it got there."
                }
            };
            assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), (whole, Some(why)), "{how}");
            // Nothing is asked again on the next connection, and an answer
            // that comes all the same sends nothing.
            talk.hear(vec![Heard::Open]);
            if let Some(option) = option {
                hears(&mut talk, &[format!(r#"{{"re":"{option}","ok":true}}"#)]);
            }
            assert!(asked(&talk).is_empty() && folder.composer().in_flight.is_empty(), "{how}: {:?}", asked(&talk));
        }
    }

    /// Codex takes its mode with the next turn it starts: words into the one
    /// that runs would not be planned.
    #[test]
    fn words_to_plan_wait_for_the_turn_that_runs_where_only_the_next_is_planned() {
        for (agent, when) in [("codex", "after"), ("claude", "now")] {
            let folder = Folder::new(agent);
            let mut talk = edits(&folder, MODES);
            talk.conv.hello = J::obj().with("agent", agent);
            hears(&mut talk, &[r#"{"set":[{"id":"t1","kind":"turn","at":1,"began":1}]}"#.into(), state(MODES, "working")]);
            assert!(talk.working());
            sends(&mut talk, "/plan fix the tests");
            let option = key(&talk, "option");
            hears(&mut talk, &[format!(r#"{{"re":"{option}","ok":true}}"#)]);
            let request = talk.asked.iter().find(|(_, request)| request.str("do") == Some("send")).unwrap().1.clone();
            assert_eq!((request.str("text"), request.str("when")), (Some("fix the tests"), Some(when)), "{agent}");
        }
    }

    /// A chat's program of before the modes had kinds.
    #[test]
    fn an_older_program_plans_too_and_no_words_are_lost() {
        let folder = Folder::new("older");
        let mut talk = edits(&folder, r#"{"id":"default"},{"id":"plan"}"#);
        sends(&mut talk, "/plan fix the tests");
        assert_eq!(asked(&talk), [("option", "plan")]);
    }
}
