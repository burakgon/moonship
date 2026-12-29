//! The runs of Claude Code's own workflows (0.53): a script of Claude's that
//! sets sub-agents to work, phase by phase. No frame and no line of the
//! conversation's record says all of them; the run writes a journal as each
//! begins and ends, beside their own records:
//! `SESSION/subagents/workflows/RUN/journal.jsonl`. Every member is told as a
//! step that lies in the one which began the run, so that it is listed and
//! opens as any other sub-agent.

use super::claude::{iso_ms, tools};
use super::follow::inside;
use super::nested::{self, All};
use super::side;
use crate::chat::js::J;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// The phase of a member, on its step.
pub const PHASE: &str = "phase";
/// Which member of its run it is, by when they began.
const NTH: &str = "nth";
/// The most members of a run that are told.
const MEMBERS: usize = 200;
/// How much of a journal is read: it has whole answers in it.
const JOURNAL: u64 = 32 << 20;

/// One member, by the journal.
#[derive(Debug, Clone, Default, PartialEq)]
struct Member {
    agent: String,
    label: String,
    phase: String,
    /// How it ended; none of one at work.
    ended: Option<&'static str>,
    said: Option<String>,
}

#[derive(Debug, Default)]
struct Run {
    /// How long its journal was, and the step it was told in.
    size: u64,
    step: String,
    /// It is over, by the file that is written then.
    over: bool,
    members: Vec<Member>,
    /// What was told of each last, and how long its record was then.
    told: HashMap<String, (J, u64)>,
}

/// The runs, as far as they were read.
#[derive(Debug, Default)]
pub struct Flows(HashMap<String, Run>);

