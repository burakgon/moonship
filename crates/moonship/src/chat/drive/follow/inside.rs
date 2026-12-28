//! What each sub-agent of a Claude Code in a Terminal does now (0.48). The
//! conversation's record does not tell it: Claude Code writes one for each
//! beside it, `SESSION/subagents/agent-ID.jsonl`. The end of that is read,
//! once a second at most and only while somebody looks.
use super::Follow;
use crate::chat::drive::Event;
use crate::chat::drive::claude::{held, iso_ms, model_name, tools};
use crate::chat::drive::side::{self, Lies};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How much of a record's end is read, and how often each is looked at.
const END: u64 = 64 << 10;
const EVERY: Duration = Duration::from_secs(1);
/// How many tokens more, or fewer, one has to hold for that to be told.
const NOTICED: f64 = 500.0;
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
    /// What was told of each last.
    told: HashMap<String, J>,
}

impl Inside {
    /// The records are in `folder` from here on.
    fn looks_in(&mut self, folder: PathBuf) {
        if folder != self.folder {
            *self = Inside { seen: self.seen, at: self.at, folder, ..Inside::default() };
        }
    }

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

    /// What is known of the sub-agent `name`, whose step is `step`, by the
    /// `end` of its record: none where nothing of it is another than was told.
    fn knows(&mut self, step: &str, name: &str, end: &[u8]) -> Option<J> {
        let mut more = answered(end).with("id", name).with("opens", true);
        let told = self.told.get(step);
        let near = |tokens: f64| told.and_then(|told| told.num("tokens")).is_some_and(|before| (tokens - before).abs() < NOTICED);
        if more.num("tokens").is_some_and(near)
            && let Some(before) = told.and_then(|told| told.get("tokens")).cloned()
        {
            more.set("tokens", before);
        }
        if told == Some(&more) {
            return None;
        }
        self.told.insert(step.to_owned(), more.clone());
        Some(more)
    }
}

impl Follow {
    /// Somebody looks now, or nobody any more: then nothing is known soon.
    pub(super) fn looked_inside(&mut self, seen: bool) {
        self.inside.seen = seen;
        if seen {
            self.look_live(Instant::now());
            return self.look_inside(Instant::now());
        }
        self.inside.at = None;
        self.live.rests();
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
        let folder = side::folder(path);
        self.inside.looks_in(folder.clone());
        for one in subagents {
            let named = if one.task.is_empty() { self.inside.name(&one.step) } else { Some(one.task.clone()) };
            let Some(name) = named.filter(|name| name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))) else { continue };
            let path = folder.join(format!("agent-{name}.jsonl"));
            let Ok(size) = std::fs::metadata(&path).map(|meta| meta.len()) else { continue };
            if self.inside.read.insert(one.step.clone(), size) == Some(size) {
                continue;
            }
            let end = end_of(&path).unwrap_or_default();
            let (own, last) = at_what(&end, &self.told.folder);
            if let Some(more) = self.inside.knows(&one.step, &name, &end) {
                self.events.push(Event::Agent { step: one.step.clone(), more });
            }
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

impl Follow {
    /// What the commands printed that run now, while somebody looks.
    pub(super) fn look_live(&mut self, now: Instant) {
        if !self.inside.seen || self.quiet.is_some() {
            return self.live.rests();
        }
        let mut runs = self.reader.runs();
        runs.extend(self.beside.iter().cloned());
        self.events.extend(self.live.look(now, self.told.pid, &runs));
    }

    /// Where the sub-agent of `step` is written down.
    pub(super) fn lies(&mut self, step: &J) -> Lies {
        let (Some(id), Some(record), Some("agent")) = (step.str("id"), &self.path, step.str("verb")) else { return Lies::Inside };
        if let Some((name, steps)) = self.reader.sub_agent(id) {
            return side::lies(record, &self.told.folder, step, Some(name), steps.to_vec());
        }
        let known = step.get(tools::AGENT).and_then(|agent| agent.str("id")).map(str::to_owned);
        let name = known.or_else(|| {
            self.inside.looks_in(side::folder(record));
            self.inside.name(id)
        });
        side::lies(record, &self.told.folder, step, name.as_deref(), vec![(id.to_owned(), step.num("began").unwrap_or(0.0))])
    }
}

/// The end of the file at `path`.
pub(in crate::chat::drive) fn end_of(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(END))).ok()?;
    let mut end = Vec::new();
    file.take(END).read_to_end(&mut end).ok()?;
    Some(end)
}

/// What the last answer in the `end` of a sub-agent's record says of it: its
/// kind, the model that gives it, how hard that thinks, and the tokens it
/// holds.
pub(in crate::chat::drive) fn answered(end: &[u8]) -> J {
    let answer = |line: &[u8]| {
        let head = &line[..line.len().min(256)];
        let record = (!head.starts_with(b"{\"type\":\"api-request")).then(|| std::str::from_utf8(line).ok().and_then(J::parse_agent)).flatten()?;
        let message = record.get("message").filter(|_| record.str("type") == Some("assistant"))?;
        let model = message.str("model").filter(|model| !model.is_empty() && !model.starts_with('<'))?;
        let mut agent = J::obj().with("model", model_name(model));
        if let Some(kind) = record.str("attributionAgent").filter(|kind| !kind.is_empty()) {
            agent.set("type", kind);
        }
        if let Some(effort) = record.str("effort") {
            agent.set("effort", effort);
        }
        if let Some(tokens) = message.get("usage").map(held).filter(|tokens| *tokens > 0.0) {
            agent.set("tokens", tokens);
        }
        Some(agent)
    };
    end.split(|byte| *byte == b'\n').rev().find_map(answer).unwrap_or_else(J::obj)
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

    #[test]
    fn its_last_answer_says_its_kind_its_model_and_what_it_holds_and_that_is_told_once() {
        let says = |more: &str, model: &str, tokens: u32| format!(r#"{{"parentUuid":null,"isSidechain":true,"type":"assistant","message":{{"model":"{model}","content":[],"usage":{{"input_tokens":{tokens},"cache_read_input_tokens":100}}}}{more}}}"#) + "\n";
        let kind = r#","effort":"high","attributionAgent":"Explore""#;
        let first = says(kind, "claude-haiku-5-5", 1000);
        assert_eq!(answered(b""), J::obj());
        assert_eq!(answered(&first.as_bytes()[20..]), J::obj());
        // What Claude Code writes itself is no answer of a model.
        let record = first + &says("", "<synthetic>", 9) + "{\"type\":\"api-request\"}\n{\"type\":\"user\",\"message\":{\"model\":\"x\"}}\n";
        let mut inside = Inside::default();
        let told = inside.knows("t1", "a1", record.as_bytes()).unwrap();
        assert_eq!(told.text(), r#"{"model":"Haiku 5.5","type":"Explore","effort":"high","tokens":1100,"id":"a1","opens":true}"#);
        assert_eq!(inside.knows("t1", "a1", record.as_bytes()), None);
        // A few tokens more are not told, many are; and another model is.
        assert_eq!(inside.knows("t1", "a1", (record.clone() + &says(kind, "claude-haiku-5-5", 1400)).as_bytes()), None);
        assert_eq!(inside.knows("t1", "a1", (record.clone() + &says(kind, "claude-haiku-5-5", 1700)).as_bytes()).unwrap().num("tokens"), Some(1800.0));
        assert_eq!(inside.knows("t1", "a1", (record + &says(kind, "claude-opus-5-6", 1700)).as_bytes()).unwrap().str("model"), Some("Opus 5.6"));
    }
}
