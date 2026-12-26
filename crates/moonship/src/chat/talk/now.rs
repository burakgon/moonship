//! What the agent does now, and since when (0.48): the one line a client
//! shows at the end of a chat while it works. The words come of what the chat
//! is told anyway, the times from the agent's own record where that has them.

use super::{J, Talk, js, step_words};
use std::collections::{HashMap, HashSet};

/// When the agent wrote an item down, where that is read back from its own
/// record: for this program alone.
pub const WROTE: &str = "wrote";

/// The most of its words that a line has.
const LONG: usize = 120;

#[derive(Debug, Default)]
pub(super) struct Now {
    /// When the item that is put now was written, where its driver knows.
    wrote: Option<f64>,
    /// When the main agent last began or ended something, and when a card was
    /// last answered.
    last: f64,
    answered: f64,
    /// Since when each step goes on, and which of them are sub-agents at work
    /// in the background.
    began: HashMap<String, f64>,
    agents: HashSet<String>,
    /// What was told last: by what it is known from what is done next, since
    /// when, and as it is told.
    does: Option<(String, Option<f64>, J)>,
}

/// Something that is done: by what it is known from what is done next, in
/// words, the step or thought it is, or how many sub-agents are waited for,
/// and since when.
struct Does {
    key: String,
    text: String,
    item: Option<String>,
    agents: usize,
    since: f64,
}

impl Does {
    fn new(key: &str, text: impl Into<String>, since: f64) -> Option<Does> {
        Some(Does { key: key.to_owned(), text: text.into(), item: None, agents: 0, since })
    }

    /// It waits for sub-agents that began at these times.
    fn waits(key: &str, began: &[f64]) -> Option<Does> {
        let words = format!("Waiting for {} agent{}", began.len(), if began.len() == 1 { "" } else { "s" });
        let since = began.iter().copied().fold(f64::MAX, f64::min);
        Does::new(key, words, since).filter(|_| !began.is_empty()).map(|does| Does { agents: began.len(), ..does })
    }
}

impl Now {
    /// The next item that is put was written at `when`, if that is known.
    pub fn wrote(&mut self, when: Option<J>) {
        self.wrote = when.and_then(|when| when.as_num());
    }

    /// An item as it is put.
    pub fn note(&mut self, item: &J) {
        let when = self.wrote.take().unwrap_or_else(js::now_ms);
        let id = item.str("id").unwrap_or_default();
        match item.str("kind") {
            Some("step") if item.str("state") == Some("doing") => {
                self.began.entry(id.to_owned()).or_insert_with(|| item.num("began").filter(|began| *began > 0.).unwrap_or(when));
                if item.str("verb") == Some("agent") && item.flag("background") && item.get("in").is_none() {
                    self.agents.insert(id.to_owned());
                }
            }
            Some("step") => {
                self.began.remove(id);
                self.agents.remove(id);
            }
            Some("ask") if item.str("state") != Some("open") => self.answered = self.answered.max(when),
            Some("text" | "thought") => {}
            _ => return,
        }
        if item.get("in").is_none() && !item.flag("background") {
            self.last = self.last.max(when);
        }
    }

    /// As it is told.
    pub fn told(&self) -> Option<&J> {
        self.does.as_ref().map(|(.., told)| told)
    }
}

impl Talk {
    /// Looks anew at what is done now, before the state is told. Its time
    /// stays for as long as the same goes on.
    pub(super) fn look_now(&mut self) {
        let Some(does) = self.does() else {
            self.now.does = None;
            return;
        };
        let since = match &self.now.does {
            Some((key, since, _)) if *key == does.key => *since,
            // A Helper's record tells no times.
            _ => (!self.helper && does.since > 0.).then(|| does.since.round()),
        };
        let mut told = J::obj().with("text", does.text.chars().take(LONG).collect::<String>());
        if let Some(since) = since {
            told.set("since", since);
        }
        if let Some(item) = does.item {
            told.set("item", item);
        }
        if does.agents > 0 {
            told.set("agents", does.agents as u64);
        }
        self.now.does = Some((does.key, since, told));
    }

