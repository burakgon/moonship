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
/// Where nothing says what it is about.
const THINKS: &str = "Thinking";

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
    /// What was told last.
    does: Option<Told>,
    /// Since when the conversation is compacted.
    compacts: Option<f64>,
}

/// What is done as it is told: by what it is known from what is done next,
/// since when, and the member itself.
pub(super) type Told = (String, Option<f64>, J);

/// Something that is done: by what it is known from what is done next, in
/// words, the step or thought it is, or how many sub-agents are waited for,
/// and since when.
pub(super) struct Does {
    key: String,
    text: String,
    item: Option<String>,
    agents: usize,
    since: f64,
    /// When it is tried again.
    until: Option<f64>,
    /// The servers and hooks that a start waits for.
    starts: Option<J>,
}

impl Does {
    fn new(key: &str, text: impl Into<String>, since: f64) -> Option<Does> {
        Some(Does { key: key.to_owned(), text: text.into(), item: None, agents: 0, since, until: None, starts: None })
    }

    /// It waits for sub-agents that began at these times.
    fn waits(key: &str, began: &[f64]) -> Option<Does> {
        let words = format!("Waiting for {} agent{}", began.len(), if began.len() == 1 { "" } else { "s" });
        let since = began.iter().copied().fold(f64::MAX, f64::min);
        Does::new(key, words, since).filter(|_| !began.is_empty()).map(|does| Does { agents: began.len(), ..does })
    }

    /// With no more than the ends of long paths: a sub-agent may work in a
    /// folder far from the chat's.
    pub(super) fn briefly(mut self) -> Does {
        let brief = |word: &str| match word.rmatch_indices('/').nth(1) {
            Some((at, _)) if at > 1 && word.starts_with(['/', '~']) => format!("…{}", &word[at..]),
            _ => word.to_owned(),
        };
        self.text = self.text.split(' ').map(brief).collect::<Vec<_>>().join(" ");
        self
    }

    /// Of a sub-agent whose thoughts say nothing, what it `did` last: tools
    /// take no time, so it thinks nearly always, and its steps are seen
    /// nowhere else.
    pub(super) fn having(mut self, did: Option<&J>) -> Does {
        if let Some(did) = did.filter(|_| self.text == THINKS) {
            self.text = step_words(did);
        }
        self
    }

    /// As it is told after what was told `before`: its time stays for as long
    /// as the same goes on. A Helper's record tells no times.
    pub(super) fn tell(self, before: Option<&Told>, times: bool) -> Told {
        let since = match before {
            Some((key, since, _)) if *key == self.key => *since,
            _ => (times && self.since > 0.).then(|| self.since.round()),
        };
        let mut told = J::obj().with("text", self.text.chars().take(LONG).collect::<String>());
        if let Some(since) = since {
            told.set("since", since);
        }
        if let Some(item) = self.item {
            told.set("item", item);
        }
        if self.agents > 0 {
            told.set("agents", self.agents as u64);
        }
        if let Some(until) = self.until {
            told.set("until", until.round());
        }
        if let Some(starts) = self.starts {
            told.set("starts", starts);
        }
        (self.key, since, told)
    }
}

impl Now {
    /// The next item that is put was written at `when`, if that is known.
    pub fn wrote(&mut self, when: Option<J>) {
        self.wrote = when.and_then(|when| when.as_num());
    }

    /// An item as it is put, and when that was.
    pub fn note(&mut self, item: &J) -> f64 {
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
            _ => return when,
        }
        if item.get("in").is_none() && !item.flag("background") {
            self.last = self.last.max(when);
        }
        when
    }

    /// The steps at work.
    pub fn at_work(&self) -> impl Iterator<Item = &str> {
        self.began.keys().map(String::as_str)
    }

    /// As it is told.
    pub fn told(&self) -> Option<&J> {
        self.does.as_ref().map(|(.., told)| told)
    }

    /// Since when the conversation is compacted, while it is.
    pub fn compacts(&self) -> Option<f64> {
        self.compacts
    }
}

