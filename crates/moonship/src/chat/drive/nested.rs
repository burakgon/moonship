//! The sub-agents that other sub-agents of Claude Code's began (0.52). The
//! record of a conversation says nothing of them: each stands in the record of
//! the one that began it. Of every one there is a note beside its own record
//! (`agent-ID.meta.json`), which says who began it and by which step, so that
//! all are known without reading what they did; how far one is and what came
//! of it stands at the end of its record.

use super::claude::{iso_ms, tools};
use super::flows::Flows;
use super::follow::inside;
use super::side;
use crate::chat::js::J;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// How much of a record's beginning is read for when it began.
const BEGINS: u64 = 64 << 10;
/// How much of what one said last goes along.
pub(super) const SAID: usize = 2000;

/// Where all sub-agents of a conversation are written down, the folder their
/// work is told from, and the steps those worked for that the conversation
/// began itself, by Claude's names for them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct All {
    pub kept: PathBuf,
    pub folder: String,
    pub steps: HashMap<String, Vec<(String, f64)>>,
    /// The steps that began a run of a workflow, by Claude's names for those
    /// ([`Flows`]).
    pub runs: HashMap<String, String>,
}

/// What the note on a sub-agent says.
#[derive(Debug)]
struct Note {
    /// The step that began it, and the sub-agent that took it.
    step: String,
    by: Option<String>,
    about: String,
    kind: String,
    behind: bool,
    ended: bool,
}

/// One that another began, as it was told last.
#[derive(Debug, Default)]
struct Told {
    /// How long its record was, and whether it had ended.
    size: u64,
    ended: bool,
    began: f64,
}

/// All of them, as far as their notes were read.
#[derive(Debug, Default)]
pub struct Nested {
    /// Where these are kept.
    kept: PathBuf,
    notes: HashMap<String, Note>,
    told: HashMap<String, Told>,
    flows: Flows,
}

impl Nested {
    /// Looks at them: the steps that are new, or another than they were, each
    /// as the one that took it would tell it, with the step that one lies in.
    pub fn look(&mut self, all: &All) -> Vec<J> {
        if self.kept != all.kept {
            *self = Nested { kept: all.kept.clone(), ..Nested::default() };
        }
        for entry in std::fs::read_dir(&all.kept).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(name) = file.strip_prefix("agent-").and_then(|file| file.strip_suffix(".meta.json")) else { continue };
            if !self.notes.contains_key(name)
                && let Some(note) = note(&entry.path())
            {
                self.notes.insert(name.to_owned(), note);
            }
        }
        let mut names: Vec<String> = self.notes.iter().filter(|(_, note)| note.by.is_some()).map(|(name, _)| name.clone()).collect();
        names.sort_unstable();
        let mut news: Vec<J> = names.into_iter().filter_map(|name| self.step(&name, all)).collect();
        news.extend(self.flows.look(all));
        news
    }

    /// Whether one of them works.
    pub fn works(&self) -> bool {
        self.told.values().any(|told| !told.ended) || self.flows.works()
    }

    /// The step of the sub-agent `name`, where that is another than was told.
    fn step(&mut self, name: &str, all: &All) -> Option<J> {
        let record = all.kept.join(format!("agent-{name}.jsonl"));
        let size = std::fs::metadata(&record).map_or(0, |meta| meta.len());
        let before = self.told.get(name);
        // One that ended is looked at again only where it wrote more.
        if before.is_some_and(|told| told.ended && told.size == size) {
            return None;
        }
        // How far it is now, where it was looked at before.
        if before.is_some()
            && let Some(now) = note(&all.kept.join(format!("agent-{name}.meta.json")))
        {
            self.notes.insert(name.to_owned(), now);
        }
        let note = &self.notes[name];
        if before.is_some_and(|before| before.size == size && before.ended == note.ended) {
            return None;
        }
        let began = before.map(|told| told.began).filter(|began| *began > 0.0).or_else(|| began(&record)).unwrap_or(0.0);
        self.told.insert(name.to_owned(), Told { size, ended: note.ended, began });
        let by = note.by.as_deref()?;
        let within = match all.steps.get(by).filter(|steps| !steps.is_empty()) {
            Some(steps) => side::step_at(steps, began)?.to_owned(),
            None => self.notes.get(by)?.step.clone(),
        };
        let end = inside::end_of(&record).unwrap_or_default();
        let input = J::obj().with("description", note.about.as_str()).with("subagent_type", note.kind.as_str());
        let mut step = tools::begun(&note.step, "Agent", &input, &all.folder).with("in", within);
        if began > 0.0 {
            step.set("began", began.round());
        }
        if note.behind {
            step.set("background", true);
        }
        tools::learns(&mut step, inside::answered(&end).with("id", name).with("opens", true));
        if note.ended {
            let (words, last, failed) = said(&end);
            step.set("state", if failed { "failed" } else { "done" });
            step.set("title", tools::done(&step, "Agent", &input, &all.folder));
            if began > 0.0 && last >= began {
                step.set("ms", (last - began).round());
            }
            if let Some(words) = words {
                step.set(if failed { "why" } else { "out" }, words);
            }
        }
        Some(step)
    }
}