/// Whether Claude's name for a run may be a folder's.
pub fn valid(run: &str) -> bool {
    (1..=128).contains(&run.len()) && run.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

impl Flows {
    /// Looks at the runs in `all`: the members that are new, or another than
    /// was told, each as a step.
    pub fn look(&mut self, all: &All) -> Vec<J> {
        self.0.retain(|run, _| all.runs.contains_key(run));
        let mut runs: Vec<_> = all.runs.iter().filter(|(run, _)| valid(run)).collect();
        runs.sort_unstable();
        runs.into_iter().flat_map(|(run, step)| self.0.entry(run.clone()).or_default().look(run, step, all)).collect()
    }

    /// Whether a member works.
    pub fn works(&self) -> bool {
        self.0.values().any(|run| !run.over && run.members.iter().any(|member| member.ended.is_none()))
    }
}

impl Run {
    fn look(&mut self, run: &str, step: &str, all: &All) -> Vec<J> {
        let kept = all.kept.join("workflows").join(run);
        let journal = kept.join("journal.jsonl");
        let Ok(meta) = std::fs::metadata(&journal) else { return Vec::new() };
        // The same run may be taken up again: then its end is an old one's.
        let end = all.kept.with_file_name("workflows").join(format!("{run}.json"));
        let ended = std::fs::metadata(end).and_then(|end| end.modified()).ok();
        let over = ended.zip(meta.modified().ok()).is_some_and(|(end, last)| end >= last);
        if (self.size, self.step.as_str(), self.over) != (meta.len(), step, over) {
            if self.size != meta.len() {
                let Some(text) = read(&journal) else { return Vec::new() };
                self.members = members(&text);
            }
            (self.size, self.step, self.over) = (meta.len(), step.to_owned(), over);
        }
        let mut news = Vec::new();
        for (nth, member) in self.members.clone().into_iter().enumerate() {
            let record = kept.join(format!("agent-{}.jsonl", member.agent));
            let size = std::fs::metadata(&record).map_or(0, |meta| meta.len());
            let before = self.told.get(&member.agent);
            let state = member.ended.unwrap_or(if over { "stopped" } else { "doing" });
            if before.is_some_and(|(told, was)| *was == size && told.str("state") == Some(state) && told.str("in") == Some(step)) {
                continue;
            }
            let told = member.step(nth, step, state, &record, &all.folder);
            let new = before.is_none_or(|(before, _)| *before != told);
            self.told.insert(member.agent.clone(), (told.clone(), size));
            if new {
                news.push(told);
            }
        }
        news
    }
}

impl Member {
    fn step(&self, nth: usize, within: &str, state: &str, record: &Path, folder: &str) -> J {
        let end = inside::end_of(record).unwrap_or_default();
        let input = J::obj().with("description", self.label.as_str());
        let mut step = tools::begun(&format!("flow-{}", self.agent), "Agent", &input, folder).with("in", within).with("state", state);
        let (began, task) = begins(record).unwrap_or_default();
        if began > 0.0 {
            step.set("began", began.round());
        }
        let mut more = inside::answered(&end).with("id", self.agent.as_str()).with("opens", true).with(NTH, nth as f64);
        // What every member is that was given no kind says nothing.
        if more.str("type") == Some("workflow-subagent") {
            more.remove("type");
        }
        if !task.trim().is_empty() {
            more.set("task", task.trim());
        }
        if !self.phase.is_empty() {
            more.set(PHASE, self.phase.as_str());
        }
        tools::learns(&mut step, more);
        if state != "doing" {
            let (words, last, _) = nested::said(&end);
            step.set("title", tools::done(&step, "Agent", &input, folder));
            if began > 0.0 && last >= began {
                step.set("ms", (last - began).round());
            }
            let failed = state == "failed";
            if let Some(said) = self.said.clone().filter(|said| !said.trim().is_empty()).or(words) {
                step.set(if failed { "why" } else { "out" }, said);
            }
        }
        step
    }
}

/// When a member began, and its task: the last it was given before its first
/// answer. What is before that has the time at which the whole run began.
fn begins(record: &Path) -> Option<(f64, String)> {
    let mut head = Vec::new();
    std::fs::File::open(record).ok()?.take(HEAD).read_to_end(&mut head).ok()?;
    let lines = head.split(|byte| *byte == b'\n').filter_map(|line| std::str::from_utf8(line).ok().and_then(J::parse_agent));
    lines.take_while(|line| line.str("type") != Some("assistant")).filter(|line| line.str("type") == Some("user")).filter_map(|line| Some((line.str("timestamp").and_then(iso_ms)?, side::unframed(line.get("message")?.str("content").unwrap_or_default())))).last()
}

/// How much of a record's beginning is read for that.
const HEAD: u64 = 64 << 10;

fn read(journal: &Path) -> Option<String> {
    let mut text = Vec::new();
    std::fs::File::open(journal).ok()?.take(JOURNAL).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// The members a journal tells of, in the order they began. A line that is not
/// whole yet tells nothing, one that is told twice no more than once, and one
/// that ended does not work again unless it begins anew.
fn members(journal: &str) -> Vec<Member> {
    let mut all: Vec<Member> = Vec::new();
    for line in journal.lines().filter_map(J::parse_agent) {
        let Some(agent) = line.str("agentId").filter(|agent| valid(agent)) else { continue };
        let at = all.iter().position(|member| member.agent == agent);
        let words = |key: &str| line.str(key).map(str::trim).unwrap_or_default().chars().take(200).collect::<String>();
        match line.str("type") {
            Some("started") if at.is_none() && all.len() < MEMBERS => all.push(Member { agent: agent.to_owned(), label: words("label"), phase: words("phase"), ..Member::default() }),
            Some(how @ ("result" | "failed")) => {
                let Some(member) = at.map(|at| &mut all[at]) else { continue };
                member.ended = Some(if how == "failed" { "failed" } else { "done" });
                let said = line.get(if how == "failed" { "error" } else { "result" }).filter(|said| !matches!(said, J::Null));
                member.said = said.map(|said| said.as_str().map_or_else(|| said.text(), str::to_owned).chars().take(nested::SAID).collect());
            }
            _ => {}
        }
    }
    all
}

/// How many members of run `run` came to no good end, and how many it had: none
/// where all did. One that its plan or its service left without an answer has
/// none written down.
pub fn left(kept: &Path, run: &str) -> Option<(usize, usize)> {
    let journal = kept.join("workflows").join(Some(run).filter(|run| valid(run))?).join("journal.jsonl");
    let members = members(&read(&journal)?);
    let left = members.iter().filter(|member| member.ended != Some("done") || member.said.is_none()).count();
    (left > 0).then_some((left, members.len()))
}

/// What the step of a run says of its `members`, in whatever order: for
/// each phase its name, how many it has, how many are done and how many
/// failed, and the first of them all by their steps.
pub fn told(members: &[&J]) -> J {
    let nth = |member: &J| member.get(tools::AGENT).and_then(|agent| agent.num(NTH)).unwrap_or(f64::MAX);
    let mut members = members.to_vec();
    members.sort_by(|one, other| nth(one).total_cmp(&nth(other)));
    let mut phases: Vec<(String, Vec<&J>)> = Vec::new();
    for member in members {
        let phase = member.get(tools::AGENT).and_then(|agent| agent.str(PHASE)).unwrap_or_default();
        match phases.iter_mut().find(|(name, _)| name == phase) {
            Some((_, of)) => of.push(member),
            None => phases.push((phase.to_owned(), vec![member])),
        }
    }
    let mut room = SHOWN;
    let one = |(name, of): &(String, Vec<&J>)| {
        let count = |state: &str| of.iter().filter(|member| member.str("state") == Some(state)).count() as f64;
        let shown: Vec<J> = of.iter().take(room).map(|member| ["id", "what", "state", "began", "ms"].iter().filter_map(|key| Some((*key, member.get(key)?.clone()))).fold(J::obj(), |told, (key, value)| told.with(key, value))).collect();
        room -= shown.len();
        J::obj().with("name", name.as_str()).with("had", of.len() as f64).with("done", count("done")).with("failed", count("failed")).with("members", J::Arr(shown))
    };
    J::Arr(phases.iter().map(one).collect())
}

/// How many members stand on the step of their run.
pub const SHOWN: usize = 60;

#[cfg(test)]
mod tests {
    use super::super::side::written::{Records, asked, says};
    use super::*;

    const DAY: f64 = 1_798_452_000_000.0;

    fn words(steps: &[J]) -> Vec<String> {
        steps.iter().map(|step| format!("{} {} in {}: {}", step.str("what").unwrap_or("-"), step.str("state").unwrap_or("-"), step.str("in").unwrap_or("-"), step.str("out").or(step.str("why")).unwrap_or("-"))).collect()
    }

    #[test]
    fn a_journal_that_is_torn_or_says_a_thing_twice_never_has_one_that_ended_at_work() {
        let started = |id: &str, label: &str, phase: &str| format!(r#"{{"type":"started","key":"k","agentId":"{id}","label":"{label}","phase":"{phase}"}}"#);
        let lines = [
            r#"{"type":"launched","inputSha256":"0"}"#.to_owned(),
            started("a1", "review:parser", "Review"),
            r#"{"type":"result","key":"k","agentId":"a1","result":{"found":2}}"#.into(),
            started("a1", "review:parser", "Review"),
            started("a2", "review:notes", "Review"),
            r#"{"type":"failed","key":"k","agentId":"a2","error":"No answer."}"#.into(),
            r#"{"type":"result","key":"k","agentId":"a9","result":"of nobody"}"#.into(),
            started("../a3", "out", "Review"),
            started("a4", "verify", "Verify"),
            r#"{"type":"result","key":"k","agentId":"a4","res"#.into(),
        ];
        let all = members(&lines.join("\n"));
        let told: Vec<_> = all.iter().map(|member| (member.agent.as_str(), member.phase.as_str(), member.ended, member.said.as_deref())).collect();
        assert_eq!(told, [("a1", "Review", Some("done"), Some(r#"{"found":2}"#)), ("a2", "Review", Some("failed"), Some("No answer.")), ("a4", "Verify", None, None)]);
    }

    #[test]
    fn a_run_tells_its_members_as_steps_and_what_is_as_it_was_no_more() {
        let records = Records::new("flows");
        let kept = side::folder(&records.main());
        let folder = kept.join("workflows/wf_1-2");
        std::fs::create_dir_all(&folder).unwrap();
        let journal = |lines: &str| std::fs::write(folder.join("journal.jsonl"), lines).unwrap();
        let first = "{\"type\":\"started\",\"agentId\":\"a1\",\"label\":\"review:parser\",\"phase\":\"Review\"}\n{\"type\":\"started\",\"agentId\":\"a2\",\"label\":\"review:notes\",\"phase\":\"Review\"}\n";
        journal(first);
        std::fs::write(folder.join("agent-a1.jsonl"), asked(1, "A workflow asks") + &asked(2, "Look") + &says(5, "It is fine.")).unwrap();
        let mut all = All { kept: kept.clone(), folder: "/orbit".into(), runs: HashMap::from([("wf_1-2".to_owned(), "t1".to_owned()), ("../x".to_owned(), "t2".to_owned())]), ..All::default() };
        let mut flows = Flows::default();
        let steps = flows.look(&all);
        assert_eq!(words(&steps), ["review:parser doing in t1: -", "review:notes doing in t1: -"]);
        assert_eq!(steps[0].get("agent").and_then(|agent| agent.str("phase")), Some("Review"));
        assert_eq!((steps[0].num("began"), steps[0].get("agent").and_then(|agent| agent.str("task"))), (Some(DAY + 2000.0), Some("Look")));
        assert!(flows.works() && flows.look(&all).is_empty());
        // Its own record is found by its name, as that of any other.
        assert_eq!(side::record_of(&records.main(), "a1"), Some(folder.join("agent-a1.jsonl")));
        journal(&(first.to_owned() + "{\"type\":\"result\",\"agentId\":\"a1\",\"result\":\"Fine.\"}\n"));
        let done = flows.look(&all);
        assert_eq!((words(&done), done[0].num("began"), done[0].num("ms")), (vec!["review:parser done in t1: Fine.".to_owned()], Some(DAY + 2000.0), Some(3000.0)));
        // Stopped: what had not ended did not end by itself.
        std::fs::create_dir_all(kept.with_file_name("workflows")).unwrap();
        std::fs::write(kept.with_file_name("workflows").join("wf_1-2.json"), r#"{"status":"killed"}"#).unwrap();
        assert_eq!(words(&flows.look(&all)), ["review:notes stopped in t1: -"]);
        assert!(!flows.works());
        // So many came to no good end, of so many; and of nobody's run nothing is said.
        assert_eq!((left(&kept, "wf_1-2"), left(&kept, "wf_none"), left(&kept, "../x")), (Some((1, 2)), None, None));
        journal(&(first.to_owned() + "{\"type\":\"result\",\"agentId\":\"a1\",\"result\":\"Fine.\"}\n{\"type\":\"result\",\"agentId\":\"a2\",\"result\":\"Fine, too.\"}\n"));
        assert_eq!(left(&kept, "wf_1-2"), None);
        // Taken up again, by another step.
        all.runs.insert("wf_1-2".into(), "t9".into());
        assert_eq!(flows.look(&all).len(), 2);
        let both = [&steps[1], &done[0]];
        assert_eq!(told(&both).text(), r#"[{"name":"Review","had":2,"done":1,"failed":0,"members":[{"id":"flow-a1","what":"review:parser","state":"done","began":1798452002000,"ms":3000},{"id":"flow-a2","what":"review:notes","state":"doing"}]}]"#);
    }
}
