//! What Claude Code works on until it holds (`/goal`, 0.53), over the field:
//! what that is, why it did not hold as it was looked at last, and the way to
//! end it. Once it holds it says so until the next message goes.

use super::notices::in_lines;
use super::view::Talk;
use crate::app::{page::NoticeLaid, sidebar::Rect};
use crate::chat::js::J;

/// The most of its words and of why it does not hold that one line has.
const MOST: usize = 160;

fn cut(words: &str) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= MOST { words } else { format!("{}…", words.chars().take(MOST - 1).collect::<String>().trim_end()) }
}

impl Talk {
    fn goal(&self) -> Option<&J> {
        self.conv.state.get("goal").filter(|goal| goal.str("text").is_some_and(|text| !text.is_empty()))
    }

    pub(super) fn goal_words(&self) -> Option<String> {
        let goal = self.goal()?;
        let text = cut(goal.str("text").unwrap_or_default());
        if goal.flag("met") {
            return Some(format!("Goal met: {text}"));
        }
        let why = goal.str("why").filter(|why| !why.is_empty()).map(|why| format!(" · Not yet: {}", cut(why))).unwrap_or_default();
        Some(format!("Goal: {text}{why}"))
    }

    pub(super) fn goal_met(&self) -> bool {
        self.goal().is_some_and(|goal| goal.flag("met"))
    }

    /// The button beside it, while it does not hold.
    pub(super) fn goal_button(&self) -> &'static [&'static str] {
        if self.goal().is_some() && !self.goal_met() && self.can("goal") { &["End Goal"] } else { &[] }
    }

    pub(super) fn said_goal(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        in_lines(&self.goal_words().unwrap_or_default(), self.goal_button(), r, scale)
    }

    pub(super) fn end_goal(&mut self) {
        self.ask(J::obj().with("do", "goal").with("text", ""));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::composer::Press;
    use super::super::view::Want;

    #[test]
    fn a_goal_says_why_it_goes_on_and_is_ended_with_its_button() {
        let mut talk = chat();
        let mut says = |goal: &str| {
            hears(&mut talk, &[format!(r#"{{"state":{{"phase":"quiet","can":["goal"],"goal":{goal}}}}}"#)]);
            (talk.goal_words(), talk.goal_button().len())
        };
        assert_eq!(says(r#"{"text":"all tests pass"}"#), (Some("Goal: all tests pass".into()), 1));
        assert_eq!(says(r#"{"text":"all tests pass","checks":2,"why":"Two of them fail."}"#), (Some("Goal: all tests pass · Not yet: Two of them fail.".into()), 1));
        assert_eq!(says(r#"{"text":"all tests pass","met":true}"#), (Some("Goal met: all tests pass".into()), 0));
        assert_eq!(says("null"), (None, 0));
        talk.dock_press(Press::EndGoal);
        let asked = std::mem::take(&mut talk.wants).into_iter().any(|want| matches!(&want, Want::Send(_, line) if line.contains(r#""do":"goal""#)));
        assert!(asked);
    }
}