/// What the note at `path` says; none of what is not whole yet, or says not
/// by which step it began.
fn note(path: &Path) -> Option<Note> {
    let note = J::parse_agent(&std::fs::read_to_string(path).ok()?)?;
    let says = |key: &str| note.str(key).unwrap_or_default().to_owned();
    Some(Note {
        step: note.str("toolUseId").filter(|step| !step.is_empty())?.to_owned(),
        by: note.str("parentAgentId").filter(|by| !by.is_empty()).map(str::to_owned),
        about: says("description"),
        kind: says("agentType"),
        behind: note.str("requestShape") == Some("background"),
        ended: note.flag("finished"),
    })
}

/// When the record at `path` began, by its first line, else by the file.
fn began(path: &Path) -> Option<f64> {
    let file = std::fs::File::open(path).ok()?;
    let made = file.metadata().and_then(|meta| meta.created()).ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map(|at| at.as_millis() as f64);
    let mut begins = Vec::new();
    file.take(BEGINS).read_to_end(&mut begins).ok()?;
    let line = begins.split(|byte| *byte == b'\n').next().unwrap_or_default();
    let first = std::str::from_utf8(line).ok().and_then(J::parse_agent);
    first.as_ref().and_then(|line| line.str("timestamp")).and_then(iso_ms).or(made)
}

/// What a sub-agent said last, by the `end` of its record, when anything was
/// written there last, and whether that is why it failed.
pub(super) fn said(end: &[u8]) -> (Option<String>, f64, bool) {
    let (mut words, mut last, mut failed) = (None, 0.0_f64, false);
    for line in end.split(|byte| *byte == b'\n').filter(|line| !line.starts_with(b"{\"type\":\"api-request")) {
        let Some(record) = std::str::from_utf8(line).ok().and_then(J::parse_agent) else { continue };
        if !matches!(record.str("type"), Some("assistant" | "user")) {
            continue;
        }
        last = last.max(record.str("timestamp").and_then(iso_ms).unwrap_or(0.0));
        if record.str("type") == Some("assistant") {
            let content = record.get("message").map(|message| message.arr("content")).unwrap_or_default();
            let text = content.iter().filter(|block| block.str("type") == Some("text")).filter_map(|block| block.str("text")).rfind(|text| !text.trim().is_empty());
            if let Some(text) = text {
                words = Some(text.trim().chars().take(SAID).collect());
                failed = record.flag("isApiErrorMessage");
            }
        }
    }
    (words, last, failed)
}

#[cfg(test)]
mod tests {
    use super::super::side::written::{Records, asked, says};
    use super::*;

    const DAY: f64 = 1_798_452_000_000.0;

    fn all(records: &Records) -> All {
        All { kept: side::folder(&records.main()), folder: "/orbit".into(), steps: HashMap::from([("a1".to_owned(), vec![("one".to_owned(), DAY + 1000.0), ("later".to_owned(), DAY + 30_000.0)])]), ..All::default() }
    }

