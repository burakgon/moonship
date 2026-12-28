//! What a session of an ACP agent says and does, as items of a chat: the
//! words and the thought that stream, and its steps. The conversation has a
//! voice, and so has each sub-agent the agent tells of.

use super::super::{Event, dialect, short};
use super::took::Took;
use super::{command_of, diff, folder_of};
use crate::chat::js::J;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Default)]
pub struct Voice {
    /// The words that stream now, and the thought: id and what came.
    text: Option<(String, String)>,
    thought: Option<(String, String)>,
    /// Its steps, by the ids the agent gave its calls, and how long they take.
    steps: HashMap<String, J>,
    took: Took,
    /// The step of the sub-agent whose voice it is, if it is one's.
    inside: Option<String>,
    /// It said something.
    pub said: bool,
}

impl Voice {
    /// The voice of the sub-agent that step `step` is.
    pub fn inside(step: &str) -> Voice {
        Voice { inside: Some(step.to_owned()), ..Voice::default() }
    }

    fn set(&self, mut item: J) -> Event {
        if let Some(inside) = &self.inside {
            item.set("in", inside.as_str());
        }
        Event::Set(item)
    }

    /// Takes in what `agent`, by its program, tells of its words, a thought
    /// or a step: what changes in the chat, whose folder is `folder`. There
    /// is no `now` where a conversation is told all over again. `made` gives
    /// an id no other item has.
    pub fn takes(&mut self, update: &J, agent: &str, folder: &str, now: Option<Instant>, made: &mut dyn FnMut(&str) -> String) -> Vec<Event> {
        match update.str("sessionUpdate") {
            Some(kind @ ("agent_message_chunk" | "agent_thought_chunk")) => self.streams(kind == "agent_thought_chunk", update, made),
            Some("tool_call" | "tool_call_update") => self.steps(update, agent, folder, now, made),
            _ => Vec::new(),
        }
    }

    fn streams(&mut self, thought: bool, update: &J, made: &mut dyn FnMut(&str) -> String) -> Vec<Event> {
        let text = update.get("content").and_then(|c| c.str("text")).unwrap_or_default().to_owned();
        // Kimi sends an empty thought beside each answer
        // (kimi-dialect.ts): nothing to show.
        if text.is_empty() {
            return Vec::new();
        }
        let mut events = Vec::new();
        self.said |= !thought;
        if if thought { self.thought.is_none() } else { self.text.is_none() } {
            let id = made(if thought { "th" } else { "tx" });
            events.push(self.set(J::obj().with("id", id.as_str()).with("kind", if thought { "thought" } else { "text" }).with("text", "").with("open", true)));
            *if thought { &mut self.thought } else { &mut self.text } = Some((id, String::new()));
        }
        if let Some((id, all)) = if thought { &mut self.thought } else { &mut self.text } {
            all.push_str(&text);
            events.push(Event::Grow { id: id.clone(), field: "text", text });
        }
        events
    }

