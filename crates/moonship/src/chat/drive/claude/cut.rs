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
    /// Of a message that was read while Claude worked: the id it was sent
    /// with.
    read: Option<String>,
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

/// What a conversation is called.
#[derive(Debug, Default, PartialEq, Eq)]
struct Names {
    /// As its person gave it a name (`/rename`).
    given: Option<String>,
    /// As Claude Code calls it by itself: after its first message, and never
    /// again in a copy that has messages already.
    made: Option<String>,
}

/// Copies what came before record `message` of the transcript `file` into
/// one of the conversation `session`, in the same folder, under the name the
/// conversation has. None where nothing was said before it.
pub fn before(file: &Path, message: &str, session: &str) -> io::Result<Option<PathBuf>> {
    let bytes = std::fs::read(file)?;
    let (mut rows, names) = up_to(&bytes, message)?;
    let above = rows.pop().and_then(|row| row.parent);
    copy(file, &rows, above, session, &names)
}

/// Copies the conversation as it stood while the transcript `file` was `size`
/// bytes long, and what Claude Code had yet to write down of it then, into one
/// of the conversation `session`: it was gone back in since (`rewinds`), which
/// the program says in a line of its own, and what went stays in the file.
pub fn as_it_stood(file: &Path, size: u64, session: &str) -> io::Result<Option<PathBuf>> {
    let bytes = std::fs::read(file)?;
    let last = stood(&bytes, size).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "nothing was said in it"))?;
    let (rows, names) = up_to(&bytes, &last)?;
    copy(file, &rows, Some(last), session, &names)
}

/// The record that the conversation ended with then.
fn stood(bytes: &[u8], size: u64) -> Option<String> {
    let (mut last, mut at) = (None, 0);
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let since = at >= size;
        at += line.len() as u64;
        let Ok(line) = std::str::from_utf8(line) else { continue };
        let Some(record) = json::parse_lenient(line) else { continue };
        let is = |name: &str| record.get(name).is_some_and(|value| &line[value.start..value.end] == "true");
        let text = |name: &str| record.get(name).and_then(Value::as_str).map(str::to_owned);
        // The line that says so names the record it goes on from, none from
        // its beginning.
        if is("rewound") && text("type").as_deref() == Some("last-prompt") {
            if since {
                break;
            }
            last = text("leafUuid");
        } else if !is("isSidechain") {
            last = text("uuid").or(last);
        }
    }
    last
}

/// The same with record `last` as the end of it, where Claude Code makes no
/// such copy itself: where the conversation was compacted, or `last` is no
/// answer, but what a tool gave before a message that was read midway. None
/// where it does. It goes on beside the other, so the name that Claude Code
/// made for that one is not its own.
pub fn up_to_it(file: &Path, last: &str, session: &str) -> io::Result<Option<PathBuf>> {
    let bytes = std::fs::read(file)?;
    let is = |line: &str, key: &str, value: &str| line.contains(value) && json::parse_lenient(line).is_some_and(|record| record.get(key).and_then(Value::as_str) == Some(value));
    let answer = |line: &str| is(line, "uuid", last) && is(line, "type", "assistant");
    if !lines(&bytes).any(|line| is(line, "subtype", "compact_boundary")) && lines(&bytes).any(answer) {
        return Ok(None);
    }
    let (rows, names) = up_to(&bytes, last)?;
    let last = rows.last().map(|row| row.uuid.clone());
    copy(file, &rows, last, session, &Names { made: None, ..names })
}

fn lines(bytes: &[u8]) -> impl Iterator<Item = &str> {
    bytes.split(|b| *b == b'\n').filter_map(|line| std::str::from_utf8(line).ok()).filter(|line| !line.trim().is_empty())
}

/// The records of a transcript up to and with record `last`, or the message
/// that was sent with that id, and what the conversation is called, which may
/// stand after it.
fn up_to<'a>(bytes: &'a [u8], last: &str) -> io::Result<(Vec<Row<'a>>, Names)> {
    let (mut rows, mut found, mut names) = (Vec::new(), false, Names::default());
    for line in lines(bytes) {
        let Some(record) = json::parse_lenient(line) else { continue };
        names.take(&record);
        if found {
            continue;
        }
        let Some(row) = row(line, &record) else { continue };
        found = row.uuid == last || row.read.as_deref() == Some(last);
        rows.push(row);
    }
    if !found {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the transcript has no such message"));
    }
    Ok((rows, names))
}

