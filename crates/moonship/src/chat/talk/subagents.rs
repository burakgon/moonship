//! What each sub-agent at work does now, and since when (0.48): told on its
//! step, in the words the line at the end of the chat has for the agent
//! itself. Where its own steps are items of the chat they tell it, else its
//! driver does ([`Event::Inside`](super::Event::Inside)). What is not known
//! is not said.

use super::now::Told;
use super::{J, Talk, wire};
use crate::chat::show::sentence;
use std::collections::HashMap;

/// The members of a sub-agent's step that tell it, and, once it ended, what
/// came of it.
const DOES: &str = "does";
const CAME: &str = "came";

#[derive(Debug, Default)]
pub(super) struct Subagents {
    /// Those at work, by their steps.
    at_work: HashMap<String, AtWork>,
    /// Something was heard of one since they were looked at.
    stirred: bool,
}

#[derive(Debug, Default)]
struct AtWork {
    /// What is told of it.
    told: Option<Told>,
    /// Its own steps as its driver said them, the newest first.
    said: Vec<J>,
    /// When one of its own last began or ended, and the step that did last.
    last: f64,
    did: Option<(f64, String)>,
}

impl Subagents {
    /// A step as it is put: one of a sub-agent at work with what is told of
    /// that already, one that ended without.
    pub fn keeps(&mut self, mut item: J) -> J {
        if item.str("kind") != Some("step") || item.str("verb") != Some("agent") {
            return item;
        }
        item.remove(DOES);
        let id = item.str("id").unwrap_or_default().to_owned();
        if item.str("state") != Some("doing") || item.get("in").is_some() {
            self.at_work.remove(&id);
        } else if let Some((.., does)) = &self.at_work.entry(id).or_default().told {
            item.set(DOES, does.clone());
        }
        item
    }

    /// How many are at work.
    pub fn count(&self) -> u32 {
        self.at_work.len() as u32
    }

    /// An item that was put at `when`.
    pub fn note(&mut self, item: &J, when: f64) {
        if let Some(one) = item.str("in").and_then(|step| self.at_work.get_mut(step)) {
            one.last = one.last.max(when);
            if item.str("kind") == Some("step") && one.did.as_ref().is_none_or(|(last, _)| *last <= when) {
                one.did = Some((when, item.str("id").unwrap_or_default().to_owned()));
            }
            self.stirred = true;
        }
    }
}

impl Talk {
    /// A sub-agent's step that ended, with what came of it in one line: why
    /// it failed, else how its report begins, which may be its last words
    /// inside it.
    pub(super) fn came(&self, mut item: J) -> J {
        let ended = item.str("kind") == Some("step") && item.str("verb") == Some("agent") && !matches!(item.str("state"), Some("doing" | "stopped"));
        if !ended || item.get(CAME).is_some() {
            return item;
        }
        let id = item.str("id").unwrap_or_default();
        let words = |item: &J, of: &str| item.str(of).map(sentence).filter(|words| !words.is_empty());
        let inside = || self.entries.iter().rev().filter(|entry| entry.kind == "text").filter_map(|entry| entry.item.as_ref()).filter(|text| text.str("in") == Some(id)).find_map(|text| words(text, "text"));
        if let Some(came) = words(&item, "why").or_else(|| words(&item, "out")).or_else(inside) {
            item.set(CAME, came);
        }
        item
    }

    /// What the driver says of the sub-agent of step `step`.
    pub(super) fn is_inside(&mut self, step: &str, own: Vec<J>, last: f64) {
        let own = own.into_iter().map(|item| self.in_short(item)).collect();
        if let Some(one) = self.subagents.at_work.get_mut(step) {
            (one.said, one.last) = (own, last);
            self.subagents.stirred = true;
        }
    }

