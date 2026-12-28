//! The sub-agents an agent set to work: a row for each, by what it was given,
//! and behind that what it does now or what came of it. Three or more begun
//! one after another have a line over them, which is all that is left of them
//! once all are over.

use super::*;
use crate::chat::js::J;

/// How many sub-agents begun in a row are one line, and how many of more are
/// in sight under it while they work.
const GROUP: usize = 3;
const SEEN: usize = 5;
/// The part of the first of them that the line over them is.
const ALL: u8 = 12;
/// The part of its step that the first member of a workflow is.
const MEMBER: u8 = 60;

/// What a Stop in `row` ends, as `Act::Halt` has it: its step, or all of the
/// sub-agents the row is the line over.
pub fn halts(row: &Row) -> String {
    if row.part == ALL { format!("{}/agents", row.id) } else { row.id.clone() }
}

impl Built {
    /// The steps that `row` tells of.
    pub fn told_by<'b>(&'b self, row: &'b Row) -> Vec<&'b str> {
        match self.groups.get(&row.id).filter(|_| row.part == ALL) {
            Some(group) => group.iter().map(String::as_str).collect(),
            None if matches!(row.body, Body::Step { .. }) => vec![&row.id],
            None => Vec::new(),
        }
    }

    /// The steps that a Stop ends, by what `halts` calls it.
    pub fn halted(&self, id: &str) -> Vec<String> {
        id.strip_suffix("/agents").and_then(|first| self.groups.get(first)).map_or_else(|| vec![id.to_owned()], Vec::clone)
    }
}

/// The step of a sub-agent.
pub fn is_agent(item: &Item) -> bool {
    item.kind == "step" && item.str("verb") == "agent"
}

/// Of what is left in sight under a folded turn: which of its sub-agents are.
/// Those begun together stay together while one of them works.
pub(super) fn stay<'b>(own: &[&'b Item]) -> HashSet<&'b str> {
    let mut stay = HashSet::new();
    for group in own.chunk_by(|one, next| is_agent(one) && is_agent(next)) {
        if is_agent(group[0]) && group.iter().any(|agent| doing(agent)) {
            stay.extend(group.iter().map(|agent| agent.id.as_str()));
        }
    }
    stay
}

/// What the row of a sub-agent calls it: what it was given, by its first line.
pub fn task(item: &Item) -> String {
    let given = item.str("what").lines().map(str::trim).find(|line| !line.is_empty());
    given.map_or_else(|| item.j.str("title").unwrap_or("Sub-agent").to_owned(), visible)
}

/// How many of a group did what: "1 done, 3 working"; nothing where its sign
/// says it of all.
fn states(group: &[&Item]) -> String {
    let of = |state: &str| group.iter().filter(|agent| agent.str("state") == state).count();
    let states = [(of("done"), "done"), (of("doing"), "working"), (of("failed"), "failed"), (of("stopped"), "stopped"), (of("refused"), "not allowed")];
    let words: Vec<String> = states.iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect();
    if words.len() == 1 && matches!(group[0].str("state"), "done" | "doing") { String::new() } else { words.join(", ") }
}

/// Whether the step of sub-agent `item` is a run of a workflow, which has many.
fn is_flow(item: &Item) -> bool {
    item.j.get("agent").is_some_and(|agent| agent.get("flow").is_some()) || item.str("title").ends_with(" a workflow")
}

/// Whether what a workflow came back with is data for its agent.
pub(super) fn is_data(item: &Item) -> bool {
    !flow(item).is_empty() && [item.str("came"), item.str("out")].iter().any(|said| said.trim_start().starts_with(['{', '[']))
}

fn flow(item: &Item) -> &[J] {
    item.j.get("agent").map(|agent| agent.arr("flow")).unwrap_or_default()
}

