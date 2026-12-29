//! All sub-agents a conversation had, as one list (0.52): their steps, the
//! newest first. Those that are items of the chat are at hand. A Claude Code in
//! a Terminal tells nothing of the ones its sub-agents began themselves: they
//! are looked up beside its record ([`Nested`]), on a thread of its own, once a
//! client asks for the list, and as long as somebody is there and one works.

use super::super::drive::Driver;
use super::super::drive::claude::tools::{AGENT, RUN};
use super::super::drive::flows;
use super::super::drive::nested::{All, Nested};
use super::{J, PAGE_BYTES, Talk, wire};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The most that are told.
const MOST: usize = 200;
/// How often those that others began are looked for while one works.
const OFTEN: Duration = Duration::from_secs(2);
/// How often it is asked whether a look at them is over.
const LOOKS: Duration = Duration::from_millis(20);

/// Those that others began, for a client that asked for the list.
#[derive(Debug, Default)]
pub(super) struct Others {
    /// Their steps, by their ids.
    steps: HashMap<String, J>,
    /// What was read of them; away while a thread looks.
    known: Option<Nested>,
    heard: Option<mpsc::Receiver<(Nested, Vec<J>)>>,
    /// Who waits for the list, by the keys.
    waiting: Vec<String>,
    /// When they are looked at next: never, where none works and nothing was
    /// heard of one.
    due: Option<Instant>,
    /// Somebody who is there has the list, and what becomes of them is told
    /// nowhere else.
    listed: bool,
    /// The steps that began a run of a workflow, by Claude's names for those
    /// (0.53), and how many of the last items were looked through for
    /// them.
    runs: HashMap<String, String>,
    sought: usize,
    /// Somebody is there.
    pub here: bool,
}

/// The most runs that are looked at, the newest.
const RUNS: usize = 16;

impl Others {
    pub fn wake(&self) -> Option<Instant> {
        if self.heard.is_some() { Some(Instant::now() + LOOKS) } else { self.due }
    }

    pub fn get(&self, step: &str) -> Option<&J> {
        self.steps.get(step)
    }

    pub fn many(&self) -> usize {
        self.steps.len()
    }

    /// Something was heard of a sub-agent: one of its own may have begun.
    pub fn stirred(&mut self, now: Instant) {
        if self.listed && self.due.is_none() {
            self.due = Some(now);
        }
    }

    /// Step `item` began a run of a workflow: its members are looked for. One
    /// that is taken up again is the newest step's.
    pub fn begins_run(&mut self, item: &J) {
        let run = item.get(AGENT).and_then(|agent| agent.str(RUN));
        if let Some((run, step)) = run.zip(item.str("id")) {
            self.runs.insert(run.to_owned(), step.to_owned());
            if self.here {
                self.due = Some(Instant::now());
            }
        }
    }

    fn look(&mut self, mut all: All) {
        all.runs = self.runs.clone();
        let mut nested = self.known.take().unwrap_or_default();
        let (tell, heard) = mpsc::channel();
        let look = move || {
            let news = nested.look(&all);
            let _ = tell.send((nested, news));
        };
        if std::thread::Builder::new().name("chat-agents".into()).spawn(look).is_ok() {
            self.heard = Some(heard);
        }
    }
}

impl Talk {
    /// The list of them all. None where that is answered later, by its key.
    pub(super) fn agents(&mut self, key: &str, driver: &mut dyn Driver) -> Option<Result<J, String>> {
        let Some(all) = driver.sub_agents() else { return Some(Ok(self.all_agents())) };
        self.finds_runs(usize::MAX);
        let others = &mut self.within.others;
        if others.heard.is_none() {
            others.look(all);
        }
        if others.heard.is_none() {
            return Some(Ok(self.all_agents()));
        }
        others.waiting.push(key.to_owned());
        self.later.wait(key, false);
        None
    }

