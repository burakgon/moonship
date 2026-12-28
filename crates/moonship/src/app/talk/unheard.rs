//! A Stop that the agent does not hear. After ten seconds its program says
//! that it can be ended instead, and the line over the field says so: with
//! what ends with it, and the button that does it. All that goes is named
//! beside the button, so nothing is asked after a press.

use super::view::Talk;
use super::work::{self, Work};

/// The most that is named of what ends with it; the others are counted.
const NAMED: usize = 3;

/// What goes on by itself, as it is named in a sentence.
fn named(work: &Work) -> String {
    let name = if work.what.is_empty() { &work.title } else { &work.what };
    name.lines().next().unwrap_or_default().trim().to_owned()
}

impl Talk {
    /// What the line over the field says while a Stop is not heard, and its
    /// button: none before the agent can be ended.
    pub(super) fn unheard(&self) -> Option<(String, &'static str)> {
        if !self.conv.unheard() {
            return None;
        }
        let mut words = format!("{} does not hear Stop.", self.conv.agent_name());
        let ends: Vec<String> = work::works(&self.conv).iter().map(named).filter(|name| !name.is_empty()).collect();
        if !ends.is_empty() {
            let more = ends.len().saturating_sub(NAMED);
            let mut names = ends[..ends.len() - more].join(", ");
            if more > 0 {
                names += &format!(" and {more} more");
            }
            words += &format!(" What it has at work ends with it: {names}.");
        }
        // In its Terminal the same conversation is opened again right after.
        Some((words, if self.followed { "End It and Come Back" } else { "End It" }))
    }

    /// Ends the agent that does not hear, while that can still be done: a
    /// press that comes as it stopped after all is for nothing else.
    pub(super) fn end_unheard(&mut self) {
        if self.conv.unheard() {
            self.stop();
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::composer::Press;
    use super::*;

    const WORKS: &str = r#"{"set":[{"id":"t","kind":"turn","at":1,"began":1000},{"id":"s1","kind":"step","turn":"t","at":2,"verb":"run","title":"Running","what":"npm run dev","state":"doing","background":true},{"id":"s2","kind":"step","turn":"t","at":3,"verb":"agent","title":"Sub-agent","what":"Survey the parser","state":"doing"}]}"#;

    fn stopping(can: &str, more: &str) -> String {
        format!(r#"{{"state":{{"phase":"stopping","can":[{can}]{more}}}}}"#)
    }

    /// It is said once the agent can be ended, with what ends with it, and a
    /// press ends it; in its Terminal it comes back.
    #[test]
    fn a_stop_that_is_not_heard_names_what_ends_with_the_agent() {
        let mut talk = chat();
        hears(&mut talk, &[WORKS.into(), stopping(r#""stop""#, "")]);
        assert_eq!(talk.unheard(), None);
        hears(&mut talk, &[stopping(r#""stop","hard""#, r#","now":{"text":"The agent has not stopped yet. Stop again ends it, and what it runs in the background."}"#)]);
        assert_eq!(talk.unheard(), Some(("The agent does not hear Stop. What it has at work ends with it: npm run dev, Survey the parser.".into(), "End It")));
        talk.dock_press(Press::End);
        let (_, asked) = talk.asked.last().unwrap();
        assert_eq!((asked.str("do"), asked.flag("hard")), (Some("stop"), true));
        // One that stopped after all is not ended by a press that comes late.
        let before = talk.asked.len();
        hears(&mut talk, &[r#"{"state":{"phase":"quiet","can":["stop"]}}"#.into()]);
        talk.dock_press(Press::End);
        assert_eq!((talk.asked.len(), talk.unheard()), (before, None));
    }

    /// Many are named as far as one reads, and one alone has nothing to name.
    #[test]
    fn many_that_end_with_it_are_counted() {
        let mut talk = chat();
        talk.followed = true;
        hears(&mut talk, &[stopping(r#""stop","hard""#, r#","follows":true"#)]);
        assert_eq!(talk.unheard(), Some(("The agent does not hear Stop.".into(), "End It and Come Back")));
        let steps: Vec<String> = (1..=5).map(|n| format!(r#"{{"id":"s{n}","kind":"step","at":{n},"verb":"run","title":"Running","what":"serve {n}\necho","state":"doing","background":true}}"#)).collect();
        hears(&mut talk, &[format!(r#"{{"set":[{}]}}"#, steps.join(","))]);
        assert!(talk.unheard().unwrap().0.ends_with(" What it has at work ends with it: serve 1, serve 2, serve 3 and 2 more."), "{:?}", talk.unheard());
    }
}
