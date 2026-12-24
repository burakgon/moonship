//! A copy of a conversation of Claude Code's up to before one of its
//! messages, written beside the one it is taken from, which is only read:
//! what the program in a Terminal opens to go back
//! ([`crate::chat::drive::open`]).
//!
//! A transcript has a record on each line, and a record names the one it
//! follows. What came before a message is the line of records above it, on
//! through a compaction, which names what it follows apart
//! (`logicalParentUuid`); and what hangs beside that line: the other tools
//! asked for at once, each a record of the same answer, what they gave, and
//! what hooks said of that. A branch left by `/rewind`, a sub-agent's records
//! and the lines that are no record stay behind.

use crate::json::{self, Kind, Value};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// What a record is, as far as a copy goes by it.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    Assistant,
    /// What a hook or the program itself says beside the conversation.
    Aside,
    Other,
}

struct Row<'a> {
    line: &'a str,
    uuid: String,
    is: Is,
    parent: Option<String>,
    /// Of an answer: the message it is a part of.
    message: Option<String>,
    /// Of what a tool gave: the record that asked for it.
    asked: Option<String>,
    /// Whether the person or Claude says something in it.
    said: bool,
    /// Where the conversation's id is in the line: its value, or, where the
    /// record names none, the place for one.
    session: Result<(usize, usize), usize>,
}

/// Copies what came before record `message` of the transcript `file` into
/// one of the conversation `session`, in the same folder, under the name the
/// conversation was given. None where nothing was said before it.
pub fn before(file: &Path, message: &str, session: &str) -> io::Result<Option<PathBuf>> {
    let bytes = std::fs::read(file)?;
    let (mut rows, name) = up_to(&bytes, message)?;
    let above = rows.pop().and_then(|row| row.parent);
    copy(file, &rows, above, session, name.as_deref())
}

/// The same with record `last` as the end of it, where the conversation was
/// compacted; none where it was not.
pub fn compacted(file: &Path, last: &str, session: &str) -> io::Result<Option<PathBuf>> {
    let bytes = std::fs::read(file)?;
    let boundary = |line: &str| line.contains("compact_boundary") && json::parse_lenient(line).is_some_and(|record| record.get("subtype").and_then(Value::as_str) == Some("compact_boundary"));
    if !lines(&bytes).any(boundary) {
        return Ok(None);
    }
    let (rows, name) = up_to(&bytes, last)?;
    copy(file, &rows, Some(last.to_owned()), session, name.as_deref())
}

fn lines(bytes: &[u8]) -> impl Iterator<Item = &str> {
    bytes.split(|b| *b == b'\n').filter_map(|line| std::str::from_utf8(line).ok()).filter(|line| !line.trim().is_empty())
}

/// The records of a transcript up to and with record `last`, and the name
/// the conversation was given, which may stand after it.
fn up_to<'a>(bytes: &'a [u8], last: &str) -> io::Result<(Vec<Row<'a>>, Option<String>)> {
    let (mut rows, mut found, mut name) = (Vec::new(), false, None);
    for line in lines(bytes) {
        let Some(record) = json::parse_lenient(line) else { continue };
        if let Some(given) = given(&record) {
            name = Some(given);
        }
        if found {
            continue;
        }
        let Some(row) = row(line, &record) else { continue };
        found = row.uuid == last;
        rows.push(row);
    }
    if !found {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the transcript has no such message"));
    }
    Ok((rows, name))
}

/// Writes the line of records from `above` up, and what hangs beside it.
fn copy(file: &Path, rows: &[Row], above: Option<String>, session: &str, name: Option<&str>) -> io::Result<Option<PathBuf>> {
    let kept = kept(rows, above);
    let kept: Vec<&Row> = rows.iter().filter(|row| kept.contains(row.uuid.as_str())).collect();
    if !kept.iter().any(|row| row.said) {
        return Ok(None);
    }
    let path = file.with_file_name(format!("{session}.jsonl"));
    let made = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    let written = write(made, &kept, session, name);
    if written.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    written.map(|()| Some(path))
}