/// What a thought is about, in a line: the newest heading in it, as Codex
/// writes one over each part, else its first sentence once that is whole.
fn about(thought: &str) -> Option<String> {
    let heads = |line: &str| line.starts_with('#') || line.len() > 4 && line.starts_with("**") && line.ends_with("**");
    let bare = |words: &str| words.trim_start_matches('#').replace("**", "").replace('`', "").trim().to_owned();
    let heading = thought.lines().rev().map(str::trim).find(|line| heads(line));
    let first = || {
        let line = thought.trim_start();
        let end = line.char_indices().find(|&(at, c)| c == '\n' || matches!(c, '.' | '?' | '!') && line[at + 1..].starts_with([' ', '\n']))?;
        Some(&line[..end.0 + usize::from(end.1 != '\n')])
    };
    heading.or_else(first).map(bare).filter(|words| !words.is_empty())
}

impl Talk {
    /// The steps at work that began before the entry at `start`, without
    /// those inside a sub-agent's.
    pub(super) fn at_work_before(&self, start: usize) -> Vec<usize> {
        let before = self.now.began.keys().filter_map(|id| self.ids.get(id).copied()).filter(|&index| index < start);
        before.filter(|&index| self.item(&self.entries[index].id).is_some_and(|item| item.get("in").is_none())).collect()
    }

    /// Looks anew at what is done now, before the state is told.
    pub(super) fn look_now(&mut self) {
        self.now.does = self.does().map(|does| does.tell(self.now.does.as_ref(), !self.helper));
        let since = self.now.compacts.unwrap_or_else(|| js::now_ms().round());
        self.now.compacts = (self.phase() == "compacting").then_some(since);
    }