    /// Looks anew at what each does, and tells what is another than before.
    pub(super) fn look_inside(&mut self) {
        if !std::mem::take(&mut self.subagents.stirred) {
            return;
        }
        self.subagents.at_work.retain(|step, _| self.ids.contains_key(step));
        let at_work = &self.subagents.at_work;
        // Its steps under way and the newest of all it did: they come after
        // its own.
        let mut own: HashMap<&str, Vec<&J>> = HashMap::new();
        let from = at_work.keys().filter_map(|step| self.ids.get(step)).min().copied().unwrap_or(self.entries.len());
        for item in self.entries[from..].iter().rev().filter_map(|entry| entry.item.as_ref()) {
            if matches!(item.str("kind"), Some("step" | "text" | "thought"))
                && let Some((step, _)) = item.str("in").and_then(|step| at_work.get_key_value(step))
            {
                let own = own.entry(step).or_default();
                if own.is_empty() || item.str("state") == Some("doing") {
                    own.push(item);
                }
            }
        }
        let mut told = Vec::new();
        for (step, one) in at_work {
            let own = own.remove(step.as_str()).unwrap_or_else(|| one.said.iter().collect());
            let did = one.did.as_ref().and_then(|(_, step)| self.entries[*self.ids.get(step)?].item.as_ref());
            let did = did.or_else(|| own.iter().copied().find(|item| item.str("kind") == Some("step")));
            let mut does = self.does_by(&own, one.last, 0.).map(|does| does.having(did).briefly().tell(one.told.as_ref(), !self.helper));
            if let Some((.., does)) = &mut does {
                does.remove("item");
                does.remove("agents");
            }
            if does.as_ref().map(|(.., does)| does) != one.told.as_ref().map(|(.., told)| told) {
                told.push((step.clone(), does));
            }
        }
        let mut items = Vec::new();
        for (step, does) in told {
            let index = self.ids[&step];
            if let Some(item) = self.entries[index].item.as_mut() {
                match &does {
                    Some((.., does)) => item.set(DOES, does.clone()),
                    None => drop(item.remove(DOES)),
                }
                items.push((index, wire(item)));
            }
            if let Some(one) = self.subagents.at_work.get_mut(&step) {
                one.told = does;
            }
        }
        if items.is_empty() {
            return;
        }
        self.flush_growth();
        let (at, items): (Vec<usize>, Vec<J>) = items.into_iter().unzip();
        self.line(J::obj().with("set", J::Arr(items)));
        for index in at {
            self.entries[index].n = self.n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{request, talk};
    use super::*;

    /// What is told of the sub-agent of step `id`: its words and since when.
    fn does(talk: &mut Talk, id: &str) -> Option<(String, f64)> {
        talk.publish_state();
        let does = talk.item(id)?.get(DOES).cloned()?;
        Some((does.str("text")?.to_owned(), does.num("since").unwrap_or_default()))
    }

    #[test]
    fn a_sub_agent_says_what_it_does_now_by_its_own_steps_until_it_ends() {
        let mut t = talk("subagents");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        let agent = |state: &str| request(&format!(r#"{{"id":"a1","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Look","state":"{state}","background":true,"began":1500}}"#));
        t.put(agent("doing"));
        // Nothing is known of it yet, and nothing is said.
        assert_eq!(does(&mut t, "a1"), None);
        t.put(request(r#"{"id":"s1","kind":"step","in":"a1","verb":"run","title":"Running","what":"cargo test","about":"Run the tests","state":"doing","wrote":2000}"#));
        t.put(request(r#"{"id":"s2","kind":"step","in":"a1","verb":"read","title":"Reading","what":"/private/tmp/orbit/src/main.rs","state":"doing","wrote":2100}"#));
        t.take_out();
        assert_eq!(does(&mut t, "a1"), Some(("Reading …/src/main.rs and 1 more".into(), 2100.)));
        // Every client is told of it with the step, once.
        let told = t.take_out();
        assert_eq!(told.iter().filter(|line| line.contains(r#""does":{"text":"Reading"#)).count(), 1, "{told:?}");
        t.put(request(r#"{"id":"s2","kind":"step","in":"a1","verb":"read","title":"Read","what":"/private/tmp/orbit/src/main.rs","state":"done","wrote":2200}"#));
        assert_eq!(does(&mut t, "a1"), Some(("Run the tests".into(), 2000.)));
        t.put(request(r#"{"id":"s1","kind":"step","in":"a1","verb":"run","title":"Ran","what":"cargo test","state":"done","wrote":2300}"#));
        // It thinks now: what it did last says more, also after a thought.
        assert_eq!(does(&mut t, "a1"), Some(("Ran cargo test".into(), 2300.)));
        t.put(request(r#"{"id":"h1","kind":"thought","in":"a1","text":"","open":true,"wrote":2400}"#));
        assert_eq!(does(&mut t, "a1"), Some(("Ran cargo test".into(), 2400.)));
        t.put(request(r#"{"id":"h1","kind":"thought","in":"a1","text":"**Why it fails**","open":true,"wrote":2400}"#));
        assert_eq!(does(&mut t, "a1"), Some(("Why it fails".into(), 2400.)));
        // Told again by its driver, it says so still; ended, no more.
        t.put(agent("doing"));
        assert_eq!(does(&mut t, "a1"), Some(("Why it fails".into(), 2400.)));
        t.put(agent("done"));
        assert_eq!(does(&mut t, "a1"), None);
    }

    #[test]
    fn a_sub_agent_that_ended_says_in_one_line_what_came_of_it() {
        let mut t = talk("subagents-came");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        let mut came = |more: &str| {
            t.put(request(&format!(r#"{{"id":"a1","kind":"step","verb":"agent","title":"Asked a sub-agent","what":"Look",{more}}}"#)));
            t.item("a1").and_then(|item| item.str(CAME).map(str::to_owned))
        };
        assert_eq!(came(r#""state":"done""#), None);
        assert_eq!(came(r###""state":"done","out":"## Two of them fail. The rest is well.""###).as_deref(), Some("Two of them fail."));
        assert_eq!(came(r#""state":"failed","why":"You've hit your weekly limit · resets 9pm","out":"Now the"}"#.trim_end_matches('}')).as_deref(), Some("You've hit your weekly limit · resets 9pm"));
        assert_eq!(came(r#""state":"stopped","out":"Now the""#), None);
        t.put(request(r#"{"id":"x1","kind":"text","in":"a1","text":"It is done."}"#));
        t.put(request(r#"{"id":"a1","kind":"step","verb":"agent","title":"Asked a sub-agent","what":"Look","state":"done"}"#));
        assert_eq!(t.item("a1").unwrap().str(CAME), Some("It is done."));
    }

    #[test]
    fn a_sub_agent_whose_steps_are_told_nowhere_says_what_its_driver_knows() {
        let mut t = talk("subagents-said");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        t.put(request(r#"{"id":"a1","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Look","state":"doing"}"#));
        let mut said = |own: &[&str], last: f64| {
            t.is_inside("a1", own.iter().map(|step| request(step)).collect(), last);
            does(&mut t, "a1")
        };
        let run = r#"{"id":"x","kind":"step","verb":"run","title":"Running","what":"make","state":"doing","began":3000}"#;
        assert_eq!(said(&[run], 3000.), Some(("Running make".into(), 3000.)));
        let ran = r#"{"id":"x","kind":"step","verb":"run","title":"Ran","what":"make","state":"done","began":3000}"#;
        assert_eq!(said(&[r#"{"id":"y","kind":"text"}"#, ran], 4000.), Some(("Ran make".into(), 4000.)));
        // It has done nothing yet.
        assert_eq!(said(&[r#"{"id":"z","kind":"text"}"#], 5000.), Some(("Thinking".into(), 5000.)));
        // Nobody looks any more.
        assert_eq!(said(&[], 0.), None);
    }
}