    fn told(steps: &[J]) -> Vec<String> {
        let one = |step: &J| {
            let says = |key: &str| step.str(key).unwrap_or("-").to_owned();
            format!("{} in {}: {} {}, {}, {}", says("id"), says("in"), says("title"), says("what"), says("state"), step.str("out").or(step.str("why")).unwrap_or("-"))
        };
        steps.iter().map(one).collect()
    }

    #[test]
    fn the_notes_say_who_began_which_sub_agent_and_the_end_of_its_record_how_it_went() {
        let records = Records::new("nested-notes");
        records.write("a1", &asked(1, "Look at all of it"));
        records.note("a1", r#"{"agentType":"general-purpose","description":"Look around","toolUseId":"one","model":"claude-opus-5-6"}"#);
        records.write("b1", &(asked(3, "Count") + &says(9, "There are three.")));
        records.note("b1", r#"{"agentType":"Explore","description":"Count the tests","toolUseId":"n1","parentAgentId":"a1","requestShape":"background","finished":true}"#);
        records.write("b2", &asked(31, "Read"));
        records.note("b2", r#"{"agentType":"general-purpose","description":"Read the parser","toolUseId":"n2","parentAgentId":"a1"}"#);
        records.write("b3", &(asked(5, "Look") + &says(7, "You've hit your limit").replacen(r#""type":"assistant""#, r#""isApiErrorMessage":true,"type":"assistant""#, 1)));
        records.note("b3", r#"{"agentType":"Explore","description":"Deeper","toolUseId":"n3","parentAgentId":"b1","finished":true}"#);
        // Not whole yet, and of a tool that names no step.
        records.note("b4", r#"{"agentType":"Explore","desc"#);
        records.note("b5", r#"{"agentType":"Explore","parentAgentId":"a1"}"#);
        let (all, mut nested) = (all(&records), Nested::default());
        let steps = nested.look(&all);
        // Each lies in the step the one that began it worked for then.
        assert_eq!(told(&steps), [
            "n1 in one: Asked a sub-agent Count the tests, done, There are three.",
            "n2 in later: Asking a sub-agent Read the parser, doing, -",
            "n3 in n1: Asked a sub-agent Deeper, failed, You've hit your limit",
        ]);
        assert_eq!((steps[0].num("began"), steps[0].num("ms"), steps[0].flag("background"), steps[1].flag("background")), (Some(DAY + 3000.0), Some(6000.0), true, false));
        assert_eq!(steps[0].get(tools::AGENT).map(J::text).as_deref(), Some(r#"{"type":"Explore","model":"Opus 5.6","effort":"medium","tokens":15904,"id":"b1","opens":true}"#));
        assert!(nested.works());
        // What is as it was is told no more.
        assert_eq!(told(&nested.look(&all)), [""; 0]);
        records.write("b2", &says(40, "It reads lines."));
        assert_eq!(told(&nested.look(&all)), ["n2 in later: Asking a sub-agent Read the parser, doing, -"]);
        records.note("b2", r#"{"agentType":"general-purpose","description":"Read the parser","toolUseId":"n2","parentAgentId":"a1","finished":true}"#);
        records.note("b4", r#"{"agentType":"Explore","description":"Late","toolUseId":"n4","parentAgentId":"b2","finished":true}"#);
        assert_eq!(told(&nested.look(&all)), ["n2 in later: Asked a sub-agent Read the parser, done, It reads lines.", "n4 in n2: Asked a sub-agent Late, done, -"]);
        assert!(!nested.works());
        // One that ended and goes on writes more.
        records.note("b1", r#"{"agentType":"Explore","description":"Count the tests","toolUseId":"n1","parentAgentId":"a1"}"#);
        records.write("b1", &asked(50, "And the others?"));
        assert_eq!(told(&nested.look(&all)), ["n1 in one: Asking a sub-agent Count the tests, doing, -"]);
        // Another conversation has others, and none where there is no folder.
        assert_eq!(told(&nested.look(&All { kept: "/none".into(), ..all })), [""; 0]);
        assert!(!nested.works());
    }
}