    fn steps(&mut self, update: &J, agent: &str, folder: &str, now: Option<Instant>, made: &mut dyn FnMut(&str) -> String) -> Vec<Event> {
        let mut events = self.close();
        let id = update.str("toolCallId").unwrap_or_default().to_owned();
        if id.is_empty() {
            return events;
        }
        let mut step = self.steps.get(&id).cloned().unwrap_or_else(|| {
            // Two sessions may give two calls the same id, and the chat has
            // no item by a long one, as a tool with a long name gets.
            let own = if self.inside.is_some() || id.len() > 64 || id.contains(['"', '\\']) { made("st") } else { id.clone() };
            J::obj().with("id", own).with("kind", "step").with("state", "doing")
        });
        if let Some(title) = update.str("title") {
            step.set("what", title);
        }
        if let Some(kind) = update.str("kind") {
            step.set("tool", kind);
        }
        if let Some((tool, _)) = dialect::servers_tool(agent, update) {
            step.set("what", tool);
            step.set("tool", "server");
        }
        let kind = step.str("tool").unwrap_or_default().to_owned();
        let (verb, doing, done) = match kind.as_str() {
            "read" => ("read", "Reading", "Read"),
            "edit" | "delete" | "move" => ("edit", "Editing", "Edited"),
            "search" => ("search", "Searching", "Searched"),
            "execute" => ("run", "Running", "Ran"),
            "fetch" => ("fetch", "Fetching", "Fetched"),
            "think" => ("tool", "Thinking", "Thought"),
            "server" => ("tool", "Calling", "Called"),
            _ => ("tool", "Using", "Used"),
        };
        step.set("verb", verb);
        let command = match dialect::command(agent, update) {
            Some(own) => own,
            None => update.get("rawInput").and_then(command_of).map(str::to_owned),
        };
        if let Some(command) = command {
            if let Some(short) = short(&command, folder) {
                step.set("short", short);
            }
            step.set("what", command);
        }
        // Where it runs, where the agent says: else in the folder of whoever
        // runs it, as a call that names none does.
        if verb == "run"
            && let Some(input) = update.get("rawInput").filter(|input| !input.members().is_empty())
        {
            step.set(crate::chat::ran::HERE, folder_of(input));
        }
        // How a search says what it found is read from its output, where the
        // agent says what it looks for.
        if verb == "search"
            && let Some(input) = update.get("rawInput")
        {
            let seeks = match (command_of(input), input.str("pattern")) {
                (Some(line), _) => Some(J::obj().with("line", line)),
                (None, Some(pattern)) => Some(J::obj().with("pattern", pattern).with("in", input.str("path").unwrap_or_default())),
                _ => None,
            };
            if let Some(seeks) = seeks {
                step.set(crate::chat::found::SEEKS, seeks);
            }
        }
        if verb == "tool"
            && let Some(input) = update.get("rawInput")
        {
            crate::chat::given::takes(&mut step, input);
        }
        // What it writes down for itself, to do, runs nothing.
        if verb == "tool" && update.get("rawInput").is_some_and(|input| matches!(input.get("todos"), Some(J::Arr(_)))) {
            step.set(crate::chat::ran::TAME, true);
        }
        let mut out = String::new();
        for part in update.arr("content") {
            match part.str("type") {
                Some("diff") => {
                    let (path, diff) = diff(part, folder);
                    let (add, del) = crate::chat::diff::counts(&diff);
                    step.set("add", add);
                    step.set("del", del);
                    step.set("diff", diff);
                    step.set("what", path);
                }
                Some("content") => out += part.get("content").and_then(|c| c.str("text")).unwrap_or_default(),
                _ => {}
            }
        }
        // The output and exit as the agent gives them apart; its words only
        // repeat them.
        if let Some(shell) = dialect::shell(agent, update) {
            out = shell.out;
            if let Some(exit) = shell.exit {
                step.set("exit", exit as f64);
            }
        }
        if !out.is_empty() {
            super::super::printed(&mut step, &out, crate::chat::talk::OUT_KEPT, 0.0);
        }
        crate::chat::pictures::give(&mut step, update.get("content"), None);
        let from = step.remove(crate::chat::pictures::FROM);
        match update.str("status") {
            Some("completed") if dialect::failed_within(agent, update) => step.set("state", "failed"),
            Some("completed") => step.set("state", "done"),
            Some("failed") => step.set("state", "failed"),
            _ => {}
        }
        step.set("title", if step.str("state") == Some("doing") { doing } else { done });
        if let Some(ms) = now.and_then(|now| self.took.told(&id, update.str("status"), now)) {
            step.set("ms", ms);
        }
        self.steps.insert(id, step.clone());
        let mut shown = step;
        shown.remove("tool");
        if let Some(from) = from {
            shown.set(crate::chat::pictures::FROM, from);
        }
        events.push(self.set(shown));
        events
    }

    /// What streamed is whole: a step comes between, or it ends.
    pub fn close(&mut self) -> Vec<Event> {
        let open = [("text", self.text.take()), ("thought", self.thought.take())];
        open.into_iter().filter_map(|(kind, open)| open.map(|(id, all)| (kind, id, all))).map(|(kind, id, all)| self.set(J::obj().with("id", id).with("kind", kind).with("text", all))).collect()
    }

    /// Whether a step of it is under way.
    pub fn doing(&self) -> bool {
        self.steps.values().any(|step| step.str("state") == Some("doing"))
    }

    /// It is over: what streamed is whole, and the steps under way were
    /// stopped. The agent may still tell of these how they ended.
    pub fn over(&mut self) -> Vec<Event> {
        let mut events = self.close();
        self.steps.retain(|_, step| step.str("state") == Some("doing"));
        for step in self.steps.values_mut() {
            step.set("state", "stopped");
        }
        for step in self.steps.values() {
            let mut shown = step.clone();
            shown.remove("tool");
            events.push(self.set(shown));
        }
        events
    }

    /// The step in the chat of the agent's call `call`.
    pub fn step(&self, call: &str) -> Option<&str> {
        self.steps.get(call)?.str("id")
    }

    /// A person allowed the step `step` of the chat: it runs from now on.
    pub fn allowed(&mut self, step: &str, now: Instant) {
        if let Some((call, _)) = self.steps.iter().find(|(_, own)| own.str("id") == Some(step)) {
            self.took.allowed(call, now);
        }
    }

    /// Lets go of its steps: the turn they are in is over.
    pub fn forget(&mut self) {
        self.steps.clear();
        self.took.forget();
    }
}