    /// Takes in what was seen of those that others began, and has them looked
    /// at again.
    pub(super) fn look_at_agents(&mut self, now: Instant, driver: &mut dyn Driver) {
        let (follows, own) = (self.told.flag("follows"), self.within.others.heard.is_some() && self.agents_work());
        let others = &mut self.within.others;
        if let Some(heard) = &others.heard {
            let (known, news) = match heard.try_recv() {
                Ok((known, news)) => (Some(known), news),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => (None, Vec::new()),
            };
            others.heard = None;
            let works = known.as_ref().is_some_and(Nested::works);
            others.known = known;
            let ids: Vec<String> = news.iter().filter_map(|step| step.str("id").map(str::to_owned)).collect();
            let runs = !others.runs.is_empty();
            others.steps.extend(ids.iter().cloned().zip(news));
            others.due = ((follows || runs) && (works || own)).then(|| now + OFTEN);
            let waiting = std::mem::take(&mut others.waiting);
            // Who has the list already is told what is another in it.
            let had = std::mem::replace(&mut others.listed, follows || runs);
            let told: Vec<J> = ids.iter().filter(|_| had).filter_map(|id| self.other(id)).map(|step| wire(&step)).collect();
            if !told.is_empty() {
                self.flush_growth();
                self.line(J::obj().with("set", J::Arr(told)));
            }
            if runs {
                self.flows_told(&ids);
            }
            for key in waiting {
                let all = self.all_agents();
                self.later.answer(&key, Ok(all), Default::default());
            }
        } else if others.due.is_some_and(|due| now >= due) {
            others.due = None;
            if let Some(all) = driver.sub_agents() {
                others.look(all);
            }
        }
    }

    /// Looks for the runs of workflows among the last `most` items, once.
    pub(super) fn finds_runs(&mut self, most: usize) {
        let from = self.entries.len().saturating_sub(most);
        if self.within.others.sought >= most {
            return;
        }
        let steps: Vec<J> = (from..self.entries.len()).rev().filter(|&index| self.marks_of(index).agent()).filter_map(|index| self.item(&self.entries[index].id)).filter(|step| step.get(AGENT).is_some_and(|agent| agent.str(RUN).is_some())).take(RUNS).collect();
        self.within.others.sought = most;
        // The oldest first: a run belongs to the step that took it up last.
        for step in steps.iter().rev() {
            self.within.others.begins_run(step);
        }
    }

    /// What the steps of the runs say of their members, where some of those,
    /// by `ids`, are another than they were.
    fn flows_told(&mut self, ids: &[String]) {
        let mut steps: Vec<String> = ids.iter().filter_map(|id| self.within.others.get(id)?.str("in").map(str::to_owned)).filter(|step| self.within.others.runs.values().any(|of| of == step)).collect();
        steps.sort_unstable();
        steps.dedup();
        for step in steps {
            let members: Vec<&J> = self.within.others.steps.values().filter(|member| member.str("in") == Some(&step)).collect();
            let flow = flows::told(&members);
            self.learns_of(&step, J::obj().with("flow", flow));
        }
    }

    /// Nobody is there any more.
    pub(super) fn forget_agents(&mut self) {
        self.within.others = Others::default();
    }

    /// Whether a sub-agent works that the chat has an item of.
    fn agents_work(&self) -> bool {
        (0..self.entries.len()).rev().any(|index| {
            let marks = self.marks_of(index);
            marks.goes && marks.agent()
        })
    }

    /// The step of one that another began, as an item of the chat: right
    /// behind the one it lies in. Not where that one's conversation is open,
    /// which has it as well.
    pub(super) fn other(&self, id: &str) -> Option<J> {
        let mut step = self.within.others.get(id).filter(|_| !self.ids.contains_key(id) && !self.within.has(id))?.clone();
        let (turn, from) = step.str("in").and_then(|step| self.around_step(step))?;
        step.set("at", from + 1e-6);
        if let Some(turn) = turn {
            step.set("turn", turn);
        }
        // Whatever ended the one it works for ended it as well, where nobody
        // wrote down how it went.
        if step.str("state") == Some("doing") && self.is_cut_off(&step) {
            step.set("state", "stopped");
        }
        Some(self.came(step))
    }

    /// Whether the sub-agent `step` works for was stopped or failed.
    fn is_cut_off(&self, step: &J) -> bool {
        let mut outer = step.str("in").and_then(|step| self.memory(step).or_else(|| self.within.others.get(step)));
        for _ in 0..16 {
            match outer {
                Some(step) if matches!(step.str("state"), Some("stopped" | "failed")) => return true,
                Some(step) => outer = step.str("in").and_then(|step| self.memory(step).or_else(|| self.within.others.get(step))),
                None => return false,
            }
        }
        false
    }

