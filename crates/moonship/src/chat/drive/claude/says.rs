//! What Claude Code says to the person beside its answers, in one form for a
//! chat of its own and for one that follows it in its Terminal (0.53): what a
//! hook said, that another model answers from here, that it answered after
//! some tries, and that automatic mode left something out.

use super::model_name;
use crate::chat::js::J;

/// How long the words of a hook are in a line; past that `more` has them.
const LINE: usize = 200;

/// Why it goes on where a hook held its answer back, for older clients too.
pub(in crate::chat::drive) const HOOK: &str = "A hook asked it to go on.";

/// What a hook said as it sent Claude back to work, "" where it said nothing.
/// None of any other words.
pub(in crate::chat::drive) fn feedback(words: &str) -> Option<String> {
    let said = words.strip_prefix("Stop hook feedback:")?;
    Some(said.lines().map(uncommanded).collect::<Vec<_>>().join("\n").trim().to_owned())
}

/// A line without the hook's command before it, in brackets: `[npm test]: `.
fn uncommanded(line: &str) -> &str {
    let after = line.strip_prefix('[').and_then(|rest| rest.split_once("]: ")).filter(|(command, _)| !command.is_empty());
    after.map_or(line, |(_, said)| said)
}

/// `head` with what the hook said behind it, and all of that apart where it
/// is more than a line.
fn hooked(note: J, tone: &str, head: &str, said: &str) -> J {
    let said = said.trim();
    let first = said.lines().next().unwrap_or_default().trim_end();
    let note = note.with("kind", "note").with("tone", tone).with("of", "hook");
    if said.is_empty() {
        return note.with("text", format!("{head}."));
    }
    if first.len() == said.len() && said.chars().count() <= LINE {
        return note.with("text", format!("{head}: {said}"));
    }
    let short: String = first.chars().take(LINE).collect();
    let end = if short.len() < first.len() { "…" } else { "" };
    note.with("text", format!("{head}: {short}{end}")).with("more", said)
}

/// That a hook sent Claude back to work within its turn, with what it said.
pub(super) fn sent_back(id: String, said: &str) -> J {
    hooked(J::obj().with("id", id), "plain", "A hook sent it back to work", said)
}

/// A line of Claude Code's own to the person, as a note; none of what is not
/// for one. In a chat of its own what is passing news to a program is left
/// out (`own`).
pub(in crate::chat::drive) fn informs(line: &J, own: bool) -> Option<J> {
    let words = line.str("content").unwrap_or_default().trim();
    let level = line.str("level").unwrap_or_default();
    let either = |a: &str, b: &str| line.get(a).or_else(|| line.get(b));
    let ends = either("prevent_continuation", "preventContinuation") == Some(&J::Bool(true));
    let note = J::obj().with("id", format!("r-{}", line.str("uuid").unwrap_or_default()));
    let outcome = either("prompt_submit_outcome", "promptSubmitOutcome");
    let head = match outcome.and_then(|outcome| outcome.str("kind")) {
        Some("blocked_by_hook" | "dropped_by_hook" | "not_passed_on") => Some(BLOCKED),
        Some("stopped_by_hook") => Some(STOPPED),
        _ => None,
    };
    if let Some(head) = head {
        let said = outcome.and_then(|outcome| outcome.str("reason")).unwrap_or_default();
        return Some(hooked(note, "warn", head, &reason(said)));
    }
    if ends || level == "warning" {
        for (begins, head) in [("UserPromptSubmit operation blocked by hook:", BLOCKED), ("Operation stopped by hook:", STOPPED)] {
            if let Some(said) = words.strip_prefix(begins) {
                return Some(hooked(note, "warn", head, &reason(said)));
            }
        }
    }
    // A hook's message after every turn is nothing that stops it.
    let passing = !ends && (level == "info" || level == "notice" && words.starts_with("Stop says: "));
    if words.is_empty() || own && passing {
        return None;
    }
    let tone = match level {
        "warning" => "warn",
        "error" => "bad",
        _ => "plain",
    };
    Some(note.with("kind", "note").with("tone", tone).with("text", words))
}

const BLOCKED: &str = "A hook blocked this message";
const STOPPED: &str = "A hook stopped it";