/// The records above `above` and those beside them.
fn kept<'a>(rows: &'a [Row], above: Option<String>) -> HashSet<&'a str> {
    let by: HashMap<&str, &Row> = rows.iter().map(|row| (row.uuid.as_str(), row)).collect();
    let mut kept = HashSet::new();
    let mut up = above.as_deref().and_then(|id| by.get(id));
    while let Some(row) = up.filter(|row| kept.insert(row.uuid.as_str())) {
        up = row.parent.as_deref().and_then(|id| by.get(id));
    }
    let answers: HashSet<&str> = rows.iter().filter(|row| kept.contains(row.uuid.as_str())).filter_map(|row| row.message.as_deref()).collect();
    // In the order written, so that a result finds what asked for it, and
    // what a hook said of the result finds that.
    for row in rows {
        let beside = row.message.as_deref().is_some_and(|message| answers.contains(message))
            || row.asked.as_deref().is_some_and(|asked| kept.contains(asked))
            || row.is == Is::Aside && row.parent.as_deref().is_some_and(|parent| kept.contains(parent) && by.get(parent).is_some_and(|parent| parent.asked.is_some()));
        if beside {
            kept.insert(row.uuid.as_str());
        }
    }
    kept
}

fn write(made: std::fs::File, kept: &[&Row], session: &str, name: Option<&str>) -> io::Result<()> {
    let mut to = BufWriter::new(made);
    let id = format!("\"{session}\"");
    for row in kept {
        let (before, id, after) = match row.session {
            Ok((start, end)) => (&row.line[..start], id.clone(), &row.line[end..]),
            Err(at) => (&row.line[..at], format!("\"sessionId\":{id},"), &row.line[at..]),
        };
        writeln!(to, "{before}{id}{after}")?;
    }
    if let Some(name) = name {
        let named = |kind: &str, key: &str| crate::chat::js::J::obj().with("type", kind).with(key, name).with("sessionId", session).text();
        writeln!(to, "{}\n{}", named("custom-title", "customTitle"), named("agent-name", "agentName"))?;
    }
    to.flush()
}

/// The name a line gives the conversation (`/rename`).
fn given(record: &Value) -> Option<String> {
    let text = |key: &str| record.get(key).and_then(Value::as_str);
    (text("type") == Some("custom-title")).then(|| text("customTitle").map(str::to_owned))?
}

/// The record on `line`; none where the line is no record.
fn row<'a>(line: &'a str, record: &Value) -> Option<Row<'a>> {
    let text = |key: &str| record.get(key).and_then(Value::as_str);
    let uuid = text("uuid")?.to_owned();
    let is = match text("type") {
        Some("assistant") => Is::Assistant,
        Some("attachment" | "system") => Is::Aside,
        _ => Is::Other,
    };
    let message = record.get("message");
    Some(Row {
        line,
        uuid,
        is,
        parent: text("parentUuid").or_else(|| text("logicalParentUuid")).map(str::to_owned),
        message: message.filter(|_| is == Is::Assistant).and_then(|m| m.get("id")).and_then(Value::as_str).map(str::to_owned),
        asked: text("sourceToolAssistantUUID").map(str::to_owned),
        said: is == Is::Assistant || text("type") == Some("user") && message.and_then(words).is_some_and(|words| !own_command(words)),
        session: match record.get("sessionId") {
            Some(session) => Ok((session.start, session.end)),
            None => Err(record.start + 1),
        },
    })
}

/// The first words of a message.
fn words(message: &Value) -> Option<&str> {
    let content = message.get("content")?;
    match &content.kind {
        Kind::String(words) => Some(words),
        Kind::Array(blocks) => Some(blocks.iter().find_map(|block| block.get("text")).and_then(Value::as_str).unwrap_or_default()),
        _ => None,
    }
}