    /// All of them: the newest first, as many as go into one answer.
    fn all_agents(&mut self) -> J {
        let own = (0..self.entries.len()).rev().filter(|&index| self.marks_of(index).agent()).take(MOST + 1).collect::<Vec<_>>();
        let mut all: Vec<J> = own.into_iter().filter_map(|index| self.item(&self.entries[index].id)).collect();
        let others: Vec<String> = self.within.others.steps.keys().cloned().collect();
        for id in others {
            let step = self.other(&id).or_else(|| if self.within.has(&id) { self.item_or_within(&id) } else { None });
            all.extend(step);
        }
        let began = |step: &J| step.num("began").or(step.num("when")).unwrap_or(0.0);
        all.sort_by(|one, other| began(other).total_cmp(&began(one)));
        let mut more = all.len() > MOST;
        all.truncate(MOST);
        let (mut told, mut bytes) = (Vec::new(), 0);
        for step in all {
            let step = wire(&step);
            bytes += step.text().len();
            if !told.is_empty() && bytes > PAGE_BYTES {
                more = true;
                break;
            }
            told.push(step);
        }
        let answer = J::obj().with("agents", J::Arr(told));
        if more { answer.with("more", true) } else { answer }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::drive::side::{self, Lies, Place, written::{Records, asked, says}};
    use super::super::super::drive::{Event, Message};
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;

    /// A Claude Code in a Terminal whose sub-agents are written down in these.
    struct There<'a>(&'a Records);