    /// What is done now; nothing where a card says what is asked, while the
    /// conversation is compacted, which has a line of its own, and at rest.
    fn does(&self) -> Option<Does> {
        let turn = self.running.as_deref();
        let began = || turn.and_then(|turn| self.memory(turn)).and_then(|turn| turn.num("began")).unwrap_or_default();
        match self.phase() {
            "stopping" => Does::new("stopping", "Stopping…", js::now_ms()),
            "starting" if turn.is_some() && self.told.get("setup").is_none() => Does::new("starting", format!("Starting {}", self.head.str("name").unwrap_or("the agent")), began()),
            "working" => match (self.told.str("doing"), turn) {
                (Some(doing), _) => Does::new(doing, doing, js::now_ms()),
                (None, Some(turn)) => self.does_in(turn, began()),
                (None, None) => Does::new("working", "Working", js::now_ms()),
            },
            "quiet" => {
                let began = |id: &String| self.now.began.get(id).copied().filter(|_| self.ids.contains_key(id));
                Does::waits("agents", &self.now.agents.iter().filter_map(began).collect::<Vec<_>>())
            }
            _ => None,
        }
    }

    /// The same of turn `turn`, which began at `began`: its newest step under
    /// way, else what came last in it. What goes on in the background is not
    /// what the agent itself does, nor what a sub-agent does its own.
    fn does_in(&self, turn: &str, began: f64) -> Option<Does> {
        let own = self.entries.iter().rev().take_while(|entry| entry.id != turn);
        let own = own.filter(|entry| entry.turn.as_deref() == Some(turn)).filter_map(|entry| entry.item.as_ref());
        let own: Vec<&J> = own.filter(|item| matches!(item.str("kind"), Some("step" | "text" | "thought")) && item.get("in").is_none()).collect();
        let since = |item: &J| self.now.began.get(item.str("id").unwrap_or_default()).copied().unwrap_or(self.now.last).max(self.now.answered);
        let under_way: Vec<&J> = own.iter().copied().filter(|item| item.str("state") == Some("doing") && !item.flag("background")).collect();
        if let [newest, others @ ..] = under_way.as_slice() {
            let id = newest.str("id").unwrap_or_default();
            if !others.is_empty() && under_way.iter().all(|step| step.str("verb") == Some("agent")) {
                return Does::waits(id, &under_way.iter().map(|step| since(step)).collect::<Vec<_>>());
            }
            let words = newest.str("about").map_or_else(|| step_words(newest), str::to_owned);
            let text = if others.is_empty() { words } else { format!("{words} and {} more", others.len()) };
            return Does::new(id, text, since(newest)).map(|does| Does { item: Some(id.to_owned()), ..does });
        }
        let Some(last) = own.first() else {
            let agent = if self.head.str("agent") == Some("claude") { Some("Claude") } else { self.head.str("name").filter(|name| !name.is_empty()) };
            return Does::new(turn, format!("Waiting for {}", agent.unwrap_or("the agent")), began);
        };
        let id = last.str("id").unwrap_or_default();
        match last.str("kind") {
            Some("text") if last.flag("open") => Does::new(id, "Writing", self.now.last),
            Some("thought") if last.flag("open") => Does::new(id, "Thinking", self.now.last).map(|does| Does { item: Some(id.to_owned()), ..does }),
            // It thinks on after what it did last.
            _ => Does::new(&format!("after {id}"), "Thinking", self.now.last),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{request, talk};
    use super::*;

    /// What is told at the end of the chat: its words, since when, and the
    /// item it speaks of.
    fn now(talk: &mut Talk) -> (String, f64, String) {
        talk.publish_state();
        let now = talk.state().get("now").cloned().unwrap_or_default();
        (now.str("text").unwrap_or_default().to_owned(), now.num("since").unwrap_or_default(), now.str("item").unwrap_or_default().to_owned())
    }

    #[test]
    fn a_chat_says_what_its_agent_does_now_and_since_when() {
        let mut t = talk("now");
        t.head = J::obj().with("agent", "claude").with("name", "Claude Code");
        let is = |text: &str, since: f64, item: &str| (text.to_owned(), since, item.to_owned());
        assert_eq!(now(&mut t), is("", 0., ""));
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        assert_eq!(now(&mut t), is("Waiting for Claude", 1000., ""));
        t.put(request(r#"{"id":"h1","kind":"thought","text":"","open":true,"wrote":2000}"#));
        assert_eq!(now(&mut t), is("Thinking", 2000., "h1"));
        // Thinking goes on after the thought, but it is another.
        t.put(request(r#"{"id":"h1","kind":"thought","text":"Hm.","ms":400,"wrote":2400}"#));
        assert_eq!(now(&mut t), is("Thinking", 2400., ""));
        // By the agent's own words for a command; the newest of several.
        t.put(request(r#"{"id":"s1","kind":"step","verb":"run","title":"Running","what":"cargo test","about":"Run the tests","state":"doing","wrote":3000}"#));
        assert_eq!(now(&mut t), is("Run the tests", 3000., "s1"));
        t.put(request(r#"{"id":"s2","kind":"step","verb":"read","title":"Reading","what":"a.rs","state":"doing","wrote":3100}"#));
        assert_eq!(now(&mut t), is("Reading a.rs and 1 more", 3100., "s2"));
        // Told anew as it goes on, it began when it did; what a sub-agent
        // does is that one's.
        t.put(request(r#"{"id":"s1","kind":"step","verb":"run","title":"Running","what":"cargo test","about":"Run the tests","state":"doing","out":"ok","wrote":3500}"#));
        t.put(request(r#"{"id":"s3","kind":"step","verb":"read","title":"Reading","what":"b.rs","state":"doing","in":"s2","wrote":3600}"#));
        t.put(request(r#"{"id":"s2","kind":"step","verb":"read","title":"Read","what":"a.rs","state":"done","wrote":3700}"#));
        assert_eq!(now(&mut t), is("Run the tests", 3000., "s1"));
        // Nothing while a card asks; the time it waited for its answer is not
        // the command's.
        t.put(request(r#"{"id":"k1","kind":"ask","of":"allow","title":"Run this command?","state":"open","choices":[],"wrote":4000}"#));
        assert_eq!(now(&mut t), is("", 0., ""));
        t.put(request(r#"{"id":"k1","kind":"ask","of":"allow","title":"Run this command?","state":"answered","choices":[],"wrote":9000}"#));
        assert_eq!(now(&mut t), is("Run the tests", 9000., "s1"));
        t.told.set("doing", "Retrying (3 of 10)");
        assert_eq!(now(&mut t).0, "Retrying (3 of 10)");
        t.told.remove("doing");
        t.put(request(r#"{"id":"s1","kind":"step","verb":"run","title":"Ran","what":"cargo test","about":"Run the tests","state":"done","wrote":9500}"#));
        t.put(request(r#"{"id":"x1","kind":"text","text":"All","open":true,"wrote":9800}"#));
        assert_eq!(now(&mut t), is("Writing", 9800., ""));
        t.stopping = Some(super::super::Instant::now());
        assert_eq!(now(&mut t).0, "Stopping…");
        // Its lines are no longer than one has room for.
        t.stopping = None;
        t.put(request(&format!(r#"{{"id":"s4","kind":"step","verb":"run","title":"Running","what":"make","about":"{}","state":"doing"}}"#, "ş".repeat(300))));
        assert_eq!(now(&mut t).0.chars().count(), LONG);
    }

    #[test]
    fn a_chat_says_for_how_many_agents_it_waits_but_not_for_a_server_left_running() {
        let mut t = talk("now-agents");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        let agent = |id: &str, at: u32, more: &str| request(&format!(r#"{{"id":"{id}","kind":"step","turn":"t1","verb":"agent","title":"Asking a sub-agent","what":"Look","state":"doing","began":{at}{more}}}"#));
        for (id, at) in [("a1", 5000), ("a2", 4000)] {
            t.put(agent(id, at, ""));
        }
        assert_eq!(now(&mut t).0, "Waiting for 2 agents");
        for (id, at) in [("a1", 5000), ("a2", 4000)] {
            t.put(agent(id, at, r#","background":true"#));
        }
        t.put(request(r#"{"id":"s1","kind":"step","turn":"t1","verb":"run","title":"Running","what":"npm start","state":"doing","background":true,"began":3000}"#));
        // They go on past the turn, and it waits for them alone.
        assert_eq!(now(&mut t).0, "Thinking");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000,"end":"done","ms":9000}"#));
        assert_eq!(now(&mut t), ("Waiting for 2 agents".to_owned(), 4000., String::new()));
        assert_eq!(t.state().get("now").and_then(|now| now.num("agents")), Some(2.));
        t.put(request(r#"{"id":"a2","kind":"step","turn":"t1","verb":"agent","title":"Asked a sub-agent","what":"Look","state":"done"}"#));
        assert_eq!(now(&mut t).0, "Waiting for 1 agent");
        t.take_out_of_it(&["a1".to_owned()]);
        assert_eq!(now(&mut t).0, "");
    }
}