/// The hook's own words, without the copy of the message behind them.
fn reason(said: &str) -> String {
    let said = said.split("Original prompt:").next().unwrap_or_default();
    said.trim().lines().map(uncommanded).collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// Whether a result calls a whole answer an error only because automatic mode
/// could not check some of what was to be done.
pub(super) fn left_out(result: &J) -> bool {
    let unchecked = |denial: &J| denial.str("auto_mode_unchecked").is_some();
    result.str("subtype") == Some("success") && result.flag("is_error") && !result.arr("errors").is_empty() && result.arr("permission_denials").iter().any(unchecked)
}

/// What is said of that, under the answer.
pub(super) const LEFT_OUT: &str = "Some actions did not run: Claude Code could not check whether they are allowed.";

/// A message of another session that Claude Code keeps back or let expire: who
/// sent it, and why. None while it only waits for its turn.
pub(in crate::chat::drive) fn held_back(told: &J) -> Option<J> {
    let named = |key: &str| told.str(key).map(str::trim).filter(|name| !name.is_empty());
    let from = named("from_name").or_else(|| named("from")).unwrap_or("another session");
    let text = match (told.str("state"), told.str("outcome"), told.str("cause")) {
        (Some("dropped"), Some("expired"), _) => format!("A message from {from} was not taken in time, so it was not delivered."),
        (Some("held"), _, Some(cause)) => {
            match cause {
                "mode-mismatch" => format!("A message from {from} is held back and was not delivered: it runs with other permissions."),
                "no-mode-asserted" => format!("A message from {from} is held back and was not delivered: it did not say which permissions it runs with."),
                "explicit-setting" | "invalid-setting" => format!("A message from {from} is held back and was not delivered: your Claude Code settings hold such messages (crossSessionInbound)."),
                _ => format!("A message from {from} is held back and was not delivered."),
            }
        }
        _ => return None,
    };
    // Held, then let go: one line that changes.
    let id = named("hold_id").or_else(|| named("uuid"))?;
    Some(J::obj().with("id", format!("hold-{id}")).with("kind", "note").with("tone", "plain").with("of", "message").with("text", text))
}

/// The tool by which Claude Code writes to the person in the middle of its
/// work, where its person turned that on.
pub(in crate::chat::drive) const TO_PERSON: &str = "SendUserMessage";

/// What it says there, as the answer it is; none of nothing.
pub(in crate::chat::drive) fn to_person(id: &str, input: &J) -> Option<J> {
    let said = input.str("message").map(str::trim).filter(|said| !said.is_empty())?;
    Some(J::obj().with("id", id).with("kind", "text").with("text", said))
}

/// That Claude answered after so many tries: none of one alone.
pub(in crate::chat::drive) fn recovered(id: String, tries: u32) -> Option<J> {
    let text = format!("Claude answered again after {tries} tries.");
    (tries > 1).then(|| J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("of", "tries").with("tries", u64::from(tries)).with("text", text))
}

/// Which model answered last, and how hard it thought.
#[derive(Debug, Default)]
pub(in crate::chat::drive) struct Answers {
    model: Option<String>,
    effort: Option<String>,
}

impl Answers {
    /// Those the conversation had before it was taken up here.
    pub fn before(&mut self, model: Option<&str>, effort: Option<&str>) {
        self.model = self.model.take().or_else(|| model.map(model_name));
        self.effort = self.effort.take().or_else(|| effort.map(str::to_owned));
    }

    /// Nobody answered yet, as far as is known.
    pub fn nobody(&self) -> bool {
        self.model.is_none()
    }

    /// `model` answers now, at `effort` where that is known: the note that
    /// says so, where another did before, or the same at another.
    pub fn now(&mut self, id: String, model: &str, effort: Option<&str>) -> Option<J> {
        let effort = effort.filter(|effort| !effort.is_empty());
        let model = model_name(model);
        let was = self.model.replace(model.clone()).filter(|was| *was != model);
        let harder = effort.and_then(|now| self.effort.replace(now.to_owned()).filter(|was| was != now));
        let named = crate::models::effort_label;
        let mut note = J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("of", "model");
        note.set("text", match (&was, &harder, effort) {
            (Some(_), Some(_), Some(now)) => format!("{model} answers from here, at {} effort.", named(now).to_lowercase()),
            (Some(_), ..) => format!("{model} answers from here."),
            (None, Some(_), Some(now)) => format!("{model} goes on at {} effort.", named(now).to_lowercase()),
            _ => return None,
        });
        if let Some(was) = was {
            note.set("model", J::obj().with("from", was).with("to", model));
        }
        if let Some((was, now)) = harder.zip(effort) {
            note.set("effort", J::obj().with("from", named(&was)).with("to", named(now)));
        }
        Some(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(line: &str, own: bool) -> Option<(String, String, Option<String>)> {
        let note = informs(&J::parse(line).unwrap(), own)?;
        Some((note.str("tone")?.to_owned(), note.str("text")?.to_owned(), note.str("more").map(str::to_owned)))
    }

    #[test]
    fn a_message_that_was_held_back_says_from_whom_and_why() {
        let words = |line: &str| held_back(&J::parse(line).unwrap()).and_then(|note| note.str("text").map(str::to_owned));
        assert_eq!(words(r#"{"hold_id":"h","state":"held","cause":"mode-mismatch","from_name":"notes"}"#).as_deref(), Some("A message from notes is held back and was not delivered: it runs with other permissions."));
        assert_eq!(words(r#"{"hold_id":"h","state":"dropped","outcome":"expired"}"#).as_deref(), Some("A message from another session was not taken in time, so it was not delivered."));
        assert_eq!(words(r#"{"hold_id":"h","state":"held"}"#), None);
        assert_eq!(words(r#"{"hold_id":"h","state":"dropped","outcome":"delivered"}"#), None);
    }

    #[test]
    fn what_a_hook_said_is_read_and_not_the_command_it_was() {
        assert_eq!(feedback("Stop hook feedback:\n[npm test]: They fail.\n[lint]: So does this.").as_deref(), Some("They fail.\nSo does this."));
        assert_eq!(feedback("Stop hook feedback:").as_deref(), Some(""));
        assert_eq!(feedback("Run the tests"), None);
        let back = sent_back("h".into(), "They fail.\nSo does this.");
        assert_eq!((back.str("text"), back.str("more"), back.str("of")), (Some("A hook sent it back to work: They fail."), Some("They fail.\nSo does this."), Some("hook")));
    }

    #[test]
    fn a_hook_that_blocks_or_stops_says_why_without_the_message_again() {
        let warn = |text: &str| Some(("warn".to_owned(), text.to_owned(), None));
        assert_eq!(told(r#"{"content":"x","level":"warning","prevent_continuation":true,"prompt_submit_outcome":{"kind":"blocked_by_hook","reason":"Name the ticket."}}"#, true), warn("A hook blocked this message: Name the ticket."));
        assert_eq!(told(r#"{"content":"x","level":"warning","preventContinuation":true,"promptSubmitOutcome":{"kind":"stopped_by_hook"}}"#, false), warn("A hook stopped it."));
        assert_eq!(told(r#"{"content":"UserPromptSubmit operation blocked by hook:\n[check.sh]: Name the ticket.\n\nOriginal prompt: Mend it","level":"warning"}"#, false), warn("A hook blocked this message: Name the ticket."));
        assert_eq!(told(r#"{"content":"Operation stopped by hook: Enough.","level":"warning","prevent_continuation":true}"#, true), warn("A hook stopped it: Enough."));
        // Any other line stays as it is, and passing news is none in a chat of its own.
        assert_eq!(told(r#"{"content":"Careful.","level":"warning"}"#, true), warn("Careful."));
        assert_eq!(told(r#"{"content":"Stop says: hi","level":"notice"}"#, true), None);
        assert_eq!(told(r#"{"content":"All fine.","level":"info"}"#, true), None);
        assert_eq!(told(r#"{"content":"All fine.","level":"info"}"#, false), Some(("plain".into(), "All fine.".into(), None)));
        assert_eq!(told(r#"{"content":" ","level":"error"}"#, false), None);
    }

    #[test]
    fn another_model_or_effort_is_said_once_and_the_first_is_no_other() {
        let mut answers = Answers::default();
        let mut says = |model: &str, effort: Option<&str>| answers.now("m".into(), model, effort).and_then(|note| note.str("text").map(str::to_owned));
        assert_eq!(says("claude-opus-5-6", Some("high")), None);
        assert_eq!(says("claude-opus-5-6[1m]", None), None);
        assert_eq!(says("claude-haiku-5-5", None).as_deref(), Some("Haiku 5.5 answers from here."));
        assert_eq!(says("claude-haiku-5-5", Some("low")).as_deref(), Some("Haiku 5.5 goes on at low effort."));
        assert_eq!(says("claude-opus-5-6", Some("high")).as_deref(), Some("Opus 5.6 answers from here, at high effort."));
        let mut anew = Answers::default();
        anew.before(Some("claude-opus-5-6"), None);
        let note = anew.now("m".into(), "claude-sonnet-5", Some("high")).unwrap();
        assert_eq!((note.get("model").unwrap().text().as_str(), note.get("effort")), (r#"{"from":"Opus 5.6","to":"Sonnet 5"}"#, None));
    }

    #[test]
    fn words_sent_by_a_tool_are_an_answer() {
        let sent = to_person("toolu_1", &J::obj().with("message", " The draft:\n\n- one ").with("status", "normal")).unwrap();
        assert_eq!((sent.str("kind"), sent.str("id"), sent.str("text")), (Some("text"), Some("toolu_1"), Some("The draft:\n\n- one")));
        assert_eq!(to_person("toolu_1", &J::obj().with("message", " ")), None);
    }

    #[test]
    fn an_answer_that_automatic_mode_marks_is_no_failure() {
        let result = |errors: &str, denial: &str| J::parse(&format!(r#"{{"subtype":"success","is_error":true,"result":"Done.","errors":{errors},"permission_denials":[{denial}]}}"#)).unwrap();
        assert!(left_out(&result(r#"["x"]"#, r#"{"tool_name":"Bash","auto_mode_unchecked":"no answer"}"#)));
        assert!(!left_out(&result("[]", r#"{"auto_mode_unchecked":"no answer"}"#)) && !left_out(&result(r#"["x"]"#, r#"{"tool_name":"Bash"}"#)));
        assert_eq!(recovered("t".into(), 1), None);
        assert_eq!(recovered("t".into(), 3).unwrap().str("text"), Some("Claude answered again after 3 tries."));
    }
}