    /// What is done now; nothing where a card says what is asked, while the
    /// conversation is compacted, which has a line of its own, and at rest.
    fn does(&self) -> Option<Does> {
        let turn = self.running.as_deref();
        let began = || turn.and_then(|turn| self.memory(turn)).and_then(|turn| turn.num("began")).unwrap_or_default();
        match self.phase() {
            "stopping" if self.stuck => {
                let name = self.head.str("name").unwrap_or("The agent");
                let then = match self.told.flag("follows") {
                    true if self.told.arr("can").iter().any(|can| can.as_str() == Some(super::HARD)) => "Stop again ends it, and what it runs in the background. Then it opens again.",
                    true => "Stop again presses Esc once more.",
                    false => "Stop again ends it, and what it runs in the background.",
                };
                Does::new("stuck", format!("{name} has not stopped yet. {then}"), js::now_ms())
            }
            "stopping" => Does::new("stopping", "Stopping…", js::now_ms()),
            "starting" | "working" if turn.is_some() && matches!(self.told.get("starts"), Some(J::Obj(_))) => self.starts_with(began()),
            "starting" if turn.is_some() && self.told.get("setup").is_none() => Does::new("starting", format!("Starting {}", self.head.str("name").unwrap_or("the agent")), began()),
            "working" => match (self.told.str("doing"), turn) {
                (Some(doing), _) => Does::new(doing, doing, js::now_ms()).map(|does| Does { until: self.told.num("until"), ..does }),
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

    /// It starts, and what it waits for since a while.
    fn starts_with(&self, began: f64) -> Option<Does> {
        let starts = self.told.get("starts")?;
        let names = |of: &str| {
            let all: Vec<&str> = starts.arr(of).iter().filter_map(J::as_str).collect();
            let more = all.len().saturating_sub(4);
            (!all.is_empty()).then(|| if more > 0 { format!("{} and {more} more", all[..4].join(", ")) } else { crate::chat::several::named(all) })
        };
        let name = self.head.str("name").unwrap_or("the agent");
        let text = match (names("servers"), names("hooks")) {
            (Some(servers), _) => format!("Starting {name} with the MCP servers {servers}"),
            (None, Some(hooks)) => format!("Starting {name}: a hook runs, {hooks}"),
            (None, None) => return None,
        };
        Does::new("starts", text, began).map(|does| Does { starts: Some(starts.clone()), ..does })
    }

    /// The same of turn `turn`, which began at `began`: its newest step under
    /// way, else what came last in it. What goes on in the background is not
    /// what the agent itself does, nor what a sub-agent does its own.
    fn does_in(&self, turn: &str, began: f64) -> Option<Does> {
        let own = self.entries.iter().rev().take_while(|entry| entry.id != turn);
        let own = own.filter(|entry| entry.turn.as_deref() == Some(turn)).filter_map(|entry| entry.item.as_ref());
        let own: Vec<&J> = own.filter(|item| matches!(item.str("kind"), Some("step" | "text" | "thought")) && item.get("in").is_none()).collect();
        self.does_by(&own, self.now.last, self.now.answered).or_else(|| {
            let agent = if self.head.str("agent") == Some("claude") { Some("Claude") } else { self.head.str("name").filter(|name| !name.is_empty()) };
            Does::new(turn, format!("Waiting for {}", agent.unwrap_or("the agent")), began)
        })
    }

    /// What one agent does by its `own` steps, thoughts and words, the newest
    /// first, of which the last began or ended at `last`; none where it has
    /// none. A step waited for a card until that was `answered`.
    pub(super) fn does_by(&self, own: &[&J], last: f64, answered: f64) -> Option<Does> {
        let began = |item: &J| self.now.began.get(item.str("id").unwrap_or_default()).copied().or_else(|| item.num("began"));
        let since = |item: &J| began(item).unwrap_or(last).max(answered);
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
        let newest = own.first()?;
        let id = newest.str("id").unwrap_or_default();
        match newest.str("kind") {
            Some("text") if newest.flag("open") => Does::new(id, "Writing", last),
            Some("thought") if newest.flag("open") => {
                let words = about(newest.str("text").unwrap_or_default()).unwrap_or_else(|| THINKS.to_owned());
                Does::new(id, words, last).map(|does| Does { item: Some(id.to_owned()), ..does })
            }
            // It thinks on after what it did last.
            _ => Does::new(&format!("after {id}"), THINKS, last),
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
        // What it is about is said once that is known; the time stays.
        for (thought, text) in [("I look at", "Thinking"), ("I look at `a.rs`. Then", "I look at a.rs."), ("**Reading a**\\n\\nHm.\\n\\n**Mending**\\n\\nSo\\n**Tes", "Mending"), ("## Plan\\nOne", "Plan"), ("a.rs is 3.5 long", "Thinking")] {
            t.put(request(&format!(r#"{{"id":"h1","kind":"thought","text":"{thought}","open":true,"wrote":2100}}"#)));
            assert_eq!(now(&mut t), is(text, 2000., "h1"), "{thought}");
        }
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
        t.told = J::obj().with("doing", "Retrying (3 of 10)").with("until", 9100.4);
        assert_eq!(now(&mut t).0, "Retrying (3 of 10)");
        assert_eq!(t.state().get("now").and_then(|now| now.num("until")), Some(9100.));
        t.told = J::obj().with("phase", "compacting");
        assert_eq!(now(&mut t).0, "");
        assert!(t.state().num("compacting").is_some_and(|since| since > 9000.));
        t.told = J::obj();
        assert_eq!(now(&mut t).0, "Run the tests");
        assert!(t.state().get("compacting").is_none());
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

    /// A press more is said for what it does: one of a chat's own is ended, one
    /// in a Terminal gets its key again, or is ended and comes back.
    #[test]
    fn a_stop_that_was_not_heard_says_what_the_next_one_does() {
        let mut t = talk("now-stuck");
        t.head = J::obj().with("agent", "claude").with("name", "Claude Code");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        (t.stopping, t.stuck) = (Some(super::super::Instant::now()), true);
        for (told, then) in [
            (r#"{"can":["stop"]}"#, "Stop again ends it, and what it runs in the background."),
            (r#"{"follows":true,"can":["stop"]}"#, "Stop again presses Esc once more."),
            (r#"{"follows":true,"can":["stop","hard"]}"#, "Stop again ends it, and what it runs in the background. Then it opens again."),
        ] {
            t.told = request(told);
            assert_eq!(now(&mut t).0, format!("Claude Code has not stopped yet. {then}"));
        }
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
        t.take_out_of_it(&["a1".to_owned()], false);
        assert_eq!(now(&mut t).0, "");
    }
}