/// Writes the line of records from `above` up, and what hangs beside it.
fn copy(file: &Path, rows: &[Row], above: Option<String>, session: &str, names: &Names) -> io::Result<Option<PathBuf>> {
    let kept = kept(rows, above);
    let kept: Vec<&Row> = rows.iter().filter(|row| kept.contains(row.uuid.as_str())).collect();
    if !kept.iter().any(|row| row.said) {
        return Ok(None);
    }
    let path = file.with_file_name(format!("{session}.jsonl"));
    let made = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    let written = write(made, &kept, session, names);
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

fn write(made: std::fs::File, kept: &[&Row], session: &str, names: &Names) -> io::Result<()> {
    let mut to = BufWriter::new(made);
    let id = format!("\"{session}\"");
    for row in kept {
        let (before, id, after) = match row.session {
            Ok((start, end)) => (&row.line[..start], id.clone(), &row.line[end..]),
            Err(at) => (&row.line[..at], format!("\"sessionId\":{id},"), &row.line[at..]),
        };
        writeln!(to, "{before}{id}{after}")?;
    }
    let named = |kind: &str, key: &str, name: &str| crate::chat::js::J::obj().with("type", kind).with(key, name).with("sessionId", session).text();
    if let Some(name) = &names.made {
        writeln!(to, "{}", named("ai-title", "aiTitle", name))?;
    }
    if let Some(name) = &names.given {
        writeln!(to, "{}\n{}", named("custom-title", "customTitle", name), named("agent-name", "agentName", name))?;
    }
    to.flush()
}

impl Names {
    /// What `record` says of them: the last of each kind counts.
    fn take(&mut self, record: &Value) {
        let text = |key: &str| record.get(key).and_then(Value::as_str);
        let (name, key) = match text("type") {
            Some("custom-title") => (&mut self.given, "customTitle"),
            Some("ai-title") => (&mut self.made, "aiTitle"),
            _ => return,
        };
        if let Some(said) = text(key) {
            *name = Some(said.to_owned());
        }
    }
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
    let queued = record.get("attachment").filter(|attachment| attachment.get("type").and_then(Value::as_str) == Some("queued_command"));
    Some(Row {
        line,
        uuid,
        read: queued.and_then(|attachment| attachment.get("source_uuid")).and_then(Value::as_str).map(str::to_owned),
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
            let copy = up_to_it(&kept.file(), last, NEW).unwrap().unwrap();
            let text = std::fs::read_to_string(&copy).unwrap();
            std::fs::remove_file(copy).unwrap();
            text.lines().map(|line| J::parse(line).unwrap().str("uuid").unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(ends("a3"), ["u1", "a1", "u2", "a2", "c1", "c2", "u3", "a3"]);
        assert_eq!(ends("a1"), ["u1", "a1"]);
        assert!(up_to_it(&kept.file(), "a9", NEW).is_err());
        // Claude Code copies one that was not compacted itself, also where
        // someone only speaks of it.
        let plain = Kept::new("not-compacted", &[says("u1", "", "what is compact_boundary?"), answers("a1", "u1", "msg_1")]);
        assert_eq!(up_to_it(&plain.file(), "a1", NEW).unwrap(), None);
    }

    /// What was sent while Claude worked is an attachment there, with an id of
    /// its own beside the one it was sent with; what the tool before it gave
    /// stays.
    #[test]
    fn a_copy_ends_before_a_message_that_was_read_while_claude_worked() {
        let lines = [
            says("u1", "", "one"),
            answers("a1", "u1", "msg_1"),
            gives("r1", "a1", "a1"),
            record("attachment", "q1", "r1", r#","attachment":{"type":"queued_command","prompt":"and this","source_uuid":"s1"}"#),
            answers("a2", "q1", "msg_2"),
        ];
        let kept = Kept::new("midway", &lines);
        for name in ["s1", "q1"] {
            assert_eq!(kept.cut(name), ["u1", "a1", "r1"]);
        }
        // Claude Code ends a copy of its own with an answer alone.
        let copy = up_to_it(&kept.file(), "r1", NEW).unwrap().unwrap();
        let text = std::fs::read_to_string(&copy).unwrap();
        std::fs::remove_file(copy).unwrap();
        assert_eq!(text.lines().map(|line| J::parse(line).unwrap().str("uuid").unwrap().to_owned()).collect::<Vec<_>>(), ["u1", "a1", "r1"]);
        assert_eq!(up_to_it(&kept.file(), "a1", NEW).unwrap(), None);
    }

    /// Gone back in inside the program that runs, the file keeps what went, and
    /// says that it did: an undo has all of it, also what was written down a
    /// moment later than the size of the file was looked at.
    #[test]
    fn a_conversation_that_was_gone_back_in_is_copied_as_it_stood_before_that() {
        let went = |last: &str, cut: &str| format!(r#"{{"type":"last-prompt","lastPrompt":"two","leafUuid":{last},"explicit":true,"rewound":true,"cutUuid":"{cut}","sessionId":"{OLD}"}}"#);
        let plain = |last: &str| format!(r#"{{"type":"last-prompt","lastPrompt":"one","leafUuid":"{last}","sessionId":"{OLD}"}}"#);
        let mut lines = vec![says("u1", "", "one"), answers("a1", "u1", "msg_1"), plain("a1"), says("u2", "a1", "two"), answers("a2", "u2", "msg_2"), says("u3", "a2", "three")];
        let size = |lines: &[String]| lines.iter().map(|line| line.len() as u64 + 1).sum::<u64>();
        let before = size(&lines);
        // Written down late, then the two messages went, the last one first.
        lines.extend([answers("a3", "u3", "msg_3"), went("\"a2\"", "u3"), went("\"a1\"", "u2")]);
        let ends = |lines: &[String], size: u64| {
            let kept = Kept::new("stood", lines);
            let copy = as_it_stood(&kept.file(), size, NEW).unwrap().unwrap();
            let text = std::fs::read_to_string(copy).unwrap();
            text.lines().map(|line| J::parse(line).unwrap().str("uuid").unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(ends(&lines, before), ["u1", "a1", "u2", "a2", "u3", "a3"]);
        // Gone back in again, before anything was said: as it stood after the
        // first time; and once something was, with that.
        let after = size(&lines);
        assert_eq!(ends(&lines, after), ["u1", "a1"]);
        lines.extend([says("u4", "a1", "four"), answers("a4", "u4", "msg_4")]);
        let later = size(&lines);
        lines.push(went("null", "u1"));
        assert_eq!(ends(&lines, later), ["u1", "a1", "u4", "a4"]);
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

    /// Claude Code calls a conversation after its first message alone. A copy
    /// that went on without the name was "Claude Code" from then on.
    #[test]
    fn a_name_claude_code_made_goes_on_with_the_conversation_and_not_with_a_fork() {
        let made = |name: &str| format!(r#"{{"type":"ai-title","aiTitle":"{name}","sessionId":"{OLD}"}}"#);
        let mut lines = vec![says("u1", "", "one"), made("Early"), answers("a1", "u1", "msg_1"), says("u2", "a1", "two"), answers("a2", "u2", "msg_2"), made("Login rework")];
        let after = |lines: &[String], copy: &PathBuf| std::fs::read_to_string(copy).unwrap().lines().skip(lines.iter().filter(|l| l.contains("\"uuid\"")).count()).map(str::to_owned).collect::<Vec<_>>();
        let named = format!(r#"{{"type":"ai-title","aiTitle":"Login rework","sessionId":"{NEW}"}}"#);
        let kept = Kept::new("made", &lines);
        assert_eq!(after(&lines[..3], &before(&kept.file(), "u2", NEW).unwrap().unwrap()), [named.as_str()]);
        // With one that its person gave it, that one still goes before it.
        lines.push(format!(r#"{{"type":"custom-title","customTitle":"Mine","sessionId":"{OLD}"}}"#));
        let kept = Kept::new("made-given", &lines);
        let copy = before(&kept.file(), "u2", NEW).unwrap().unwrap();
        assert_eq!(after(&lines[..3], &copy), [named, format!(r#"{{"type":"custom-title","customTitle":"Mine","sessionId":"{NEW}"}}"#), format!(r#"{{"type":"agent-name","agentName":"Mine","sessionId":"{NEW}"}}"#)]);
        assert_eq!(crate::conversations::claude::named(&copy), Some((true, "Mine".into())));
        // A copy in the middle of a turn is another conversation beside it.
        let kept = Kept::new("made-fork", &lines);
        let fork = up_to_it(&kept.file(), "u2", NEW).unwrap().unwrap();
        assert!(!std::fs::read_to_string(fork).unwrap().contains("ai-title"));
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
