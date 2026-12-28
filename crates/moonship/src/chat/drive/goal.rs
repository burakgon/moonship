//! The goal Claude Code was given with `/goal` (0.53): it works on until that
//! holds, and says after each answer whether it does. Its record has each of
//! these, wherever the conversation goes on, so that is what tells it: as it is
//! set, after each check, and as it is met or taken away.
use crate::chat::js::J;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The attachment of the record that tells it.
pub const STATUS: &str = "goal_status";
/// The most read of the end of a record.
const MOST: u64 = 2 << 20;
/// How a goal is ended.
pub const CLEAR: &str = "/goal clear";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Goal {
    text: String,
    /// When it was set, in ms since 1970.
    since: f64,
    /// How often it was looked at whether it holds, and why it did not.
    checks: u32,
    why: String,
    met: bool,
}

impl Goal {
    pub fn is_met(&self) -> bool {
        self.met
    }

    /// Why it works on, where the `words` it is given say that this does not
    /// hold yet.
    pub fn not_yet(&self, words: &str) -> Option<String> {
        let (_, why) = words.split_once(&format!("[{}]:", self.text))?;
        let why = why.trim();
        Some(if why.is_empty() { "Its goal is not met yet.".to_owned() } else { format!("Its goal is not met yet: {}", why.lines().next().unwrap_or_default()) })
    }

    /// As a chat's state tells it.
    pub fn state(&self) -> J {
        let mut told = J::obj().with("text", self.text.as_str());
        if self.since > 0.0 {
            told.set("since", self.since);
        }
        if self.checks > 0 {
            told.set("checks", u64::from(self.checks));
        }
        if self.met {
            told.set("met", true);
        }
        if !self.why.is_empty() {
            told.set("why", self.why.as_str());
        }
        told
    }
}

/// What the record's `attachment` of `when` makes of the `goal`: whether it was
/// one of these at all.
pub fn heard(goal: &mut Option<Goal>, attachment: &J, when: f64) -> bool {
    if attachment.str("type") != Some(STATUS) {
        return false;
    }
    let text = attachment.str("condition").unwrap_or_default().trim();
    // Its first and its last word of one are marked: set, and taken away.
    if attachment.flag("sentinel") {
        *goal = (!attachment.flag("met") && !text.is_empty()).then(|| Goal { text: text.to_owned(), since: when, ..Goal::default() });
        return true;
    }
    if goal.as_ref().is_none_or(|goal| goal.text != text) {
        *goal = Some(Goal { text: text.to_owned(), ..Goal::default() });
    }
    if let Some(goal) = goal {
        goal.checks = attachment.num("iterations").map_or(goal.checks + 1, |checks| checks.max(1.0) as u32);
        goal.met = attachment.flag("met");
        goal.why = attachment.str("reason").unwrap_or_default().trim().to_owned();
    }
    true
}

/// What the end of a record leaves of the `goal`: as it was where that says
/// nothing of one.
pub fn at_the_end(goal: Option<Goal>, record: &Path) -> Option<Goal> {
    let end = tail(record).unwrap_or_default();
    let mut goal = goal;
    let mut counts = false;
    for line in end.lines().filter(|line| line.contains("\"goal_status\"")) {
        let Some(line) = J::parse_agent(line) else { continue };
        let Some(attachment) = line.get("attachment") else { continue };
        let when = line.str("timestamp").and_then(super::claude::iso_ms).unwrap_or(0.0);
        // Those counted so far are among these.
        if !counts && let Some(goal) = &mut goal {
            goal.checks = 0;
        }
        counts = true;
        heard(&mut goal, attachment, when);
    }
    goal
}

/// The last of a record, as much as a turn or two has.
fn tail(record: &Path) -> Option<String> {
    let mut file = std::fs::File::open(record).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(MOST))).ok()?;
    let mut end = Vec::new();
    file.take(MOST).read_to_end(&mut end).ok()?;
    Some(String::from_utf8_lossy(&end).into_owned())
}

/// The message that sets a goal, or that ends the one there is where it is
/// empty.
pub fn message(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() { CLEAR.to_owned() } else { format!("/goal {text}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_is_told_as_it_is_set_checked_met_and_taken_away() {
        let mut goal = None;
        let mut says = |said: &str| {
            assert!(heard(&mut goal, &J::parse(said).unwrap(), 5.0));
            goal.as_ref().map(|goal| goal.state().text())
        };
        const SET: &str = r#"{"type":"goal_status","met":false,"sentinel":true,"condition":"every test passes"}"#;
        assert_eq!(says(SET).unwrap(), r#"{"text":"every test passes","since":5}"#);
        assert_eq!(says(r#"{"type":"goal_status","met":false,"condition":"every test passes","reason":"Two still fail."}"#).unwrap(), r#"{"text":"every test passes","since":5,"checks":1,"why":"Two still fail."}"#);
        assert_eq!(
            says(r#"{"type":"goal_status","met":true,"condition":"every test passes","reason":"All pass.","iterations":3}"#).unwrap(),
            r#"{"text":"every test passes","since":5,"checks":3,"met":true,"why":"All pass."}"#
        );
        assert!(says(SET).is_some());
        // Taken away by its person.
        assert_eq!(says(r#"{"type":"goal_status","met":true,"sentinel":true,"condition":"every test passes"}"#), None);
        assert!(!heard(&mut goal, &J::parse(r#"{"type":"plan_mode"}"#).unwrap(), 5.0));
        assert_eq!((message(" all\n tests "), message(" ")), ("/goal all tests".to_owned(), CLEAR.to_owned()));
    }

    #[test]
    fn what_a_record_ends_with_is_counted_once() {
        let file = std::env::temp_dir().join(format!("ms-goal-{}", std::process::id()));
        let line = |rest: &str| format!(r#"{{"parentUuid":"a","attachment":{{"type":"goal_status","condition":"it runs",{rest}}},"type":"attachment","timestamp":"2026-12-28T15:40:23.271Z"}}"#);
        std::fs::write(&file, [line(r#""met":false,"sentinel":true"#), line(r#""met":false,"reason":"Not yet.""#), "{}".into()].join("\n") + "\n").unwrap();
        let once = at_the_end(None, &file);
        assert_eq!(once.as_ref().map(|goal| goal.checks), Some(1));
        assert_eq!(at_the_end(once.clone(), &file), once);
        std::fs::write(&file, "{}\n").unwrap();
        assert_eq!(at_the_end(once.clone(), &file), once, "nothing is said of it any more");
        let _ = std::fs::remove_file(file);
    }
}
