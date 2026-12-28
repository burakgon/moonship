//! What an agent changed in the list of what it does, as a small step among
//! the others (0.52): "Completed Write the parser, started Run the tests". The
//! list itself stands over the field as it is now ([`todos`](super::todos));
//! in a turn read later one sees by these when which part of it was done.

use super::{AHEAD_OF, J, Talk, now};
use crate::chat::ran;

/// What such a step tells.
pub(super) const LIST: &str = "list";
/// All that stood on it then: with the whole step alone.
const TASKS: &str = "tasks";
/// The most changes that are named.
const NAMED: usize = 8;

/// The step that said the last changes, with the list before those.
#[derive(Debug, Default)]
pub(super) struct Listed(Option<(String, Vec<J>)>);

/// When a list was written, and ahead of what that is told: what its driver
/// says beside it.
#[derive(Debug)]
pub(super) struct Beside {
    wrote: Option<J>,
    ahead: Option<J>,
}

impl Beside {
    /// None of what is no list.
    pub fn of(item: &J) -> Option<Beside> {
        (item.str("kind") == Some("plan")).then(|| Beside { wrote: item.get(now::WROTE).cloned(), ahead: item.get(AHEAD_OF).cloned() })
    }
}

/// A step as clients are told it: without all that stood on the list.
pub(super) fn told(mut step: J) -> J {
    if let Some(mut list) = step.get(LIST).cloned() {
        list.remove(TASKS);
        step.set(LIST, list);
    }
    step
}

/// What is another in `now` than it was `before`: how, and of which words.
/// What is on both is known by its words, or by its place where only those are
/// others. With nothing in common it is another list.
fn changes(before: &[J], now: &[J]) -> Vec<(&'static str, String)> {
    let words = |task: &J| task.str("text").unwrap_or_default().to_owned();
    let mut left: Vec<(usize, &J)> = before.iter().enumerate().collect();
    let mut found: Vec<Option<&J>> = Vec::new();
    for task in now {
        let at = left.iter().position(|(_, old)| words(old) == words(task));
        found.push(at.map(|at| left.remove(at).1));
    }
    if found.iter().all(Option::is_none) {
        left.clear();
    }
    let mut changes = Vec::new();
    for (at, task) in now.iter().enumerate() {
        let state = task.str("state").unwrap_or("next");
        // At the same place on a list as long, with other words.
        let renamed = left.iter().position(|(place, _)| *place == at).filter(|_| found[at].is_none() && before.len() == now.len());
        let was = found[at].or_else(|| renamed.map(|at| left.remove(at).1));
        let how = match was.map(|was| was.str("state").unwrap_or("next")) {
            None => "added",
            Some(before) if before != state => match state {
                "done" => "done",
                "doing" => "doing",
                _ => "next",
            },
            Some(_) if found[at].is_none() => "renamed",
            Some(_) => continue,
        };
        changes.push((how, words(task)));
    }
    // One that is new and begun, or done, at once.
    if let [("added", _)] = changes.as_slice()
        && let Some(task) = now.iter().find(|task| words(task) == changes[0].1)
        && let Some(state @ ("doing" | "done")) = task.str("state")
    {
        changes[0].0 = if state == "done" { "done" } else { "doing" };
    }
    changes.extend(left.into_iter().map(|(_, task)| ("removed", words(task))));
    let order = ["done", "doing", "added", "next", "renamed", "removed"];
    changes.sort_by_key(|(how, _)| order.iter().position(|one| one == how));
    changes
}

