//! A conversation Claude Code has no record of on this computer, as where its
//! folder was cleared or came from another one (0.53): it goes on under the
//! same id, and is given what was said here with the message that waits, as an
//! agent is that takes over from another.
use super::Claude;
use crate::chat::js::J;
use crate::chat::{brief, journal, whole::Whole};

impl Claude {
    /// Puts what was said, but for the messages `now` that wait, before the
    /// first message of `held`: whether anything was.
    pub(super) fn hands_over(&self, held: &mut [String], now: &[String]) -> bool {
        let Some(mut whole) = journal::path(&self.chat).and_then(|path| Whole::at(&path).ok()) else { return false };
        whole.items.retain(|item| item.str("id").is_none_or(|id| !now.iter().any(|now| now == id)));
        let told = brief::told(&whole, false).ok();
        told.and_then(|told| told.str("text").map(|words| before(held, words))).unwrap_or(false)
    }
}

fn before(held: &mut [String], words: &str) -> bool {
    for line in held {
        let Some(mut said) = J::parse(line).filter(|said| said.str("type") == Some("user")) else { continue };
        let Some(mut message) = said.remove("message") else { continue };
        let mut content = message.arr("content").to_vec();
        let Some(text) = content.last_mut() else { continue };
        let given = format!("{words}\n{}", text.str("text").unwrap_or_default());
        text.set("text", given);
        message.set("content", J::Arr(content));
        *line = said.with("message", message).text();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_said_goes_before_the_words_of_the_first_message_that_waits() {
        let line = |text: &str| format!(r#"{{"type":"user","uuid":"u","message":{{"role":"user","content":[{{"type":"image"}},{{"type":"text","text":"{text}"}}]}}}}"#);
        let mut held = [r#"{"type":"control_request"}"#.to_owned(), line("Go on"), line("And then")];
        assert!(before(&mut held, "What was said."));
        let texts = held.map(|line| J::parse(&line).and_then(|line| line.get("message")?.arr("content").last()?.str("text").map(str::to_owned)));
        assert_eq!(texts, [None, Some("What was said.\nGo on".to_owned()), Some("And then".to_owned())]);
        assert!(!before(&mut [], "What was said."));
    }
}
