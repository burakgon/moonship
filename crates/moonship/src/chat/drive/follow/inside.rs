//! What each sub-agent of a Claude Code in a Terminal does now (0.48). The
//! conversation's record does not tell it: Claude Code writes one for each
//! beside it, `SESSION/subagents/agent-ID.jsonl`. The end of that is read,
//! once a second at most and only while somebody looks.
use super::Follow;
use crate::chat::drive::Event;
use crate::chat::drive::claude::{iso_ms, tools};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How much of a record's end is read, and how often each is looked at.
const END: u64 = 64 << 10;
const EVERY: Duration = Duration::from_secs(1);
/// What is written later than this after one ended, in milliseconds, it wrote
/// as it went on.
const AFTER: f64 = 2000.0;

#[derive(Debug, Default)]
pub(super) struct Inside {
    /// Somebody looks, and when it is looked at next.
    seen: bool,
    at: Option<Instant>,
    /// The folder the records are in; how long each was as it was read last,
    /// by the step of its sub-agent.
    folder: PathBuf,
    read: HashMap<String, u64>,
    /// Whose step began each, where that is not known otherwise, by the notes
    /// beside the records (`agent-ID.meta.json`), each read once.
    begun: HashMap<String, String>,
    notes: HashSet<String>,
}

impl Inside {
    /// The name Claude has for the sub-agent of step `step`, as the notes say.
    fn name(&mut self, step: &str) -> Option<String> {
        if !self.begun.contains_key(step) {
            for entry in std::fs::read_dir(&self.folder).ok()?.flatten() {
                let file = entry.file_name().to_string_lossy().into_owned();
                let Some(name) = file.strip_prefix("agent-").and_then(|file| file.strip_suffix(".meta.json")) else { continue };
                if self.notes.contains(name) {
                    continue;
                }
                let note = std::fs::read_to_string(entry.path()).ok().and_then(|note| J::parse_agent(&note));
                if let Some(of) = note.as_ref().and_then(|note| note.str("toolUseId")) {
                    self.begun.insert(of.to_owned(), name.to_owned());
                    self.notes.insert(name.to_owned());
                }
            }
        }
        self.begun.get(step).cloned()
    }
}

impl Follow {
    /// Somebody looks now, or nobody any more: then nothing is known soon.
    pub(super) fn looked_inside(&mut self, seen: bool) {
        self.inside.seen = seen;
        if seen {
            return self.look_inside(Instant::now());
        }
        self.inside.at = None;
        for (step, _) in self.inside.read.drain() {
            self.events.push(Event::Inside { step, own: Vec::new(), last: 0.0 });
        }
    }

    /// Looks at the sub-agents whose records grew.
    pub(super) fn look_inside(&mut self, now: Instant) {
        if !self.inside.seen || self.quiet.is_some() || self.inside.at.is_some_and(|at| now < at) {
            return;
        }
        self.inside.at = Some(now + EVERY);
        let subagents = self.reader.subagents();
        self.inside.read.retain(|step, _| subagents.iter().any(|one| one.step == *step));
        let Some(path) = self.path.as_ref().filter(|_| !subagents.is_empty()) else { return };
        let folder = path.with_extension("").join("subagents");
        if folder != self.inside.folder {
            self.inside = Inside { seen: true, at: self.inside.at, folder: folder.clone(), ..Inside::default() };
        }
        for one in subagents {
            let named = if one.task.is_empty() { self.inside.name(&one.step) } else { Some(one.task.clone()) };
            let Some(name) = named.filter(|name| name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))) else { continue };
            let path = folder.join(format!("agent-{name}.jsonl"));
            let Ok(size) = std::fs::metadata(&path).map(|meta| meta.len()) else { continue };
            if self.inside.read.insert(one.step.clone(), size) == Some(size) {
                continue;
            }
            let (own, last) = end_of(&path).map_or((Vec::new(), 0.0), |end| at_what(&end, &self.told.folder));
            if let Some(ended) = one.ended {
                if last <= ended + AFTER {
                    continue;
                }
                self.reader.works_again(&one.task, None);
                self.tell();
            }
            self.events.push(Event::Inside { step: one.step, own, last });
        }
    }
}

/// The end of the file at `path`.
fn end_of(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(END))).ok()?;
    let mut end = Vec::new();
    file.take(END).read_to_end(&mut end).ok()?;
    Some(end)
}

