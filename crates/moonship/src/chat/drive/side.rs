//! A sub-agent's whole conversation (0.51), as Claude Code writes it down:
//! beside the record of the conversation it was begun in, one file for each,
//! `SESSION/subagents/agent-ID.jsonl`, with a note on it
//! (`agent-ID.meta.json`). It is read by the same reader as that one
//! ([`Transcript`]), whole once and then as it grows, and what it tells goes to
//! a file that has no name and ends with this program: a record of a hundred
//! megabytes takes little memory.

use super::Event;
use super::live::Runs;
use super::transcript::Transcript;
use crate::chat::journal::Journal;
use crate::chat::js::J;
use crate::chat::pictures::Book;
use crate::chat::talk::now::WROTE;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// How much of a record's end is told with what the tools printed. Of what is
/// before that a step says that it left it out.
const KEPT: u64 = if cfg!(test) { 256 << 10 } else { 16 << 20 };
/// How much is read at once.
const CHUNK: usize = 1 << 20;
/// Told of a record that is not there any more.
pub const GONE: &str = "What this sub-agent said and did is no longer on this computer.";

/// Where the conversation of a sub-agent is.
#[derive(Debug, Clone, PartialEq)]
pub enum Lies {
    /// What there is of it are items of the chat.
    Inside,
    /// Nothing of it was written yet.
    Awaited,
    /// It is not there any more.
    Gone,
    At(Place),
}

/// Where it is written down.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// Its record, and the folder its work is told from.
    pub path: PathBuf,
    pub folder: String,
    /// The steps it worked for, with when each began: one that was sent another
    /// message once it had ended has several.
    pub steps: Vec<(String, f64)>,
}

