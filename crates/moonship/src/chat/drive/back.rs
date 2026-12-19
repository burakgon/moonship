//! Where an agent's own record of a conversation is cut to go back in it
//! or to begin a copy of it (0.29). Both agents make a copy as they take
//! the next message, so that the conversation they had stays whole for an
//! undo: Claude Code goes on from a record of its transcript
//! (`--resume --fork-session --resume-session-at`), which is only ever
//! read here; Codex from a turn (`thread/fork` with `lastTurnId`).

use crate::chat::js::J;

/// A conversation of the agent's that a chat begins as a copy of, up to
/// `at` of it (Claude Code's record, Codex's turn); none, to begin anew
/// without what came before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fork {
    pub from: String,
    pub at: Option<String>,
}

impl Fork {
    /// As the chat's head keeps it: `{"from":SESSION,"at":RECORD}`.
    pub fn of(value: Option<&J>) -> Option<Fork> {
        let value = value?;
        let from = value.str("from").filter(|s| id(s))?.to_owned();
        let at = value.str("at").filter(|s| id(s)).map(str::to_owned);
        Some(Fork { from, at })
    }

    pub fn json(&self) -> J {
        J::obj().with("from", self.from.as_str()).with("at", self.at.as_deref().map_or(J::Null, J::from))
    }
}

/// An agent's id of a conversation or of a record of one, as kept.
fn id(id: &str) -> bool {
    (1..=96).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

/// One record of a transcript: whose child it is, and what it is.
struct Record {
    uuid: String,
    parent: Option<String>,
    assistant: bool,
}

/// The records of Claude Code's transcript of `session` on the main line
/// (a sub-agent's are left out), in the order written.
fn records(session: &str) -> Option<Vec<Record>> {
    let path = super::claude::transcript(session)?;
    let bytes = std::fs::read(path).ok()?;
    let mut all = Vec::new();
    for line in bytes.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
        let Some(record) = std::str::from_utf8(line).ok().and_then(J::parse) else { continue };
        if record.flag("isSidechain") {
            continue;
        }
        let Some(uuid) = record.str("uuid") else { continue };
        let parent = record.str("parentUuid").or_else(|| record.str("logicalParentUuid")).map(str::to_owned);
        all.push(Record { uuid: uuid.to_owned(), parent, assistant: record.str("type") == Some("assistant") });
    }
    Some(all)
}

/// The record to go on from so as to be just before message `uuid` of
/// `session`: the nearest answer above it. `Some(None)`: nothing came
/// before it. None: the transcript has no such message.
pub fn claude_before(session: &str, uuid: &str) -> Option<Option<String>> {
    above(&records(session)?, uuid)
}

fn above(records: &[Record], uuid: &str) -> Option<Option<String>> {
    let by: std::collections::HashMap<&str, &Record> = records.iter().map(|r| (r.uuid.as_str(), r)).collect();
    let mut at = by.get(uuid)?.parent.as_deref();
    for _ in 0..records.len() {
        let Some(record) = at.and_then(|id| by.get(id)) else { return Some(None) };
        if record.assistant {
            return Some(Some(record.uuid.clone()));
        }
        at = record.parent.as_deref();
    }
    Some(None)
}

/// The record to go on from so as to be right after a turn of `session`:
/// just before the message `next` that began the turn after it, or, for
/// the last turn, the last answer written.
pub fn claude_after(session: &str, next: Option<&str>) -> Option<String> {
    let records = records(session)?;
    match next {
        Some(next) => above(&records, next)?,
        None => records.iter().rev().find(|r| r.assistant).map(|r| r.uuid.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(uuid: &str, parent: Option<&str>, assistant: bool) -> Record {
        Record { uuid: uuid.into(), parent: parent.map(str::to_owned), assistant }
    }

    #[test]
    fn a_message_is_gone_back_to_from_the_answer_above_it_and_the_first_from_nothing() {
        // A first message, an answer with a tool and its result, a second
        // message after an attachment.
        let records = [
            record("u1", None, false),
            record("a1", Some("u1"), true),
            record("r1", Some("a1"), false),
            record("a2", Some("r1"), true),
            record("x1", Some("a2"), false),
            record("u2", Some("x1"), false),
        ];
        assert_eq!(above(&records, "u2"), Some(Some("a2".into())));
        assert_eq!(above(&records, "u1"), Some(None));
        assert_eq!(above(&records, "nobody"), None);
    }
}