/// How far the phases of a workflow are: "Review 5 of 5, 1 failed · Verify 1 of 3".
pub(super) fn phases(item: &Item) -> Option<String> {
    let count = |phase: &J, key: &str| phase.num(key).unwrap_or(0.).max(0.);
    let one = |phase: &J| {
        let name = phase.str("name").filter(|name| !name.is_empty()).unwrap_or("Sub-agents");
        let over = count(phase, "done") + count(phase, "failed");
        let failed = Some(count(phase, "failed")).filter(|n| *n > 0.).map_or(String::new(), |n| format!(", {n} failed"));
        format!("{} {over} of {}{failed}", visible(name), count(phase, "had"))
    };
    let all: Vec<String> = flow(item).iter().map(one).collect();
    (!all.is_empty()).then(|| all.join(" · "))
}

/// The step of a member of a workflow, by its id, as the step of the run tells
/// it: enough to open its conversation.
pub fn member(c: &Conversation, id: &str) -> Option<J> {
    fn of<'c>(item: &'c Item, id: &str) -> Option<(&'c Item, J)> {
        flow(item).iter().flat_map(|phase| phase.arr("members")).find(|member| member.str("id") == Some(id)).map(|member| (item, member.clone()))
    }
    let (run, member) = c.items.iter().rev().filter(|item| is_agent(item)).find_map(|item| of(item, id))?;
    Some(member.with("kind", "step").with("verb", "agent").with("in", run.id.as_str()).with("turn", run.turn.as_deref().unwrap_or_default()).with("at", run.j.num("at").unwrap_or_default()).with("agent", J::obj().with("opens", true)))
}

/// The sign of a sub-agent that is over, or of several.
fn sign(failed: bool, stopped: bool) -> (Icon, Ink) {
    match (failed, stopped) {
        (true, _) => (Icon::Failed, Ink::Red),
        (_, true) => (Icon::Unfinished, Ink::Tertiary),
        _ => (Icon::Complete, Ink::Tertiary),
    }
}

impl<'a> Builder<'a> {
    /// Whether the agent waits for the person, for something sub-agent `item`
    /// asked for.
    pub(super) fn asks_for(&self, item: &Item) -> bool {
        let asked = |id: &str| self.asked.as_deref() == Some(id);
        doing(item) && (asked(&item.id) || self.asking.contains(item.id.as_str()) || self.children.get(item.id.as_str()).is_some_and(|kids| kids.iter().any(|kid| asked(&kid.id))))
    }