    impl Driver for There<'_> {
        fn events(&mut self) -> Vec<Event> {
            Vec::new()
        }
        fn send(&mut self, _message: &Message) -> Result<bool, String> {
            Ok(false)
        }
        fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
            Ok(false)
        }
        fn stop(&mut self, _hard: bool) -> Result<(), String> {
            Ok(())
        }
        fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
            Ok(())
        }
        fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
            Ok(())
        }
        fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
            Ok(())
        }
        fn side(&mut self, step: &J, _member: Option<&str>) -> Lies {
            let name = step.get("agent").and_then(|agent| agent.str("id")).unwrap_or("a1");
            Lies::At(Place { path: self.0.of(name), folder: "/orbit".into(), steps: vec![(step.str("id").unwrap_or_default().to_owned(), 0.0)] })
        }
        fn sub_agents(&mut self) -> Option<All> {
            Some(All { kept: side::folder(&self.0.main()), folder: "/orbit".into(), ..All::default() })
        }
    }

    const DAY: f64 = 1_798_452_000_000.0;

    fn step(id: &str, what: &str, state: &str, second: f64) -> J {
        request(&format!(r#"{{"id":"{id}","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"{what}","state":"{state}","background":true,"began":{}}}"#, DAY + second * 1000.0))
    }

    fn note(records: &Records, agent: &str, step: &str, by: &str, what: &str, ended: bool) {
        records.note(agent, &format!(r#"{{"agentType":"Explore","description":"{what}","toolUseId":"{step}","parentAgentId":"{by}","requestShape":"background","finished":{ended}}}"#));
    }

    /// Two sub-agents of a followed conversation, and those the first began.
    fn followed(name: &str, records: &Records) -> Tried {
        records.write("a1", &asked(1, "Look"));
        records.note("a1", r#"{"agentType":"general-purpose","description":"Look around","toolUseId":"a"}"#);
        records.write("b1", &(asked(3, "Count") + &says(9, "There are three. More of it follows.")));
        note(records, "b1", "n1", "a1", "Count the tests", true);
        records.write("b2", &asked(12, "Read"));
        note(records, "b2", "n2", "a1", "Read the parser", false);
        let mut t = talk(name);
        t.told.set("follows", true);
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        t.put(step("a", "Look around", "doing", 1.0));
        t.put(request(r#"{"id":"x1","kind":"text","text":"It looks."}"#));
        t.put(step("b", "Write it down", "done", 6.0));
        t.take_out();
        t
    }

    fn asks(t: &mut Talk, driver: &mut dyn Driver, key: &str, rest: &str) -> J {
        let line = t.request(&person(), &request(&format!(r#"{{"key":"{key}",{rest}}}"#)), driver);
        if !line.is_empty() {
            return request(&line);
        }
        let until = crate::patience::patience();
        loop {
            t.look_within(Instant::now(), driver);
            if let Some((_, line)) = t.take_later().into_iter().find(|(known, _)| known == key) {
                return request(&line);
            }
            assert!(Instant::now() < until, "never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn told(steps: &[J]) -> Vec<String> {
        let says = |step: &J, key: &str| step.str(key).unwrap_or("-").to_owned();
        steps.iter().filter(|item| item.str("verb") == Some("agent")).map(|step| format!("{} {} {} {}", says(step, "id"), says(step, "in"), says(step, "state"), says(step, "came"))).collect()
    }

    fn told_now(t: &mut Talk) -> Vec<String> {
        told(&t.take_out().iter().flat_map(|line| request(line).arr("set").to_vec()).collect::<Vec<_>>())
    }

    /// What is told once the look that is due at `now` is over.
    fn looks(t: &mut Talk, driver: &mut dyn Driver, now: Instant) -> Vec<String> {
        t.look_within(now, driver);
        let until = crate::patience::patience();
        while t.within.others.heard.is_some() {
            assert!(Instant::now() < until, "the look never ended");
            std::thread::sleep(Duration::from_millis(2));
            t.look_at_agents(now, driver);
        }
        told_now(t)
    }

    #[test]
    fn the_list_has_every_sub_agent_the_newest_first_and_those_that_others_began_in_a_terminal() {
        let records = Records::new("agents");
        let mut t = followed("agents-all", &records);
        let mut there = There(&records);
        let list = asks(&mut t, &mut there, "k1", r#""do":"agents""#);
        assert_eq!(told(list.arr("agents")), ["n2 a doing -", "b - done -", "n1 a done There are three.", "a - doing -"]);
        assert_eq!((list.flag("ok"), list.get("more")), (true, None));
        let nested = &list.arr("agents")[2];
        assert_eq!((nested.str("turn"), nested.str("what"), nested.num("ms"), nested.get("agent").map(J::text)), (Some("t1"), Some("Count the tests"), Some(6000.0), Some(r#"{"type":"Explore","model":"Opus 5.6","effort":"medium","tokens":15904,"opens":true}"#.into())));
        // It stands right behind the one that began it.
        let at = nested.num("at").unwrap();
        assert!(t.item("a").unwrap().num("at").unwrap() < at && at < t.item("x1").unwrap().num("at").unwrap());
        // Its conversation opens from there, also where that one's is shut.
        let page = asks(&mut t, &mut there, "k2", r#""do":"page","in":"n1""#);
        assert_eq!(page.arr("items").iter().filter_map(|item| Some(format!("{} {}", item.str("in")?, item.str("text")?))).collect::<Vec<_>>(), ["n1 There are three. More of it follows."]);
        assert_eq!(asks(&mut t, &mut there, "k3", r#""do":"item","id":"n2""#).get("item").and_then(|item| item.str("what")), Some("Read the parser"));
        // The conversation itself has none of them.
        assert_eq!(told(asks(&mut t, &mut there, "k4", r#""do":"page""#).arr("items")).len(), 2);
    }

    /// A run of a workflow: its step says how far the phases are, without
    /// anybody asking for a list, and each member opens from there.
    #[test]
    fn the_step_of_a_workflow_tells_its_members_as_they_come_and_they_open() {
        let records = Records::new("agents-flow");
        let folder = side::folder(&records.main()).join("workflows/wf_1");
        std::fs::create_dir_all(&folder).unwrap();
        let journal = |lines: &[&str]| std::fs::write(folder.join("journal.jsonl"), lines.join("\n")).unwrap();
        let began = r#"{"type":"started","agentId":"m1","label":"review:parser","phase":"Review"}"#;
        journal(&[began]);
        std::fs::write(folder.join("agent-m1.jsonl"), asked(3, "Look") + &says(9, "It is fine.")).unwrap();
        let mut t = talk("agents-flow");
        t.told.set("follows", true);
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        let mut run = step("w", "review-orbit", "doing", 1.0);
        run.set("agent", J::obj().with("run", "wf_1"));
        t.put(run);
        // Nobody is there: nothing is looked at.
        assert_eq!(t.within.others.wake(), None);
        t.looked_at(1);
        let mut there = There(&records);
        let now = Instant::now();
        let later = |seconds: u64| now + Duration::from_secs(seconds);
        looks(&mut t, &mut there, later(1));
        let flow = |t: &mut Talk| t.item("w").unwrap().get("agent").and_then(|agent| agent.get("flow")).map(J::text).unwrap_or_default();
        assert!(flow(&mut t).starts_with(r#"[{"name":"Review","had":1,"done":0,"failed":0,"members":[{"id":"flow-m1","what":"review:parser","state":"doing""#), "{}", flow(&mut t));
        let told = wire(&t.item("w").unwrap());
        assert!(told.get("agent").unwrap().str("run").is_none());
        journal(&[began, r#"{"type":"result","agentId":"m1","result":"Fine."}"#]);
        looks(&mut t, &mut there, later(4));
        assert!(flow(&mut t).contains(r#""done":1"#), "{}", flow(&mut t));
        let step = asks(&mut t, &mut there, "k1", r#""do":"item","id":"flow-m1""#);
        assert_eq!(step.get("item").map(|item| (item.str("in"), item.str("out"), item.str("turn"))), Some((Some("w"), Some("Fine."), Some("t1"))));
        t.looked_at(0);
        looks(&mut t, &mut there, later(60));
        assert_eq!(t.within.others.wake(), None);
        // Somebody comes again: it is found, and looked at once more.
        t.looked_at(1);
        assert!(t.within.others.wake().is_some());
    }

    /// A run that the plan's limit cut short says that it completed: the words
    /// that go on once the plan starts anew name it, and no other.
    #[test]
    fn what_goes_on_after_the_plan_names_the_runs_that_it_cut_short() {
        let records = Records::new("agents-cut");
        let kept = side::folder(&records.main()).join("workflows");
        let run = |name: &str, lines: &[&str]| {
            std::fs::create_dir_all(kept.join(name)).unwrap();
            std::fs::write(kept.join(name).join("journal.jsonl"), lines.join("\n")).unwrap();
        };
        let (one, two) = (r#"{"type":"started","agentId":"m1","label":"parser","phase":"Review"}"#, r#"{"type":"started","agentId":"m2","label":"notes","phase":"Review"}"#);
        let done = |id: &str| format!(r#"{{"type":"result","agentId":"{id}","result":"Fine."}}"#);
        run("wf_cut", &[one, two, &done("m1"), r#"{"type":"result","agentId":"m2","result":null}"#]);
        run("wf_whole", &[one, &done("m1")]);
        let mut t = talk("agents-cut");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        for (id, what, run) in [("w", "review-orbit", "wf_cut"), ("x", "count-orbit", "wf_whole")] {
            let mut step = step(id, what, "done", 1.0);
            step.set("agent", J::obj().with("run", run));
            t.put(step);
        }
        let mut there = There(&records);
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000,"end":"stopped","by":"plan"}"#));
        let words = t.flows_left("t1", &mut there).unwrap();
        assert!(words.contains("“review-orbit” (run wf_cut: 1 of its 2 sub-agents did not finish).") && !words.contains("count-orbit"), "{words}");
        // One that a person stopped is nobody's to take up again.
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000,"end":"stopped","by":"Ada's iPhone"}"#));
        assert_eq!(t.flows_left("t1", &mut there), None);
    }

    #[test]
    fn what_becomes_of_one_that_another_began_is_told_as_long_as_somebody_is_there() {
        let records = Records::new("agents-later");
        let mut t = followed("agents-told", &records);
        let mut there = There(&records);
        asks(&mut t, &mut there, "k1", r#""do":"agents""#);
        assert_eq!(told_now(&mut t), [""; 0]);
        let now = Instant::now();
        let later = |seconds: u64| now + Duration::from_secs(seconds);
        assert_eq!(looks(&mut t, &mut there, later(3)), [""; 0]);
        records.write("b2", &says(20, "It reads lines."));
        note(&records, "b2", "n2", "a1", "Read the parser", true);
        records.write("b3", &asked(21, "Look"));
        note(&records, "b3", "n3", "b2", "Deeper", false);
        assert_eq!(looks(&mut t, &mut there, later(6)), ["n2 a done It reads lines.", "n3 n2 doing -"]);
        // Whatever stopped the first stopped what worked for it.
        t.put(step("a", "Look around", "stopped", 1.0));
        t.take_out();
        assert_eq!(told(asks(&mut t, &mut there, "k2", r#""do":"agents""#).arr("agents")), ["n3 n2 stopped -", "n2 a done It reads lines.", "b - done -", "n1 a done There are three.", "a - stopped -"]);
        t.looked_at(0);
        note(&records, "b3", "n3", "b2", "Deeper", true);
        assert_eq!(looks(&mut t, &mut there, later(60)), [""; 0]);
        assert_eq!(t.within.others.wake(), None);
    }

    #[test]
    fn of_a_great_many_the_newest_are_told_and_that_there_are_more() {
        let mut t = talk("agents-many");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        for n in 0..230 {
            t.put(step(&format!("s{n}"), "Look", "done", n as f64));
            t.put(request(&format!(r#"{{"id":"x{n}","kind":"text","in":"s{n}","text":"Seen."}}"#)));
        }
        let mut own = Taker::default();
        let list = asks(&mut t, &mut own, "k1", r#""do":"agents""#);
        let ids: Vec<&str> = list.arr("agents").iter().filter_map(|step| step.str("id")).collect();
        assert_eq!((ids.len(), ids[0], ids[199], list.flag("more")), (200, "s229", "s30", true));
        assert_eq!(asks(&mut talk("agents-none"), &mut own, "k1", r#""do":"agents""#).arr("agents").len(), 0);
    }
}