/// The changes in words, for a client that has none of its own: the title of
/// the step, and what it is about.
fn in_words(changes: &[(&'static str, String)]) -> (&'static str, String) {
    let title = |how: &str| match how {
        "done" => "Completed",
        "doing" => "Started",
        "added" => "Added",
        "next" => "Marked pending",
        "removed" => "Removed",
        _ => "Updated",
    };
    let mut parts: Vec<(&str, Vec<&str>)> = Vec::new();
    for (how, words) in changes {
        match parts.last_mut() {
            Some((last, all)) if *last == *how => all.push(words),
            _ => parts.push((*how, vec![words.as_str()])),
        }
    }
    let named = |all: &[&str]| if let [one] = all { (*one).to_owned() } else { format!("{} tasks", all.len()) };
    let rest = parts.iter().enumerate().map(|(at, (how, all))| if at == 0 { named(all) } else { format!("{} {}", title(how).to_lowercase(), named(all)) });
    (title(parts.first().map_or("", |(how, _)| how)), rest.collect::<Vec<_>>().join(", "))
}

impl Talk {
    /// The list `plan` was put, where `before` stood: what changed is told, as
    /// it was written. As long as nothing else is done, one step tells all that
    /// changes.
    pub(super) fn list_note(&mut self, plan: &J, before: Option<&J>, from: Beside) {
        let id = plan.str("id").unwrap_or_default();
        let earlier = || self.entries.iter().rev().find(|entry| entry.kind == "plan" && entry.id != id).and_then(|entry| self.item(&entry.id));
        let was = before.cloned().or_else(earlier).map(|plan| plan.arr("steps").to_vec()).unwrap_or_default();
        // One that was all done is over.
        let over = before.is_none() && was.iter().all(|task| task.str("state") == Some("done"));
        let was = if over { Vec::new() } else { was };
        let last = self.entries.iter().rev().find(|entry| !matches!(entry.kind.as_str(), "plan" | "thought")).map(|entry| entry.id.as_str());
        let open = self.listed.0.take().filter(|(step, _)| last == Some(step));
        let (step, was) = open.unwrap_or_else(|| {
            let turn = plan.str("turn").unwrap_or("0");
            let free = (1..).map(|n| format!("list-{n}-{turn}")).find(|id| !self.ids.contains_key(id));
            (free.unwrap_or_default(), was)
        });
        let now = plan.arr("steps");
        let changes = changes(&was, now);
        if changes.is_empty() {
            if self.ids.contains_key(&step) {
                self.remove(&[step]);
            }
            return;
        }
        let (title, what) = in_words(&changes);
        let changed = changes.iter().take(NAMED).map(|(how, words)| J::obj().with("how", *how).with("text", words.as_str())).collect();
        let done = now.iter().filter(|task| task.str("state") == Some("done")).count();
        let mut list = J::obj().with("done", done).with("of", now.len()).with("changed", J::Arr(changed));
        if changes.len() > NAMED {
            list.set("more", changes.len() - NAMED);
        }
        list.set(TASKS, J::Arr(now.iter().map(|task| J::obj().with("text", task.str("text").unwrap_or_default()).with("state", task.str("state").unwrap_or("next"))).collect()));
        let mut item = J::obj().with("id", step.as_str()).with("kind", "step").with("verb", "tool").with("title", title).with("what", what).with("state", "done").with(LIST, list).with(ran::TAME, true);
        if let Some(turn) = plan.str("turn") {
            item.set("turn", turn);
        }
        for (key, value) in [(now::WROTE, from.wrote), (AHEAD_OF, from.ahead)] {
            if let Some(value) = value {
                item.set(key, value);
            }
        }
        self.listed.0 = Some((step, was));
        self.put(item);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{request, talk};
    use super::*;

    fn plan(turn: &str, tasks: &[(&str, &str)]) -> J {
        let tasks = tasks.iter().map(|(text, state)| J::obj().with("text", *text).with("state", *state)).collect();
        J::obj().with("id", format!("plan-{turn}")).with("kind", "plan").with("turn", turn).with("steps", J::Arr(tasks))
    }

    fn turn(id: &str) -> J {
        request(&format!(r#"{{"id":"{id}","kind":"turn","began":1000}}"#))
    }

    /// The steps that say what changed in lists, in their order.
    fn steps(t: &Talk) -> Vec<String> {
        let all = t.entries.iter().filter_map(|entry| t.item(&entry.id)).filter(|item| item.get(LIST).is_some());
        all.map(|step| format!("{} {}", step.str("title").unwrap(), step.str("what").unwrap())).collect()
    }

    #[test]
    fn what_an_agent_changes_in_its_list_stands_among_its_steps_where_it_did_so() {
        let mut t = talk("listed");
        t.head = J::obj().with("agent", "claude");
        t.put(turn("t1"));
        let says = |t: &mut Talk, id: &str| t.put(request(&format!(r#"{{"id":"{id}","kind":"text","turn":"t1","text":"Hm."}}"#)));
        // Each is added by a call of its own: one step says it.
        t.put(plan("t1", &[("Look", "next")]));
        t.put(plan("t1", &[("Look", "next"), ("Mend", "next")]));
        t.put(plan("t1", &[("Look", "next"), ("Mend", "next"), ("Test", "next")]));
        assert_eq!(steps(&t), ["Added 3 tasks"]);
        says(&mut t, "x1");
        t.put(plan("t1", &[("Look", "doing"), ("Mend", "next"), ("Test", "next")]));
        says(&mut t, "x2");
        t.put(plan("t1", &[("Look", "done"), ("Mend", "next"), ("Test", "next")]));
        t.put(plan("t1", &[("Look", "done"), ("Mend", "doing"), ("Test", "next")]));
        assert_eq!(steps(&t), ["Added 3 tasks", "Started Look", "Completed Look, started Mend"]);
        // Told again as it was, it says nothing.
        says(&mut t, "x3");
        t.put(plan("t1", &[("Look", "done"), ("Mend", "doing"), ("Test", "next")]));
        assert_eq!(steps(&t).len(), 3);
        let step = t.item("list-3-t1").unwrap();
        assert_eq!(step.get(LIST).unwrap().text(), r#"{"done":1,"of":3,"changed":[{"how":"done","text":"Look"},{"how":"doing","text":"Mend"}],"tasks":[{"text":"Look","state":"done"},{"text":"Mend","state":"doing"},{"text":"Test","state":"next"}]}"#);
        // The whole list goes with the whole step alone.
        assert_eq!(super::super::wire(&step).get(LIST).unwrap().get(TASKS), None);
        assert_eq!((step.str("turn"), step.str("verb"), step.str("state")), (Some("t1"), Some("tool"), Some("done")));
        // What is left goes on in the next turn; one done and begun again.
        t.put(turn("t2"));
        t.put(plan("t2", &[("Look", "next"), ("Mend", "done"), ("Test it", "next")]));
        assert_eq!(steps(&t).last().unwrap(), "Completed Mend, marked pending Look, updated Test it");
        t.put(request(r#"{"id":"x4","kind":"text","turn":"t2","text":"Hm."}"#));
        t.put(plan("t2", &[("Mend", "done"), ("Test it", "doing")]));
        assert_eq!(steps(&t).last().unwrap(), "Started Test it, removed Look");
        // It goes with its turn.
        t.apply(super::super::Event::Gone(vec!["t2".into()]), &mut super::super::tests::Taker::default());
        assert_eq!(steps(&t).len(), 3);
    }

    #[test]
    fn another_list_is_added_and_one_that_was_all_done_is_over() {
        let mut t = talk("listed-anew");
        t.put(turn("t1"));
        t.put(plan("t1", &[("Look", "doing")]));
        assert_eq!(steps(&t), ["Started Look"]);
        t.put(turn("t2"));
        t.put(plan("t2", &[("Draw", "doing"), ("Paint", "next")]));
        assert_eq!(steps(&t), ["Started Look", "Added 2 tasks"]);
        t.put(request(r#"{"id":"x1","kind":"text","turn":"t2","text":"Hm."}"#));
        t.put(plan("t2", &[("Draw", "done"), ("Paint", "done")]));
        assert_eq!(steps(&t).last().unwrap(), "Completed 2 tasks");
        t.put(turn("t3"));
        t.put(plan("t3", &[("Draw", "next")]));
        assert_eq!(steps(&t).last().unwrap(), "Added Draw");
        // Taken back before anything else was done, nothing changed.
        t.put(plan("t3", &[]));
        assert_eq!(steps(&t).len(), 3);
        t.put(plan("t3", &(0..20).map(|_| ("Same", "next")).collect::<Vec<_>>()));
        let list = t.item("list-1-t3").unwrap().get(LIST).cloned().unwrap();
        assert_eq!((list.arr("changed").len(), list.num("more")), (8, Some(12.0)));
    }
}
