//! Where an agent's own record of a conversation is cut to go back in it
//! or to begin a copy of it (0.29). To go back both make a copy as they take
//! the next message, so that the conversation they had stays whole for an
//! undo: Claude Code goes on from a record of its transcript
//! (`--resume --fork-session --resume-session-at`), which is only ever
//! read here; Codex from a turn (`thread/fork` with `lastTurnId`). Pi goes
//! back within its one conversation, and makes a copy as it starts, of a
//! file that ends there (`drive::pi::copy`).

use crate::chat::js::J;

/// A conversation of the agent's that a chat begins as a copy of, up to
/// `at` of it (Claude Code's record, Codex's turn, the last row of Pi's);
/// none, to begin anew without what came before, or with all of it, `whole`,
/// as one of Claude Code's that goes on in another folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fork {
    pub from: String,
    pub at: Option<String>,
    pub whole: bool,
}

impl Fork {
    /// All of conversation `from`.
    pub fn of_all(from: &str) -> Fork {
        Fork { from: from.to_owned(), at: None, whole: true }
    }

    /// As the chat's head keeps it: `{"from":SESSION,"at":RECORD}`.
    pub fn of(value: Option<&J>) -> Option<Fork> {
        let value = value?;
        let from = value.str("from").filter(|s| id(s))?.to_owned();
        let at = value.str("at").filter(|s| id(s)).map(str::to_owned);
        let whole = at.is_none() && value.flag("whole");
        Some(Fork { from, at, whole })
    }

    pub fn json(&self) -> J {
        let told = J::obj().with("from", self.from.as_str()).with("at", self.at.as_deref().map_or(J::Null, J::from));
        if self.whole { told.with("whole", true) } else { told }
    }
}

/// An agent's id of a conversation or of a record of one, as kept.
fn id(id: &str) -> bool {
    (1..=96).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

/// One record of a transcript: whose child it is, and what it is.
pub(crate) struct Record {
    uuid: String,
    parent: Option<String>,
    assistant: bool,
}

/// The records of Claude Code's transcript of `session` on the main line
/// (a sub-agent's are left out), in the order written: from the account
/// that keeps its own in `home`, or this program's.
fn records(home: Option<&std::path::Path>, session: &str) -> Option<Vec<Record>> {
    let path = home.and_then(|home| super::claude::kept_in(home, session)).or_else(|| super::claude::transcript(session))?;
    let bytes = std::fs::read(path).ok()?;
    Some(parse(&bytes))
}

/// The records of a transcript's bytes on the main line.
pub(crate) fn parse(bytes: &[u8]) -> Vec<Record> {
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
    all
}

/// The record to go on from so as to be just before message `uuid` of
/// `session`: the nearest answer above it. `Some(None)`: nothing came
/// before it. None: the transcript has no such message.
pub fn claude_before(session: &str, uuid: &str) -> Option<Option<String>> {
    above(&records(None, session)?, uuid)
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

/// Why a copy of a conversation of Claude Code's cannot begin where it
/// was asked to.
pub const NO_ANSWER: &str = "Claude Code has no record of that answer on this computer.";

/// Where Claude Code goes on from for a copy of a conversation whose
/// journal has head `head` and named `sessions`, that ends with the answer
/// before message `next` (its record's id), or with the last answer.
/// Looked up where it stands: after a going back no message went yet, the
/// conversation is a copy not made yet of the one before (the head's
/// `fork`, `begun` no) up to its record; a message's record is in every
/// transcript of the conversation that has it, the copies too. `home` is
/// where the account keeps its own, where it may be another's.
pub fn claude_copy(home: Option<&std::path::Path>, head: &J, sessions: &[String], next: Option<&str>) -> Result<Fork, String> {
    copy_in(head, sessions, next, &|session| records(home, session))
}

pub(crate) fn copy_in(head: &J, sessions: &[String], next: Option<&str>, records: &dyn Fn(&str) -> Option<Vec<Record>>) -> Result<Fork, String> {
    let session = head.str("session").unwrap_or_default();
    let pending = Fork::of(head.get("fork")).filter(|_| head.str("begun") == Some("no"));
    let source = pending.as_ref().map_or(session, |fork| fork.from.as_str());
    if !crate::resume::uuid(source) {
        return Err("That conversation has not begun at Claude Code yet.".into());
    }
    match next {
        Some(next) => {
            let mut named: Vec<&str> = vec![source, session];
            named.extend(sessions.iter().rev().map(String::as_str));
            let mut tried = std::collections::HashSet::new();
            for session in named.into_iter().filter(|s| crate::resume::uuid(s)) {
                if !tried.insert(session) {
                    continue;
                }
                // The message is there: the answer above it, or none.
                if let Some(found) = records(session).and_then(|records| above(&records, next)) {
                    return found.map(|at| Fork { from: session.to_owned(), at: Some(at), whole: false }).ok_or_else(|| NO_ANSWER.to_owned());
                }
            }
            Err(NO_ANSWER.into())
        }
        // The last answer: the record the copy not made yet is cut at, or
        // the last of the conversation's own transcript.
        None => match &pending {
            Some(fork) if !fork.whole => fork.at.clone().map(|at| Fork { from: fork.from.clone(), at: Some(at), whole: false }).ok_or_else(|| NO_ANSWER.to_owned()),
            _ => records(source).and_then(|records| records.iter().rev().find(|r| r.assistant).map(|r| r.uuid.clone())).map(|at| Fork { from: source.to_owned(), at: Some(at), whole: false }).ok_or_else(|| NO_ANSWER.to_owned()),
        },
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