/// Whether Claude's name for a sub-agent may be part of a file's.
fn valid(name: &str) -> bool {
    (1..=128).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// The folder of the sub-agents of the conversation written down at `record`.
pub fn folder(record: &Path) -> PathBuf {
    record.with_extension("").join("subagents")
}

/// The record of the sub-agent Claude calls `name`, begun in the conversation
/// written down at `record`, or in the one that is a copy of.
pub fn record_of(record: &Path, name: &str) -> Option<PathBuf> {
    let file = format!("agent-{name}.jsonl");
    let own = folder(record).join(&file);
    if !valid(name) || own.is_file() {
        return valid(name).then_some(own);
    }
    // A member of a workflow's run is kept with that.
    let runs = std::fs::read_dir(folder(record).join("workflows")).into_iter().flatten().flatten();
    if let Some(member) = runs.map(|run| run.path().join(&file)).find(|path| path.is_file()) {
        return Some(member);
    }
    let beside = std::fs::read_dir(record.parent()?).ok()?.flatten().map(|entry| entry.path().join("subagents").join(&file));
    beside.into_iter().find(|path| path.is_file())
}

/// The records of all sub-agents of the conversation written down at `record`.
pub fn records(record: &Path) -> Vec<PathBuf> {
    let own = folder(record);
    let runs = std::fs::read_dir(own.join("workflows")).into_iter().flatten().flatten().map(|run| run.path());
    let files = runs.chain([own]).filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten().map(|entry| entry.path());
    files.filter(|path| path.extension().is_some_and(|kind| kind == "jsonl")).collect()
}

/// Where the sub-agent of `step` is written down that the conversation in
/// `record` began: Claude calls it `name`, where that is known, and it worked
/// for `steps`.
pub fn lies(record: &Path, folder: &str, step: &J, name: Option<&str>, steps: Vec<(String, f64)>) -> Lies {
    match name.and_then(|name| record_of(record, name)) {
        Some(path) => Lies::At(Place { path, folder: folder.to_owned(), steps }),
        None if step.str("state") == Some("doing") => Lies::Awaited,
        None => Lies::Gone,
    }
}

/// The sub-agent that the tool call `step` began, by the notes in `folder`:
/// Claude's name for it.
pub fn begun_by(folder: &Path, step: &str) -> Option<String> {
    let note = |entry: &std::fs::DirEntry| {
        let file = entry.file_name().to_string_lossy().into_owned();
        let name = file.strip_prefix("agent-")?.strip_suffix(".meta.json")?.to_owned();
        let note = J::parse_agent(&std::fs::read_to_string(entry.path()).ok()?)?;
        (note.str("toolUseId") == Some(step)).then_some(name)
    };
    std::fs::read_dir(folder).ok()?.flatten().find_map(|entry| note(&entry))
}

/// An item it told: where it is kept, when it came about, and the step it lies
/// in, where that is not the sub-agent's own.
#[derive(Debug)]
struct Row {
    place: (u64, u32),
    when: f64,
    within: Option<String>,
}

/// What came as more of it was read: the items that are new or another now, by
/// their numbers, and those that are no more.
#[derive(Debug, Default)]
pub struct News {
    pub items: Vec<usize>,
    pub gone: Vec<String>,
}

/// The conversation of a sub-agent, as far as it was read.
#[derive(Debug)]
pub struct Side {
    place: Place,
    reader: Transcript,
    file: Option<u64>,
    read: u64,
    partial: Vec<u8>,
    kept: Journal,
    rows: Vec<Option<Row>>,
    at: HashMap<String, usize>,
    /// It said or did something: what came before that is what it was given.
    began: bool,
    given: Vec<String>,
    steps: usize,
    /// The kind it was begun as, by the note beside its record.
    kind: Option<String>,
}

impl Side {
    /// The conversation at `place`, of which nothing was read yet.
    pub fn new(place: Place) -> Result<Side, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!("moonship-side-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let kept = Journal::fleeting(&path, &J::obj()).map_err(|_| "This computer has no room to read it. Free some, then try again.")?;
        let reader = Self::reader(&place);
        let note = std::fs::read_to_string(place.path.with_extension("meta.json")).ok().and_then(|note| J::parse_agent(&note));
        let kind = note.as_ref().and_then(|note| note.str("agentType")).filter(|kind| !kind.is_empty()).map(str::to_owned);
        Ok(Side { kind, place, reader, file: None, read: 0, partial: Vec::new(), kept, rows: Vec::new(), at: HashMap::new(), began: false, given: Vec::new(), steps: 0 })
    }

    fn reader(place: &Place) -> Transcript {
        let mut reader = Transcript::new(&place.folder);
        reader.side = true;
        reader
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    /// The steps it worked for are these now: the items that lie in another by
    /// that.
    pub fn works_for(&mut self, steps: Vec<(String, f64)>) -> Vec<usize> {
        if self.place.steps == steps {
            return Vec::new();
        }
        let before = std::mem::replace(&mut self.place.steps, steps);
        let moved = |row: &Row| row.within.is_none() && step_at(&before, row.when) != step_at(&self.place.steps, row.when);
        (0..self.rows.len()).filter(|&at| self.rows[at].as_ref().is_some_and(moved)).collect()
    }

    /// The same of a sub-agent it began itself, by one of that one's steps.
    pub fn began(&self, step: &str) -> Option<Vec<(String, f64)>> {
        self.reader.sub_agent(step).map(|(_, steps)| steps.to_vec())
    }

    /// Reads at most `most` of what was written since. None where the record
    /// is gone.
    pub fn grow(&mut self, most: u64) -> Option<News> {
        let mut file = std::fs::File::open(&self.place.path).ok()?;
        let meta = file.metadata().ok()?;
        let identity = meta.ino() ^ (meta.dev() << 32);
        let mut news = News::default();
        // Another took its place, as where an earlier point was gone back to.
        if self.file.is_some_and(|file| file != identity) || meta.len() < self.read {
            self.reader = Self::reader(&self.place);
            (self.read, self.began, self.steps) = (0, false, 0);
            self.partial.clear();
            self.given.clear();
            self.rows.clear();
            news.gone.extend(self.at.drain().map(|(id, _)| id));
        }
        self.file = Some(identity);
        let size = meta.len().min(self.read.saturating_add(most));
        if size == self.read || file.seek(SeekFrom::Start(self.read)).is_err() {
            return Some(news);
        }
        let book = Book::new(&self.place.path, &meta);
        let mut buffer = vec![0u8; CHUNK.min((size - self.read) as usize)];
        while self.read < size {
            let want = buffer.len().min((size - self.read) as usize);
            let Ok(n) = file.read(&mut buffer[..want]) else { break };
            if n == 0 {
                break;
            }
            let mut start = 0;
            for end in buffer[..n].iter().enumerate().filter(|(_, byte)| **byte == b'\n').map(|(at, _)| at) {
                self.reader.lean = self.read + (end as u64) + KEPT < meta.len();
                let before = self.partial.len();
                self.reader.here = Some((book.clone(), self.read + start as u64 - before as u64, before + end - start));
                if before == 0 {
                    self.reader.line(&buffer[start..end]);
                } else {
                    self.partial.extend_from_slice(&buffer[start..end]);
                    let line = std::mem::take(&mut self.partial);
                    self.reader.line(&line);
                }
                start = end + 1;
                self.took(&mut news);
            }
            // A line not yet whole waits for its end.
            self.partial.extend_from_slice(&buffer[start..n]);
            self.read += n as u64;
        }
        news.items.sort_unstable();
        news.items.dedup();
        news.items.retain(|at| self.rows[*at].is_some());
        news.gone.retain(|id| !self.at.contains_key(id));
        Some(news)
    }

    /// Whether all of the record was read, as far as it was written then.
    pub fn is_whole(&self) -> bool {
        std::fs::metadata(&self.place.path).map_or(true, |meta| meta.len() <= self.read)
    }

    /// Takes in what the reader told of a line.
    fn took(&mut self, news: &mut News) {
        for event in self.reader.take() {
            match event {
                Event::Set(mut item) => {
                    let kind = item.str("kind").unwrap_or_default();
                    // It has no turns; what it waited for says so on its step,
                    // and its list of what it does is its own.
                    if matches!(kind, "turn" | "plan" | "ask") || item.str("of") == Some("why") {
                        continue;
                    }
                    if kind == "user" && !self.began {
                        self.given.push(unframed(item.str("text").unwrap_or_default()));
                        continue;
                    }
                    self.began = true;
                    let step = kind == "step";
                    let Some(id) = item.str("id").map(str::to_owned) else { continue };
                    item.remove("turn");
                    let known = self.at.get(&id).copied();
                    let when = known.and_then(|at| self.rows[at].as_ref()).map(|row| row.when).or(item.num(WROTE)).unwrap_or(self.reader.last);
                    item.remove(WROTE);
                    let Ok(place) = self.kept.append(&item.text(), false) else { continue };
                    let row = Row { place, when, within: item.str("in").map(str::to_owned) };
                    let at = match known {
                        Some(at) => at,
                        None => {
                            self.steps += usize::from(step && row.within.is_none());
                            self.at.insert(id, self.rows.len());
                            self.rows.push(None);
                            self.rows.len() - 1
                        }
                    };
                    self.rows[at] = Some(row);
                    news.items.push(at);
                }
                Event::Gone(ids) => {
                    for (at, id) in ids.into_iter().filter_map(|id| Some((self.at.remove(&id)?, id))) {
                        self.rows[at] = None;
                        news.gone.push(id);
                    }
                }
                _ => {}
            }
        }
    }

    /// Its commands that run.
    pub fn runs(&self) -> Vec<Runs> {
        self.reader.runs()
    }

    /// What it was given as it was begun.
    pub fn given(&self) -> Option<&str> {
        self.given.last().map(String::as_str)
    }

    /// What its record tells of it: its kind, its model and how hard that
    /// thinks, the tokens it holds, and how many tools it used.
    pub fn known(&self) -> J {
        let mut agent = J::obj();
        if let Some(kind) = &self.kind {
            agent.set("type", kind.as_str());
        }
        if let Some(model) = &self.reader.model {
            agent.set("model", super::claude::model_name(model));
        }
        if let Some(effort) = &self.reader.effort {
            agent.set("effort", effort.as_str());
        }
        if let Some(tokens) = self.reader.used {
            agent.set("tokens", tokens);
        }
        if self.steps > 0 {
            agent.set("uses", self.steps);
        }
        agent
    }

    /// The step row `row` lies in: that of a message for the words of it, else
    /// the one the sub-agent worked for as it came about.
    fn step_of<'a>(&'a self, row: &'a Row) -> Option<&'a str> {
        row.within.as_deref().or_else(|| step_at(&self.place.steps, row.when))
    }

    /// Item `at` as it was told, with the step it lies in and when it came
    /// about.
    pub fn item(&self, at: usize) -> Option<J> {
        let row = self.rows.get(at)?.as_ref()?;
        let item = self.kept.read(row.place)?;
        let when = item.get("when").is_none() && row.when > 0.0;
        let item = item.with("in", self.step_of(row)?);
        Some(if when { item.with("when", row.when.round()) } else { item })
    }

    /// The number of item `id`.
    pub fn find(&self, id: &str) -> Option<usize> {
        self.at.get(id).copied()
    }

    /// The last `count` items in step `step` before number `end`, in their
    /// order, and whether there are more before them.
    pub fn page(&self, step: &str, end: usize, count: usize) -> (Vec<usize>, bool) {
        let is = |at: &usize| self.rows[*at].as_ref().is_some_and(|row| self.step_of(row) == Some(step));
        let mut all: Vec<usize> = (0..end.min(self.rows.len())).rev().filter(is).take(count + 1).collect();
        let more = all.len() > count;
        all.truncate(count);
        all.reverse();
        (all, more)
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

/// Which of the `steps` a sub-agent worked for as something of `when` came
/// about.
pub(super) fn step_at(steps: &[(String, f64)], when: f64) -> Option<&str> {
    steps.iter().rev().find(|(_, began)| *began <= when + 1.0).or(steps.first()).map(|(step, _)| step.as_str())
}

/// What a member of a workflow is given, without the words Claude Code puts
/// around it.
pub(super) fn unframed(words: &str) -> String {
    let framed = words.starts_with("[Workflow harness").then(|| words.split_once(":\n")).flatten();
    match framed {
        Some((_, task)) => task.lines().map(|line| line.strip_prefix("  ").unwrap_or(line)).collect::<Vec<_>>().join("\n"),
        None => words.to_owned(),
    }
}

/// A sub-agent's record as Claude Code writes one, for tests.
#[cfg(test)]
pub(in crate::chat) mod written {
    use super::*;
    use std::io::Write;

    /// The records of a project, with one of a conversation `s1` and its
    /// sub-agents beside it; gone with this.
    pub struct Records(PathBuf);

    impl Drop for Records {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Records {
        pub fn new(name: &str) -> Records {
            let folder = std::env::temp_dir().join(format!("ms-side-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(folder.join("s1/subagents")).unwrap();
            Records(folder)
        }

        pub fn main(&self) -> PathBuf {
            self.0.join("s1.jsonl")
        }

        pub fn of(&self, agent: &str) -> PathBuf {
            folder(&self.main()).join(format!("agent-{agent}.jsonl"))
        }

        pub fn note(&self, agent: &str, note: &str) {
            std::fs::write(self.of(agent).with_extension("meta.json"), note).unwrap();
        }

        /// Writes to the record of `agent`.
        pub fn write(&self, agent: &str, text: &str) {
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(self.of(agent)).unwrap();
            file.write_all(text.as_bytes()).unwrap();
        }
    }

    fn line(second: u32, rest: &str) -> String {
        format!(r#"{{"parentUuid":null,"isSidechain":true,"agentId":"a1",{rest},"uuid":"r{second}","timestamp":"2026-12-28T10:00:{second:02}.000Z"}}"#) + "\n"
    }

    /// What it was begun for.
    pub fn asked(second: u32, words: &str) -> String {
        line(second, &format!(r#""type":"user","brief":"asked","message":{{"role":"user","content":{}}}"#, J::from(words).text()))
    }

    fn answers(second: u32, block: &str) -> String {
        line(second, &format!(r#""requestedModel":"claude-opus-5-6","type":"assistant","message":{{"id":"m{second}","role":"assistant","model":"claude-opus-5-6","content":[{block}],"usage":{{"input_tokens":4,"cache_creation_input_tokens":900,"cache_read_input_tokens":{}}}}},"effort":"medium""#, 6000 + second * 1000))
    }

    pub fn says(second: u32, words: &str) -> String {
        answers(second, &format!(r#"{{"type":"text","text":{}}}"#, J::from(words).text()))
    }

    pub fn calls(second: u32, id: &str, name: &str, input: &str) -> String {
        answers(second, &format!(r#"{{"type":"tool_use","id":"{id}","name":"{name}","input":{input}}}"#))
    }

    pub fn came(second: u32, id: &str, words: &str, result: &str) -> String {
        line(second, &format!(r#""type":"user","message":{{"role":"user","content":[{{"tool_use_id":"{id}","type":"tool_result","content":{}}}]}},"toolUseResult":{result}"#, J::from(words).text()))
    }

    /// What it is told while it works, and once it had ended.
    pub fn told(second: u32, words: &str) -> String {
        line(second, &format!(r#""type":"attachment","attachment":{{"type":"queued_command","prompt":{},"origin":{{"kind":"coordinator"}},"isMeta":true}}"#, J::from(words).text()))
    }

    pub fn told_again(second: u32, words: &str) -> String {
        let words = format!("The coordinator sent a message while you were working:\n{words}\n\nAddress this before completing your current task.");
        line(second, &format!(r#""type":"user","isMeta":true,"origin":{{"kind":"coordinator"}},"message":{{"role":"user","content":{}}}"#, J::from(words.as_str()).text()))
    }
}

#[cfg(test)]
mod tests {
    use super::written::*;
    use super::*;

    const RAN: &str = r#"{"stdout":"3 passed","stderr":"","interrupted":false}"#;

    fn side(records: &Records, steps: &[(&str, f64)]) -> Side {
        let steps = steps.iter().map(|(step, began)| ((*step).to_owned(), *began)).collect();
        Side::new(Place { path: records.of("a1"), folder: "/orbit".into(), steps }).unwrap()
    }

    /// Each item of step `step` in a few words.
    fn shown(side: &Side, step: &str) -> Vec<String> {
        let (all, _) = side.page(step, side.len(), 100);
        let words = |item: J| {
            assert_eq!((item.get("turn"), item.str("in")), (None, Some(step)));
            let said = |key: &str| item.str(key).unwrap_or_default().to_owned();
            format!("{} {}{}{}", said("kind"), said("title"), said("text"), if item.str("kind") == Some("step") { format!(" {} {}", said("what"), said("state")) } else { String::new() })
        };
        all.into_iter().map(|at| words(side.item(at).unwrap())).collect()
    }

    const AT: f64 = 1_798_452_000_000.0;

    #[test]
    fn all_a_sub_agent_said_and_did_is_told_as_it_wrote_it_down_and_what_it_was_told_since() {
        let records = Records::new("whole");
        records.write("a1", &asked(1, "Count the tests"));
        records.write("a1", "{\"parentUuid\":null,\"isSidechain\":true,\"type\":\"user\",\"isMeta\":true,\"message\":{\"role\":\"user\",\"content\":\"<system-reminder>\\nx\\n</system-reminder>\"},\"uuid\":\"x\",\"timestamp\":\"2026-12-28T10:00:01.000Z\"}\n");
        records.write("a1", &calls(2, "t1", "Bash", r#"{"command":"cargo test"}"#));
        let mut side = side(&records, &[("step", AT)]);
        assert_eq!(side.grow(1 << 20).unwrap().items, [0]);
        assert_eq!((shown(&side, "step"), side.given()), (vec!["step Running cargo test doing".to_owned()], Some("Count the tests")));
        // The same item, whole.
        records.write("a1", &came(4, "t1", "3 passed", RAN));
        assert_eq!(side.grow(1 << 20).unwrap().items, [0]);
        let step = side.item(0).unwrap();
        assert_eq!((step.str("state"), step.str("out"), step.num("ms"), step.num("when")), (Some("done"), Some("3 passed"), Some(2000.0), Some(AT + 2000.0)));
        // A line that is not whole yet waits for its end.
        let last = says(5, "All **three** pass.");
        records.write("a1", &last[..100]);
        assert!(side.grow(1 << 20).unwrap().items.is_empty());
        assert!(side.is_whole());
        records.write("a1", &last[100..]);
        assert_eq!(side.grow(1 << 20).unwrap().items, [1]);
        records.write("a1", &told(6, "Only the fast ones"));
        assert_eq!(side.grow(1 << 20).unwrap().items, [2]);
        assert_eq!(side.item(2).unwrap().str("by"), Some("Claude"));
        assert_eq!(shown(&side, "step")[1..], ["text All **three** pass.", "user Only the fast ones"]);
        assert_eq!(side.known(), J::parse(r#"{"model":"Opus 5.6","effort":"medium","tokens":11904,"uses":1}"#).unwrap());
        // Pages go from the end, and none asks for more than there is.
        assert_eq!((side.page("step", side.len(), 2), side.page("step", 1, 2), side.page("other", 3, 2)), ((vec![1, 2], true), (vec![0], false), (vec![], false)));
        // What of it cannot be read is said in its place.
        records.write("a1", &format!("{}\n{}", &last[..100], says(8, "On it goes.")));
        assert_eq!(side.grow(1 << 20).unwrap().items, [3, 4]);
        assert_eq!(shown(&side, "step")[3..], ["note A part of this conversation could not be read.", "text On it goes."]);
    }

    #[test]
    fn one_that_was_set_to_work_again_has_what_came_since_in_the_step_that_did_that() {
        let records = Records::new("again");
        records.write("a1", &(asked(1, "Count the tests") + &says(2, "Three.") + &told_again(9, "And of the window?") + &says(10, "Forty.")));
        let mut side = side(&records, &[("first", AT), ("second", AT + 8500.0)]);
        side.grow(1 << 20).unwrap();
        assert_eq!((shown(&side, "first"), shown(&side, "second")), (vec!["text Three.".to_owned()], vec!["user And of the window?".to_owned(), "text Forty.".to_owned()]));
        // Known later that it works for another: what came since is that one's.
        assert_eq!(side.works_for(vec![("first".into(), AT)]), [1, 2]);
        assert_eq!(shown(&side, "first").len(), 3);
        assert_eq!((side.works_for(vec![("first".into(), AT), ("third".into(), AT + 10_000.0)]), side.works_for(vec![("first".into(), AT), ("third".into(), AT + 10_000.0)])), (vec![2], vec![]));
        assert_eq!(shown(&side, "third"), ["text Forty."]);
    }

    #[test]
    fn a_record_that_another_took_the_place_of_is_read_anew_and_one_that_is_gone_says_so() {
        let records = Records::new("anew");
        records.write("a1", &(asked(1, "Count") + &says(2, "One.") + &says(3, "Two.")));
        let mut side = side(&records, &[("step", AT)]);
        side.grow(1 << 20).unwrap();
        let other = records.of("a2");
        records.write("a2", &(asked(1, "Count") + &says(2, "One.") + &says(4, "Three.")));
        std::fs::rename(&other, records.of("a1")).unwrap();
        let news = side.grow(1 << 20).unwrap();
        assert_eq!((shown(&side, "step"), news.gone), (vec!["text One.".to_owned(), "text Three.".to_owned()], vec!["r-r3.0".to_owned()]));
        std::fs::remove_file(records.of("a1")).unwrap();
        assert!(side.grow(1 << 20).is_none());
    }

    #[test]
    fn of_a_long_record_the_newest_is_kept_with_what_was_printed_and_the_rest_says_it_is_left_out() {
        let records = Records::new("long");
        records.write("a1", &asked(1, "Count"));
        let out = "x".repeat(60 << 10);
        for n in 0..12 {
            records.write("a1", &(calls(2, &format!("t{n}"), "Bash", r#"{"command":"ls"}"#) + &came(3, &format!("t{n}"), "x", &format!(r#"{{"stdout":"{out}"}}"#))));
        }
        let mut side = side(&records, &[("step", AT)]);
        while !side.is_whole() {
            side.grow(200 << 10).unwrap();
        }
        let printed = |at: usize| side.item(at).unwrap().str("out").map(str::len);
        assert_eq!((side.len(), printed(11), printed(0)), (12, Some(60 << 10), None));
        assert!(std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().all(|file| !file.file_name().to_string_lossy().starts_with(&format!("moonship-side-{}-", std::process::id()))));
    }

    #[test]
    fn where_a_sub_agent_is_written_down_is_found_by_its_name_or_by_the_notes_beside() {
        let records = Records::new("found");
        records.write("a1", &asked(1, "Count"));
        records.note("a1", r#"{"agentType":"Explore","toolUseId":"step"}"#);
        let main = records.main();
        assert_eq!((begun_by(&folder(&main), "step").as_deref(), begun_by(&folder(&main), "other")), (Some("a1"), None));
        let step = J::obj().with("state", "doing");
        let at = |lies: Lies| if let Lies::At(place) = lies { Some(place.path) } else { None };
        assert_eq!(at(lies(&main, "/orbit", &step, Some("a1"), Vec::new())), Some(records.of("a1")));
        // Begun in a conversation that this one is a copy of.
        assert_eq!(at(lies(&main.with_file_name("s2.jsonl"), "/orbit", &step, Some("a1"), Vec::new())), Some(records.of("a1")));
        assert_eq!(lies(&main, "/orbit", &step, None, Vec::new()), Lies::Awaited);
        assert_eq!(lies(&main, "/orbit", &step.with("state", "done"), Some("a9"), Vec::new()), Lies::Gone);
        // No name leads out of the folder.
        assert_eq!((record_of(&main, "../../s1"), record_of(&main, "a/1"), record_of(&main, "")), (None, None, None));
    }

    #[test]
    fn a_member_of_a_workflow_was_given_its_task_without_the_words_around_it() {
        assert_eq!(unframed("[Workflow harness \u{2014} computed task] Not typed by a person. The computed task text follows:\n  Read the parser.\n\n    fn main() {}"), "Read the parser.\n\n  fn main() {}");
        assert_eq!(unframed("Read:\n  this"), "Read:\n  this");
    }
}