/// Whether a message is a command of the program's own, as `/model`, or what
/// it printed: nothing is said in it.
fn own_command(words: &str) -> bool {
    let words = words.trim_start();
    words.starts_with("<command-name>") || words.starts_with("<local-command-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    const OLD: &str = "ff23b1e0-d7dd-4d69-8522-9e47431abb38";
    const NEW: &str = "306505f1-ed48-4685-bd9d-5cff75e4f1e3";

    /// A transcript in a folder of its own, gone with it.
    struct Kept(PathBuf);

    impl Kept {
        fn new(name: &str, lines: &[String]) -> Kept {
            let folder = std::env::temp_dir().join(format!("moonship-cut-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("{OLD}.jsonl")), lines.join("\n") + "\n").unwrap();
            Kept(folder)
        }

        fn file(&self) -> PathBuf {
            self.0.join(format!("{OLD}.jsonl"))
        }

        /// The records of the copy up to before `message`, by their ids.
        fn cut(&self, message: &str) -> Vec<String> {
            let copy = before(&self.file(), message, NEW).unwrap().expect("something was said before it");
            assert_eq!(copy, self.0.join(format!("{NEW}.jsonl")));
            let text = std::fs::read_to_string(&copy).unwrap();
            std::fs::remove_file(copy).unwrap();
            let records: Vec<J> = text.lines().map(|line| J::parse(line).unwrap()).collect();
            assert!(records.iter().all(|r| r.str("sessionId") == Some(NEW)), "{text}");
            records.iter().filter_map(|r| r.str("uuid").map(str::to_owned)).collect()
        }
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A record as Claude Code writes one: `more` stands after what each has.
    fn record(kind: &str, uuid: &str, parent: &str, more: &str) -> String {
        let parent = if parent.is_empty() { "null".to_owned() } else { format!("\"{parent}\"") };
        format!(r#"{{"parentUuid":{parent},"isSidechain":false,"type":"{kind}","uuid":"{uuid}","sessionId":"{OLD}"{more}}}"#)
    }

    fn says(uuid: &str, parent: &str, words: &str) -> String {
        record("user", uuid, parent, &format!(r#","message":{{"role":"user","content":"{words}"}}"#))
    }

    fn answers(uuid: &str, parent: &str, message: &str) -> String {
        record("assistant", uuid, parent, &format!(r#","message":{{"id":"{message}","role":"assistant","content":[]}}"#))
    }

    fn gives(uuid: &str, parent: &str, asked: &str) -> String {
        record("user", uuid, parent, &format!(r#","sourceToolAssistantUUID":"{asked}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"x","content":"ok"}}]}}"#))
    }

    #[test]
    fn a_copy_has_what_came_before_the_message_and_the_conversation_it_comes_from_is_as_it_was() {
        let lines = [
            r#"{"type":"permission-mode","permissionMode":"default","sessionId":"ff23b1e0-d7dd-4d69-8522-9e47431abb38"}"#.to_owned(),
            record("system", "s0", "", r#","subtype":"local_command""#),
            says("u1", "s0", "one"),
            r#"{"type":"file-history-snapshot","messageId":"u1","snapshot":{}}"#.to_owned(),
            answers("a1", "u1", "msg_1"),
            record("system", "s1", "a1", r#","subtype":"turn_duration""#),
            says("u2", "s1", "two"),
            answers("a2", "u2", "msg_2"),
        ];
        let kept = Kept::new("plain", &lines);
        let was = std::fs::read(kept.file()).unwrap();
        assert_eq!(kept.cut("u2"), ["s0", "u1", "a1", "s1"]);
        assert_eq!(std::fs::read(kept.file()).unwrap(), was);
        // Nothing was said before the first: a new conversation is before it.
        assert_eq!(before(&kept.file(), "u1", NEW).unwrap(), None);
        // One nobody wrote is not guessed at.
        assert!(before(&kept.file(), "u9", NEW).is_err());
        assert!(!kept.0.join(format!("{NEW}.jsonl")).exists());
    }

    #[test]
    fn tools_asked_for_at_once_come_along_with_what_each_gave_and_what_a_hook_said_of_it() {
        // Three commands of one answer: the line goes on from the last
        // result alone.
        let lines = [
            says("u1", "", "one"),
            answers("a1", "u1", "msg_1"),
            answers("a2", "a1", "msg_1"),
            answers("a3", "a2", "msg_1"),
            gives("r1", "a1", "a1"),
            record("attachment", "h1", "r1", r#","attachment":{"type":"hook_success"}"#),
            gives("r2", "a2", "a2"),
            record("attachment", "h2", "r2", r#","attachment":{"type":"hook_success"}"#),
            gives("r3", "a3", "a3"),
            answers("a4", "r3", "msg_2"),
            says("u2", "a4", "two"),
        ];
        assert_eq!(Kept::new("at-once", &lines).cut("u2"), ["u1", "a1", "a2", "a3", "r1", "h1", "r2", "h2", "r3", "a4"]);
    }

    #[test]
    fn a_copy_reaches_through_a_compaction_and_one_from_before_it_has_none_of_it() {
        let lines = [
            says("u1", "", "one"),
            answers("a1", "u1", "msg_1"),
            says("u2", "a1", "two"),
            answers("a2", "u2", "msg_2"),
            record("system", "c1", "", r#","subtype":"compact_boundary","logicalParentUuid":"a2""#),
            record("user", "c2", "c1", r#","isCompactSummary":true,"message":{"role":"user","content":"This went before."}"#),
            says("u3", "c2", "three"),
            answers("a3", "u3", "msg_3"),
            says("u4", "a3", "four"),
        ];
        let kept = Kept::new("compacted", &lines);
        assert_eq!(kept.cut("u4"), ["u1", "a1", "u2", "a2", "c1", "c2", "u3", "a3"]);
        assert_eq!(kept.cut("u3"), ["u1", "a1", "u2", "a2", "c1", "c2"]);
        assert_eq!(kept.cut("u2"), ["u1", "a1"]);
        // The same up to and with an answer, on either side of it.
        let ends = |last: &str| {
            let copy = compacted(&kept.file(), last, NEW).unwrap().unwrap();
            let text = std::fs::read_to_string(&copy).unwrap();
            std::fs::remove_file(copy).unwrap();
            text.lines().map(|line| J::parse(line).unwrap().str("uuid").unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(ends("a3"), ["u1", "a1", "u2", "a2", "c1", "c2", "u3", "a3"]);
        assert_eq!(ends("a1"), ["u1", "a1"]);
        assert!(compacted(&kept.file(), "a9", NEW).is_err());
        // Claude Code copies one that was not compacted itself, also where
        // someone only speaks of it.
        let plain = Kept::new("not-compacted", &[says("u1", "", "what is compact_boundary?"), answers("a1", "u1", "msg_1")]);
        assert_eq!(compacted(&plain.file(), "a1", NEW).unwrap(), None);
    }

    #[test]
    fn a_branch_left_behind_and_a_sub_agents_records_stay_behind() {
        let lines = [
            says("u1", "", "one"),
            answers("a1", "u1", "msg_1"),
            // Said, and gone back from with /rewind.
            says("x1", "a1", "not this"),
            answers("x2", "x1", "msg_x"),
            gives("x3", "x2", "x2"),
            // A sub-agent's, in the same file.
            record("user", "h1", "", r#","isSidechain":true,"message":{"role":"user","content":"look"}"#).replacen(r#""isSidechain":false,"#, "", 1),
            record("assistant", "h2", "h1", r#","isSidechain":true,"message":{"id":"msg_h","role":"assistant","content":[]}"#).replacen(r#""isSidechain":false,"#, "", 1),
            says("u2", "a1", "two"),
            answers("a2", "u2", "msg_2"),
            says("u3", "a2", "three"),
        ];
        assert_eq!(Kept::new("branch", &lines).cut("u3"), ["u1", "a1", "u2", "a2"]);
    }

    #[test]
    fn a_name_given_to_the_conversation_is_the_copys_too() {
        let lines = [
            says("u1", "", "one"),
            answers("a1", "u1", "msg_1"),
            says("u2", "a1", "two"),
            format!(r#"{{"type":"custom-title","customTitle":"first","sessionId":"{OLD}"}}"#),
            format!(r#"{{"type":"custom-title","customTitle":"the \"orbit\" one","sessionId":"{OLD}"}}"#),
            format!(r#"{{"type":"agent-name","agentName":"the \"orbit\" one","sessionId":"{OLD}"}}"#),
        ];
        let kept = Kept::new("named", &lines);
        let copy = before(&kept.file(), "u2", NEW).unwrap().unwrap();
        let text = std::fs::read_to_string(copy).unwrap();
        let last: Vec<&str> = text.lines().skip(2).collect();
        assert_eq!(last, [format!(r#"{{"type":"custom-title","customTitle":"the \"orbit\" one","sessionId":"{NEW}"}}"#), format!(r#"{{"type":"agent-name","agentName":"the \"orbit\" one","sessionId":"{NEW}"}}"#)]);
    }

    #[test]
    fn nothing_of_a_record_changes_but_the_conversation_it_names() {
        // The id as someone's words, and deeper in a record; a character cut
        // in half, as JavaScript cuts one; a record that names none; a last
        // line that is still being written.
        let lines = [
            format!(r#"{{"uuid":"u1","parentUuid":null,"type":"user","message":{{"role":"user","content":"\"sessionId\":\"{OLD}\" \ud83d"}},"more":{{"sessionId":"{OLD}"}}, "sessionId" : "{OLD}" ,"n":1.50}}"#),
            r#"{"uuid":"a1","parentUuid":"u1","type":"assistant","message":{"id":"msg_1","content":[]}}"#.to_owned(),
            says("u2", "a1", "two"),
            r#"{"uuid":"a2","parentUuid":"u2","type":"assi"#.to_owned(),
        ];
        let kept = Kept::new("bytes", &lines);
        let copy = before(&kept.file(), "u2", NEW).unwrap().unwrap();
        let expected = [
            format!(r#"{{"uuid":"u1","parentUuid":null,"type":"user","message":{{"role":"user","content":"\"sessionId\":\"{OLD}\" \ud83d"}},"more":{{"sessionId":"{OLD}"}}, "sessionId" : "{NEW}" ,"n":1.50}}"#),
            format!(r#"{{"sessionId":"{NEW}","uuid":"a1","parentUuid":"u1","type":"assistant","message":{{"id":"msg_1","content":[]}}}}"#),
        ];
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), expected.join("\n") + "\n");
        // A conversation that is there is never written over.
        assert!(before(&kept.file(), "u2", NEW).is_err());
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), expected.join("\n") + "\n");
    }

    #[test]
    fn commands_of_the_programs_own_before_the_first_message_are_nothing_said() {
        let lines = [
            record("user", "m1", "", r#","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>Not for you.</local-command-caveat>"}"#),
            says("m2", "m1", "<command-name>/model</command-name>"),
            says("m3", "m2", "<local-command-stdout>Set model to Haiku</local-command-stdout>"),
            says("u1", "m3", "one"),
            record("user", "i1", "u1", r#","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}"#),
            says("u2", "i1", "two"),
        ];
        let kept = Kept::new("commands", &lines);
        assert_eq!(before(&kept.file(), "u1", NEW).unwrap(), None);
        // One that was stopped before its answer was said all the same.
        assert_eq!(kept.cut("u2"), ["m1", "m2", "m3", "u1", "i1"]);
    }
}