    /// The rows of `items`, sub-agents begun in a row under one line.
    pub(super) fn each(&mut self, items: &[&'a Item]) {
        for group in items.chunk_by(|one, next| is_agent(one) && is_agent(next)) {
            if group.len() < GROUP {
                group.iter().for_each(|item| self.item(item, 0));
            } else {
                self.group(group);
            }
        }
    }

    /// Three sub-agents or more: the line over them, and while one of them
    /// works a row for each, so that one sees what they do. The person shuts
    /// them, or opens them once they are over.
    fn group(&mut self, group: &[&'a Item]) {
        let first = group[0];
        let works = group.iter().any(|agent| doing(agent));
        let all = format!("{}/agents", first.id);
        let key = if works { format!("{all}-shut") } else { all.clone() };
        let open = self.opened.runs.contains(&key) != works;
        let any = |state: &str| group.iter().any(|agent| agent.str("state") == state);
        let (icon, ink) = sign(any("failed"), any("stopped") && !any("done"));
        let began = group.iter().filter_map(|agent| agent.j.num("began")).filter(|began| *began > 1e12).fold(f64::INFINITY, f64::min);
        let over = group.iter().filter_map(|agent| Some(agent.j.num("began")? + agent.j.num("ms")?)).fold(0., f64::max);
        let took = Some(if works { self.now } else { over } - began).filter(|ms| ms.is_finite() && *ms >= 1000.);
        let mut right: Vec<(String, Ink)> = took.map(|ms| (super::took(ms), Ink::Tertiary)).into_iter().collect();
        if !open && group.iter().any(|agent| self.asks_for(agent)) {
            right.insert(0, ("asks you".into(), Ink::Amber));
        }
        let verb = format!("{} sub-agents", group.len());
        // Where two or more can be stopped, all of them with one press.
        let stop = group.iter().filter(|agent| doing(agent) && agent.j.flag("stop")).count() > 1;
        fit(self.width, &verb, &mut right, stop);
        let body = Body::Step { icon, ink, verb, told: false, what: states(group), letters: letters("agent"), right, depth: 0, opens: true, open, spins: works, stop, talks: false };
        self.push(first, ALL, Kind::Step, 28., 0., self.width, body, Some(Act::Run(key)));
        self.groups.insert(first.id.clone(), group.iter().map(|agent| agent.id.clone()).collect());
        // Of many, those that say most: one that asks, those at work, then
        // the rest; each stays where it began.
        let mut seen: Vec<usize> = (0..group.len()).collect();
        if works && group.len() > SEEN + 1 && !self.opened.runs.contains(&all) {
            seen.sort_by_key(|&k| (!self.asks_for(group[k]), !doing(group[k]), group[k].str("state") != "failed"));
            seen.truncate(SEEN);
            seen.sort_unstable();
        }
        for (k, agent) in group.iter().enumerate() {
            // One that asks, or that the person opened, stays in sight.
            if open && seen.contains(&k) || !open && (self.asks_for(agent) || self.opened.steps.contains(&agent.id)) {
                self.grouped = true;
                self.item(agent, 1);
                self.grouped = false;
            }
        }
        if open && seen.len() < group.len() {
            let label = format!("{} more", group.len() - seen.len());
            self.push(first, 16, Kind::Step, 28., 37.5, self.width - 37.5, Body::Fold { label, open: false, warn: false }, Some(Act::Run(all)));
        }
    }

    /// The members of a workflow under its line, by their phases: each opens
    /// its conversation.
    pub(super) fn members(&mut self, item: &'a Item, depth: usize, indent: f64) {
        let (left, room) = (indent + 25., self.width - indent - 25.);
        let (mut part, mut more) = (MEMBER, 0.);
        for phase in flow(item) {
            let members = phase.arr("members");
            more += phase.num("had").unwrap_or(0.) - members.len() as f64;
            for member in members.iter().take((u8::MAX - part) as usize) {
                let state = member.str("state").unwrap_or_default();
                let spins = state == "doing";
                let (icon, ink) = sign(state == "failed", state == "stopped");
                let time = if spins { member.num("began").filter(|began| *began > 1e12).map(|began| self.now - began) } else { member.num("ms") };
                let mut right: Vec<(String, Ink)> = time.filter(|ms| *ms >= 1000.).map(|ms| (super::took(ms), Ink::Tertiary)).into_iter().collect();
                if matches!(state, "failed" | "stopped") {
                    right.insert(0, (state.to_owned(), ink));
                }
                let name = member.str("what").map(visible).filter(|name| !name.is_empty()).unwrap_or_else(|| "Sub-agent".into());
                fit(room, &page::cut(Style::Tab, &name, 120, 1.), &mut right, false);
                let (_, to) = step_room(room, "", &right, false);
                let verb = page::cut(Style::Tab, &name, (to - TOLD).max(24.) as i32, 1.);
                let what = phase.str("name").map(visible).unwrap_or_default();
                let body = Body::Step { icon, ink, verb, told: false, what, letters: letters("agent"), right, depth: depth + 1, opens: true, open: false, spins, stop: false, talks: false };
                let act = member.str("id").map(|id| Act::Aside(id.to_owned()));
                self.push(item, part, Kind::Step, 28., left, room, body, act);
                part += 1;
            }
        }
        if more > 0. {
            self.push(item, 22, Kind::Fold, 28., left, room, Body::Fold { label: format!("{more} more in Sub-agents"), open: false, warn: false }, None);
        }
    }

    /// What a sub-agent came back with, under its line: an answer, which reads
    /// as any other, and a long one from its beginning.
    pub(super) fn report(&mut self, item: &'a Item, indent: f64) {
        let (left, room) = (indent + 25., self.width - indent - 25.);
        let laid = self.laid(item, 1, Lay::Report(room));
        let (long, whole) = (laid.folds(LONG_TEXT, FOLDED_TEXT), self.opened.whole.contains(&item.id));
        let height = if long && !whole { FOLDED_TEXT } else { laid.height + 8. };
        self.y += 2.;
        self.push(item, 1, Kind::Box, height, left, room, Body::Text { laid }, None);
        self.laid_by(Lay::Report(room));
        if long {
            let label = if whole { "Show Less" } else { "Show All" }.to_owned();
            self.push(item, 7, Kind::Fold, 28., left, room, Body::Fold { label, open: whole, warn: false }, Some(Act::Whole(item.id.clone())));
        }
    }

    /// What the row of a sub-agent says: its sign, what it was given, and what
    /// it does now or what came of it. One that stands `alone` says what it is.
    pub(super) fn of_agent(&self, item: &Item, alone: bool) -> (Icon, Ink, String, String) {
        let state = item.str("state");
        let (icon, ink) = if state == "refused" { (Icon::Unfinished, Ink::Tertiary) } else { sign(state == "failed", state == "stopped") };
        let does = || {
            let told = item.j.get("does").and_then(|does| does.str("text")).map(str::to_owned);
            // Else by its last step, where the program tells its steps.
            told.or_else(|| {
                let kids = self.children.get(item.id.as_str())?;
                let last = kids.iter().rev().find(|kid| kid.kind == "step" && self.asked.as_deref() != Some(kid.id.as_str()))?;
                let (words, own) = called(last);
                Some(if own { words } else { format!("{} {words}", last.str("title")).trim().to_owned() })
            })
        };
        let flow = phases(item);
        // What a workflow comes back with is often data, which says nothing in a line.
        let came = item.j.str("came").filter(|_| !is_data(item)).map(str::to_owned);
        let says = if state == "doing" { flow.or_else(does) } else { came.or(flow) };
        let says = says.map(|says| visible(says.trim())).filter(|says| !says.is_empty());
        let kind = if is_flow(item) { "Workflow" } else { "Sub-agent" };
        let what = if alone { std::iter::once(kind.to_owned()).chain(says).collect::<Vec<_>>().join(" · ") } else { says.unwrap_or_default() };
        (icon, ink, task(item), what)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{conversation, rows_of};
    use super::*;

    fn agent(task: &str, state: &str, more: &str) -> String {
        format!(r#""verb":"agent","title":"Asking a sub-agent","what":"{task}","began":1999999940000,"state":"{state}"{more}"#)
    }

    fn rows(steps: &[String], end: &str, opened: &Opened) -> Vec<String> {
        rows_of(&steps.iter().map(String::as_str).collect::<Vec<_>>(), end, opened)
    }

    #[test]
    fn a_workflow_says_how_far_its_phases_are_and_opened_has_its_members_each_with_its_conversation() {
        let set = r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":1},{"id":"w","kind":"step","turn":"t","at":2,"verb":"agent","title":"Running a workflow","what":"review-orbit","state":"doing","began":1999999940000,"agent":{"flow":[{"name":"Review","had":2,"done":1,"failed":1,"members":[{"id":"flow-1","what":"review:parser","state":"done","ms":12000},{"id":"flow-2","what":"review:notes","state":"failed"}]},{"name":"Verify","had":3,"done":0,"failed":0,"members":[{"id":"flow-3","what":"verify:all","state":"doing"}]}]}}]}"#;
        let conv = conversation(&[set]);
        let line = |opened: &Opened| {
            let built = build(&conv, &mut Cache::default(), opened, 700., 2_000_000_000_000.);
            built.rows.iter().filter_map(|row| if let Body::Step { verb, what, .. } = &row.body { Some((verb.clone(), what.clone(), row.act.clone())) } else { None }).collect::<Vec<_>>()
        };
        let press = |id: &str| Some(Act::Aside(id.into()));
        assert_eq!(line(&Opened::default()), [("review-orbit".into(), "Workflow · Review 2 of 2, 1 failed · Verify 0 of 3".into(), Some(Act::Step("w".into())))]);
        let mut opened = Opened::default();
        opened.steps.insert("w".into());
        assert_eq!(line(&opened)[1..], [("review:parser".into(), "Review".into(), press("flow-1")), ("review:notes".into(), "Review".into(), press("flow-2")), ("verify:all".into(), "Verify".into(), press("flow-3"))]);
        let step = member(&conv, "flow-2").unwrap();
        assert_eq!((step.str("in"), step.str("what"), step.get("agent").unwrap().flag("opens")), (Some("w"), Some("review:notes"), true));
    }

    #[test]
    fn each_sub_agent_is_named_with_what_it_does_now_and_with_what_came_of_it() {
        let does = |text: &str| format!(r#","does":{{"text":"{text}","since":1999999990000}}"#);
        let (one, two) = (agent("Look at the cache", "doing", &does("Reading src/cache.ts")), agent("Look at the list", "done", r#","ms":30000,"came":"It is keyed by its place.""#));
        let opened = Opened::default();
        // Alone each says that it is one; its line has all there is to say.
        assert_eq!(rows(&[one.clone(), two.clone()], "", &opened)[1..], ["Look at the cache Sub-agent · Reading src/cache.ts 1 m", "Look at the list Sub-agent · It is keyed by its place. 30 s"]);
        // Of three or more a line over them does, and how many did what.
        let three = [one.clone(), two.clone(), agent("Look at the phone", "doing", "")];
        assert_eq!(rows(&three, "", &opened)[1..], ["3 sub-agents 1 done, 2 working 1 m", "Look at the cache Reading src/cache.ts 1 m", "Look at the list It is keyed by its place. 30 s", "Look at the phone  1 m"]);
        // A press shuts them, and once all are over they are one line.
        let shut = Opened { runs: ["s0/agents-shut".to_owned()].into(), ..Opened::default() };
        assert_eq!(rows(&three, "", &shut)[1..], ["3 sub-agents 1 done, 2 working 1 m"]);
        let over = [two.clone(), two.clone(), two.clone()];
        assert_eq!(rows(&over, "", &opened)[1..], ["3 sub-agents  30 s"]);
        let open = Opened { runs: ["s0/agents".to_owned()].into(), ..Opened::default() };
        assert_eq!(rows(&over, "", &open).len(), 5);
        // What went wrong is said.
        let failed = [two.clone(), two, agent("Look at the phone", "failed", r#","ms":3000"#)];
        assert_eq!(rows(&failed, "", &opened)[1], "3 sub-agents 2 done, 1 failed 30 s");
    }

    #[test]
    fn a_sub_agents_row_leads_into_its_conversation_where_that_can_be_read() {
        let made = |more: &str, opened: &Opened| {
            let set = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1}},{{"id":"s","kind":"step","turn":"t","at":2,{}}}]}}"#, agent("Look at the cache", "done", more));
            build(&conversation(&[&set]), &mut Cache::default(), opened, 600., 2e12).rows
        };
        let opened = Opened { steps: ["s".to_owned()].into(), ..Opened::default() };
        let leads = |rows: &[Row]| rows.iter().filter(|row| row.act == Some(Act::Aside("s".into()))).map(words).collect::<Vec<_>>();
        let told = r#","ms":30000,"out":"By its place.","agent":{"opens":true}"#;
        assert_eq!(leads(&made(told, &opened)), ["Open Conversation"]);
        assert!(leads(&made(told, &Opened::default())).is_empty());
        // With nothing to show under it the row itself does.
        assert_eq!(leads(&made(r#","ms":30000,"agent":{"opens":true}"#, &Opened::default())).len(), 1);
        // An older program tells no conversation.
        assert!(leads(&made(r#","ms":30000,"out":"By its place.""#, &opened)).is_empty());
    }

    #[test]
    fn what_a_sub_agent_came_back_with_reads_as_an_answer_does() {
        let laid = |out: &str, opened: &Opened| {
            let step = agent("Look at the cache", "done", &format!(r#","ms":30000,"came":"It is keyed by its place.","out":"{out}""#));
            let set = format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1}},{{"id":"s","kind":"step","turn":"t","at":2,{step}}}]}}"#);
            build(&conversation(&[&set]), &mut Cache::default(), opened, 600., 2e12).rows
        };
        let mut opened = Opened { steps: ["s".to_owned()].into(), ..Opened::default() };
        // Its own words, without the signs they were written with, and in no box.
        let rows = laid(r"**It is keyed by its place.** See `src/cache.ts:6`.\n\n- The web\n- The phone", &opened);
        let report = rows.iter().find(|row| row.reports()).unwrap();
        assert!(matches!(report.body, Body::Text { .. }) && report.x == 25. && rows.iter().all(|row| !matches!(row.body, Body::Box { .. })), "{rows:?}");
        let said = words(report);
        assert!(said.starts_with("It is keyed by its place. See src/cache.ts:6.") && said.contains("The phone") && !said.contains(['*', '`']), "{said}");
        // Of a long one the beginning, and a press shows all of it.
        let long = (0..90).map(|n| format!("Part {n} of what was found.")).collect::<Vec<_>>().join(r"\n\n");
        let folded = laid(&long, &opened);
        let [.., report, more] = folded.as_slice() else { panic!() };
        assert_eq!((report.height, words(more), more.act.clone()), (FOLDED_TEXT, "Show All".to_owned(), Some(Act::Whole("s".into()))));
        opened.toggle(more.act.as_ref().unwrap());
        let whole = laid(&long, &opened);
        let [.., report, less] = whole.as_slice() else { panic!() };
        assert!(report.height > LONG_TEXT && words(less) == "Show Less", "{}", report.height);
    }

    #[test]
    fn of_many_sub_agents_those_at_work_are_in_sight_where_they_began() {
        let steps: Vec<String> = (0..9).map(|n| agent(&format!("Part {n}"), if n % 2 == 0 { "done" } else { "doing" }, "")).collect();
        let names = |opened: &Opened| rows(&steps, "", opened).iter().filter(|said| said.starts_with("Part") || said.ends_with("more")).map(|said| said.split(' ').take(2).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
        assert_eq!(names(&Opened::default()), ["Part 0", "Part 1", "Part 3", "Part 5", "Part 7", "4 more"]);
        assert_eq!(names(&Opened { runs: ["s0/agents".to_owned()].into(), ..Opened::default() }).len(), 9);
        // One more than fit is no line of its own.
        assert_eq!(rows(&steps[..6], "", &Opened::default()).len(), 8);
    }

    #[test]
    fn sub_agents_at_work_stay_under_a_turn_that_is_over_with_those_begun_beside_them() {
        let steps = [agent("One", "done", r#","ms":9000"#), agent("Two", "doing", ""), agent("Three", "done", r#","ms":9000"#)];
        let end = r#","ms":60000,"end":"done""#;
        assert_eq!(rows(&steps, end, &Opened::default()), ["Worked for 1 m · 3 steps", "3 sub-agents 2 done, 1 working 1 m", "One  9 s", "Two  1 m", "Three  9 s"]);
        let over = [steps[0].clone(), steps[2].clone(), steps[2].clone()];
        assert_eq!(rows(&over, end, &Opened::default()), ["Worked for 1 m · 3 steps"]);
    }

    /// What a sub-agent asks for is its own step, and stands on the card: the
    /// sub-agent itself is in sight, also where its step was not told.
    #[test]
    fn a_sub_agent_that_asks_for_a_step_stays_in_sight() {
        let step = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t",{more}}}"#);
        let told = |inner: &str| {
            let ask = r#"{"id":"q","kind":"ask","turn":"t","in":"a","at":6,"of":"allow","state":"open","title":"Run this command?","code":"make"}"#;
            let steps = [step("a", r#""at":3,"verb":"agent","what":"Check the build","state":"doing""#), step("b", &format!(r#""in":"a","at":4,"verb":"run","title":"Runs","what":"make","state":"{inner}""#)), ask.to_owned()].join(",");
            format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0}},{steps}],"state":{{"asks":["q"]}}}}"#)
        };
        let opened = Opened { steps: ["a".to_owned()].into(), ..Opened::default() };
        for (inner, rows) in [("doing", 1), ("done", 2)] {
            let built = build(&conversation(&[&told(inner)]), &mut Cache::default(), &opened, 600., 0.);
            let said: Vec<String> = built.rows.iter().filter(|row| matches!(row.body, Body::Step { .. })).map(words).collect();
            assert!(said.len() == rows && said[0].starts_with("Check the build ") && said[0].contains(" asks you"), "{inner}: {said:?}");
        }
    }

    /// The line over several tells of all of them, and its Stop ends all of
    /// those that can be stopped alone; the row of one, and its Stop, only
    /// that.
    #[test]
    fn the_line_over_several_tells_of_all_and_stops_all() {
        let step = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t","at":3,"verb":"agent","what":"Look at {id}",{more}}}"#);
        let told = |stops: [bool; 4]| {
            let agents: Vec<String> = ["a", "b", "c", "d"].iter().zip(stops).map(|(id, stops)| step(id, if stops { r#""state":"doing","stop":true"# } else { r#""state":"done""# })).collect();
            let c = conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":0}},{}]}}"#, agents.join(","))]);
            build(&c, &mut Cache::default(), &Opened::default(), 600., 0.)
        };
        let stop = |row: &Row| matches!(row.body, Body::Step { stop: true, .. });
        let built = told([true, false, true, true]);
        let rows: Vec<&Row> = built.rows.iter().filter(|row| matches!(row.body, Body::Step { .. })).collect();
        assert_eq!(rows.iter().map(|row| (built.told_by(row), built.halted(&halts(row)), stop(row))).collect::<Vec<_>>(), [
            (vec!["a", "b", "c", "d"], ["a", "b", "c", "d"].map(str::to_owned).to_vec(), true),
            (vec!["a"], vec!["a".to_owned()], true),
            (vec!["b"], vec!["b".to_owned()], false),
            (vec!["c"], vec!["c".to_owned()], true),
            (vec!["d"], vec!["d".to_owned()], true),
        ]);
        // One alone is stopped at its own row.
        let built = told([false, false, true, false]);
        assert_eq!(built.rows.iter().filter(|row| stop(row)).map(halts).collect::<Vec<_>>(), ["c"]);
    }

    #[test]
    fn a_sub_agent_that_asks_says_so_whatever_is_shut() {
        let ask = r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":0},{"id":"a","kind":"step","turn":"t","at":2,"verb":"agent","what":"One","state":"doing"},{"id":"b","kind":"step","turn":"t","at":3,"verb":"agent","what":"Two","state":"doing"},{"id":"c","kind":"step","turn":"t","at":4,"verb":"agent","what":"Three","state":"doing"},{"id":"q","kind":"ask","turn":"t","in":"b","at":5,"of":"choose","state":"open"}],"state":{"asks":["q"]}}"#;
        let opened = Opened { runs: ["a/agents-shut".to_owned()].into(), ..Opened::default() };
        let built = build(&conversation(&[ask]), &mut Cache::default(), &opened, 600., 0.);
        assert_eq!(built.rows.iter().map(words).collect::<Vec<_>>(), ["3 sub-agents  asks you", "Two  asks you"]);
        let wide = |width: f64| words(&build(&conversation(&[&ask.replace("Two", "Look at everything there is in this folder and its folders")]), &mut Cache::default(), &opened, width, 0.).rows[1]);
        // A long one is cut before that.
        assert!(wide(600.).ends_with("folders  asks you") && wide(300.).ends_with("…  asks you"), "{} {}", wide(600.), wide(300.));
    }
}