/// What a sub-agent is at, by the `end` of its record: its tools that have no
/// result yet, the newest first, each as the step it would be, else what it
/// wrote last, and the last tool that is through; and when that was. A line
/// cut at the beginning, or not whole yet, tells nothing.
fn at_what(end: &[u8], folder: &str) -> (Vec<J>, f64) {
    let (mut own, mut did, mut newest, mut last) = (Vec::<(J, String)>::new(), None, None, 0.0_f64);
    // Its requests are written there, too.
    for line in end.split(|byte| *byte == b'\n').filter(|line| !line.starts_with(b"{\"type\":\"api-request")) {
        let Some(record) = std::str::from_utf8(line).ok().and_then(J::parse_agent) else { continue };
        if !matches!(record.str("type"), Some("assistant" | "user")) {
            continue;
        }
        let when = record.str("timestamp").and_then(iso_ms).unwrap_or(last);
        last = last.max(when);
        newest = record.str("uuid").map(|id| J::obj().with("id", id).with("kind", "text"));
        for block in record.get("message").map(|message| message.arr("content")).unwrap_or_default() {
            let id = |of: &str| block.str(of).unwrap_or_default().to_owned();
            match (block.str("type"), block.str("name")) {
                (Some("tool_use"), Some(name)) if !tools::Tasks::keeps(name) => {
                    let input = block.get("input").cloned().unwrap_or_default();
                    let step = tools::begun(&id("id"), name, &input, folder).with("began", when);
                    let done = tools::done(&step, name, &input, folder);
                    own.insert(0, (step, done));
                }
                (Some("tool_result"), _) => {
                    let through = own.iter().position(|(step, _)| step.str("id") == block.str("tool_use_id"));
                    did = through.map(|at| own.remove(at)).map(|(step, done)| step.with("title", done).with("state", "done")).or(did);
                }
                _ => {}
            }
        }
    }
    if own.is_empty() {
        return (newest.into_iter().chain(did).collect(), last);
    }
    (own.into_iter().map(|(step, _)| step).collect(), last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_its_record_says_what_a_sub_agent_is_at() {
        let line = |second: u32, kind: &str, content: &str| format!(r#"{{"parentUuid":null,"isSidechain":true,"type":"{kind}","uuid":"r{second}","timestamp":"2026-12-26T10:00:{second:02}.000Z","message":{{"content":[{content}]}}}}"#) + "\n";
        let call = |id: &str, name: &str, input: &str| format!(r#"{{"type":"tool_use","id":"{id}","name":"{name}","input":{input}}}"#);
        let result = |id: &str| format!(r#"{{"type":"tool_result","tool_use_id":"{id}","content":"ok"}}"#);
        let mut record = line(1, "user", r#"{"type":"text","text":"Look"}"#);
        let at = |record: &str| {
            let (own, last) = at_what(record.as_bytes(), "/orbit");
            let words = |step: &J| step.str("title").map_or_else(|| step.str("id").unwrap_or_default().to_owned(), |title| format!("{title} {}", step.str("about").or_else(|| step.str("what")).unwrap_or_default()));
            (own.iter().map(words).collect::<Vec<_>>().join(", "), last % 60_000.)
        };
        assert_eq!(at(&record), ("r1".into(), 1000.));
        record += &line(2, "assistant", &call("t1", "Bash", r#"{"command":"make","description":"Build it"}"#));
        record += &line(3, "assistant", &call("t2", "Read", r#"{"file_path":"/orbit/a.rs"}"#));
        // Its list of tasks is none of what it does.
        record += &line(4, "assistant", &call("t3", "TodoWrite", r#"{"todos":[]}"#));
        record += "{\"type\":\"api-request\",\"id\":\"q\"}\n";
        assert_eq!(at(&record), ("Reading a.rs, Running Build it".into(), 4000.));
        record += &line(5, "user", &result("t2"));
        assert_eq!(at(&record), ("Running Build it".into(), 5000.));
        // It thinks, and what it did last is known, also once it wrote again.
        record += &line(6, "user", &result("t1"));
        assert_eq!(at(&record), ("r6, Ran Build it".into(), 6000.));
        // A line not whole yet, and one whose beginning is not read.
        record += &line(7, "assistant", &call("t4", "Bash", r#"{"command":"make"}"#)).trim_end().replace("}]}}", "");
        assert_eq!(at(&record[30..]), ("r6, Ran Build it".into(), 6000.));
        assert_eq!(at_what(b"", "/orbit"), (vec![], 0.));

        let path = std::env::temp_dir().join(format!("ms-inside-{}", std::process::id()));
        std::fs::write(&path, "x".repeat(100_000) + "\n" + &record).unwrap();
        let end = end_of(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((end.len() as u64, at(&String::from_utf8(end).unwrap()).0), (END, "r6, Ran Build it".into()));
    }
}
