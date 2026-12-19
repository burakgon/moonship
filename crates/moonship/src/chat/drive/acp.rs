//! Agents over the Agent Client Protocol (ACP): JSON-RPC 2.0, one object a
//! line, both ways (t3.md 2.3, orca.md 2.3). Antigravity (`agy acp`) speaks
//! it. One process, one session.
//!
//! ACP gives a message no id of the client's: a message is `sent` once the
//! agent tells anything of the turn its prompt began, and the answer to
//! `session/prompt` ends the turn. Option ids of permission requests go
//! back unchanged, and every request can be declined, also on a stop.
//!
//! OpenCode's place here was taken out until real turns have run through it;
//! see the commit that removed it.

use super::process::Process;
use super::{Driver, Event, Message};
use crate::chat::js::J;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const BOOT: Duration = Duration::from_secs(90);

#[derive(Debug)]
pub struct Acp {
    /// Whether the agent may start in its folder, and the card that asks:
    /// Antigravity asks in its own program, never in ACP.
    gate: super::Gate,
    agent: String,
    chat: String,
    folder: String,
    session: String,
    model: Option<String>,
    mode: Option<String>,
    process: Option<Process>,
    next: u64,
    pending: HashMap<u64, &'static str>,
    ready: bool,
    booted: Option<Instant>,
    held: Vec<J>,
    events: Vec<Event>,
    /// The prompt that runs: its request, and the message it carries.
    prompt: Option<(u64, String, bool)>,
    stopping: bool,
    /// The words that stream now, and the thought: id and what came.
    text: Option<(String, String)>,
    thought: Option<(String, String)>,
    parts: u64,
    steps: HashMap<String, J>,
    asks: HashMap<String, (J, J)>,
    models: J,
    modes: J,
    /// The mode the agent itself said it is in, and the change asked of it
    /// that it has not answered yet.
    said_mode: Option<String>,
    mode_asked: Option<(u64, String)>,
    resume: bool,
    notes: u64,
}

impl Acp {
    pub fn new(agent: &str, chat: &str, folder: &str, session: &str, model: Option<String>, mode: Option<String>) -> Acp {
        Acp {
            gate: super::Gate::new(crate::chat::trust::Agent::Antigravity, Self::name(agent), folder, None),
            agent: agent.to_owned(),
            chat: chat.to_owned(),
            folder: folder.to_owned(),
            session: session.to_owned(),
            model,
            mode,
            process: None,
            next: 0,
            pending: HashMap::new(),
            ready: false,
            booted: None,
            held: Vec::new(),
            events: Vec::new(),
            prompt: None,
            stopping: false,
            text: None,
            thought: None,
            parts: 0,
            steps: HashMap::new(),
            asks: HashMap::new(),
            models: J::Null,
            modes: J::Null,
            said_mode: None,
            mode_asked: None,
            resume: false,
            notes: 0,
        }
    }

    pub fn name(agent: &str) -> &'static str {
        match agent {
            "antigravity" => "Antigravity",
            _ => "Agent",
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.process.is_some() {
            return Ok(());
        }
        // Not in a folder the person has not trusted: it asks first.
        if !self.gate.open() {
            if let Some(card) = self.gate.ask() {
                self.events.push(Event::Set(card));
            }
            if !self.gate.open() {
                return Ok(());
            }
        }
        let (program, args): (&str, &[&str]) = match self.agent.as_str() {
            "antigravity" => ("agy", &["acp"]),
            other => return Err(format!("{other} speaks no ACP that Moonship knows.")),
        };
        let own = crate::agents::OFFERED.into_iter().find(|agent| agent.name() == program).and_then(|agent| crate::profiles::told(agent).program);
        let path = own.or_else(|| crate::agents::Paths::default().find(program)).ok_or_else(|| format!("{} is not installed on this computer.", Self::name(&self.agent)))?;
        let mut command = crate::agents::command(&path);
        command.args(args).current_dir(&self.folder).env("PWD", &self.folder);
        // The updater could replace agy while it runs (orca.md 1.3).
        command.env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
        self.process = Some(Process::start(command, &self.chat).map_err(|e| format!("{} did not start ({e}).", Self::name(&self.agent)))?);
        self.ready = false;
        self.booted = Some(Instant::now());
        self.events.push(Event::State(J::obj().with("phase", "starting")));
        let capabilities = J::obj().with("fs", J::obj().with("readTextFile", false).with("writeTextFile", false)).with("terminal", false);
        let info = J::obj().with("name", "moonship").with("version", env!("CARGO_PKG_VERSION"));
        self.call("initialize", J::obj().with("protocolVersion", 1u64).with("clientCapabilities", capabilities).with("clientInfo", info), "initialize", true);
        Ok(())
    }

    fn call(&mut self, method: &str, params: J, what: &'static str, now: bool) -> u64 {
        self.next += 1;
        self.pending.insert(self.next, what);
        let line = J::obj().with("jsonrpc", "2.0").with("id", self.next).with("method", method).with("params", params);
        if now || self.ready {
            if let Some(p) = self.process.as_mut() {
                p.say(&line.text());
            }
        } else {
            self.held.push(line);
        }
        self.next
    }

    fn notify(&mut self, method: &str, params: J) {
        let line = J::obj().with("jsonrpc", "2.0").with("method", method).with("params", params);
        if let Some(p) = self.process.as_mut() {
            p.say(&line.text());
        }
    }

    fn reply(&mut self, id: &J, result: J) {
        let line = J::obj().with("jsonrpc", "2.0").with("id", id.clone()).with("result", result);
        if let Some(p) = self.process.as_mut() {
            p.say(&line.text());
        }
    }

    fn note(&mut self, tone: &str, text: &str) {
        self.notes += 1;
        let id = format!("note-{}-{}", self.notes, &crate::chat::journal_id()[..8]);
        self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", tone).with("text", text)));
    }

    fn options(&self) -> J {
        let mut options = Vec::new();
        let models = self.models.arr("availableModels");
        if !models.is_empty() {
            let value = self.model.clone().or_else(|| self.models.str("currentModelId").map(str::to_owned)).unwrap_or_default();
            let shown = models.iter().find(|m| m.str("modelId") == Some(value.as_str())).and_then(|m| m.str("name")).unwrap_or(&value).to_owned();
            let choices: Vec<J> = models.iter().map(|m| J::obj().with("id", m.str("modelId").unwrap_or_default()).with("name", m.str("name").unwrap_or_default())).collect();
            options.push(J::obj().with("id", "model").with("name", "Model").with("value", value.as_str()).with("shown", shown).with("choices", J::Arr(choices)));
        }
        let modes = self.modes.arr("availableModes");
        if !modes.is_empty() {
            // Moonship's words, the agent's own in `about`.
            let word = |id: &str, name: &str| -> String {
                match id {
                    "default" => "Ask before edits".into(),
                    "accept-edits" | "acceptEdits" => "Edit without asking".into(),
                    "auto" => "Auto".into(),
                    "plan" => "Plan".into(),
                    "yolo" => "Full access".into(),
                    _ => name.to_owned(),
                }
            };
            let value = self.mode.clone().or_else(|| self.modes.str("currentModeId").map(str::to_owned)).unwrap_or_default();
            let shown = modes.iter().find(|m| m.str("id") == Some(value.as_str())).map(|m| word(&value, m.str("name").unwrap_or_default())).unwrap_or_else(|| value.clone());
            let choices: Vec<J> = modes
                .iter()
                .map(|m| {
                    let id = m.str("id").unwrap_or_default();
                    J::obj().with("id", id).with("name", word(id, m.str("name").unwrap_or_default())).with("about", m.str("name").unwrap_or_default())
                })
                .collect();
            let mut option = J::obj().with("id", "mode").with("name", "Mode").with("value", value.as_str()).with("shown", shown).with("choices", J::Arr(choices));
            // What the agent itself said, for one that must know it is so.
            if let Some(said) = &self.said_mode {
                option.set("said", said.as_str());
            }
            options.push(option);
        }
        J::Arr(options)
    }

    fn line(&mut self, line: &str) {
        let Some(message) = J::parse_agent(line) else {
            // A request that still cannot be read is answered, so that the
            // agent does not wait for it for ever.
            if line.contains("\"method\"")
                && let Some(id) = super::scanned(line, "id")
            {
                let error = J::obj().with("code", -32700.0).with("message", "Moonship could not read this request.");
                let mut answer = J::obj();
                answer.set("jsonrpc", "2.0");
                answer.set("id", id);
                answer.set("error", error);
                if let Some(p) = self.process.as_mut() {
                    p.say(&answer.text());
                }
            }
            return;
        };
        match (message.get("id"), message.str("method")) {
            (Some(id), Some(method)) => {
                let id = id.clone();
                self.asked(&id, method, message.get("params").cloned().unwrap_or_default());
            }
            (Some(J::Num(id)), None) => self.answered(*id as u64, &message),
            (None, Some("session/update")) => self.update(message.get("params").and_then(|p| p.get("update")).cloned().unwrap_or_default()),
            _ => {}
        }
    }

    fn answered(&mut self, id: u64, message: &J) {
        let what = self.pending.remove(&id).unwrap_or("");
        let result = message.get("result").cloned().unwrap_or_default();
        let error = message.get("error").and_then(|e| e.str("message")).map(str::to_owned);
        if what == "mode"
            && let Some((_, mode)) = self.mode_asked.take_if(|(asked, _)| *asked == id)
        {
            if error.is_none() {
                self.said_mode = Some(mode);
            }
            self.events.push(Event::State(J::obj().with("options", self.options())));
        }
        match what {
            "initialize" => {
                self.booted = None;
                let capabilities = result.get("agentCapabilities").cloned().unwrap_or_default();
                let can_resume = capabilities.get("sessionCapabilities").and_then(|c| c.get("resume")).is_some() || capabilities.flag("loadSession");
                let params = J::obj().with("cwd", self.folder.as_str()).with("mcpServers", J::Arr(Vec::new()));
                if !self.session.is_empty() && can_resume {
                    self.resume = true;
                    // Resume, not load, which replays the whole conversation.
                    let method = if capabilities.get("sessionCapabilities").and_then(|c| c.get("resume")).is_some() { "session/resume" } else { "session/load" };
                    self.call(method, params.with("sessionId", self.session.as_str()), "session", true);
                } else {
                    self.call("session/new", params, "session", true);
                }
            }
            "session" => {
                if let Some(error) = error {
                    self.note("bad", &format!("{} could not open this conversation: {error}", Self::name(&self.agent)));
                    return;
                }
                if let Some(session) = result.str("sessionId").filter(|s| *s != self.session) {
                    self.session = session.to_owned();
                    self.events.push(Event::Session(self.session.clone()));
                }
                if let Some(models) = result.get("models") {
                    self.models = models.clone();
                }
                if let Some(modes) = result.get("modes") {
                    self.modes = modes.clone();
                    self.said_mode = modes.str("currentModeId").map(str::to_owned);
                }
                self.ready = true;
                if let Some(model) = self.model.clone() {
                    self.call("session/set_model", J::obj().with("sessionId", self.session.as_str()).with("modelId", model), "model", true);
                }
                if let Some(mode) = self.mode.clone() {
                    let asked = self.call("session/set_mode", J::obj().with("sessionId", self.session.as_str()).with("modeId", mode.as_str()), "mode", true);
                    self.mode_asked = Some((asked, mode));
                }
                self.events.push(Event::State(J::obj().with("phase", J::Null).with("options", self.options()).with("can", J::Arr(["images", "queue", "stop"].map(J::from).to_vec()))));
                for line in std::mem::take(&mut self.held) {
                    let line = match line.get("params") {
                        Some(p) => line.clone().with("params", p.clone().with("sessionId", self.session.as_str())),
                        None => line,
                    };
                    if let Some(p) = self.process.as_mut() {
                        p.say(&line.text());
                    }
                }
            }
            "prompt" => {
                let how = match (result.str("stopReason"), &error) {
                    (_, Some(_)) => "failed",
                    (Some("end_turn"), _) => "done",
                    (Some("cancelled"), _) => "stopped",
                    _ if self.stopping => "stopped",
                    _ => "failed",
                };
                let answered = error.is_none();
                if let Some(error) = error {
                    self.note("bad", &error);
                } else if how == "failed" {
                    let reason = match result.str("stopReason") {
                        Some("max_tokens") => "It ran out of room for its answer.",
                        Some("max_turn_requests") => "It took as many steps as it may.",
                        Some("refusal") => "It refused.",
                        _ => "The turn failed.",
                    };
                    self.note("bad", reason);
                }
                // An answer to the prompt says it was read; an error, not.
                if answered {
                    self.heard();
                }
                self.end(how);
            }
            _ => {}
        }
    }

    /// The prompt's message is in: the agent tells of its turn.
    fn heard(&mut self) {
        if let Some((_, item, sent)) = self.prompt.as_mut()
            && !*sent
        {
            *sent = true;
            let item = item.clone();
            self.events.push(Event::Sent(item));
        }
    }

    fn update(&mut self, update: J) {
        // Only its words, thoughts and steps say it read the prompt; what it
        // tells of its commands, modes or usage may come before (rule 1).
        if matches!(update.str("sessionUpdate"), Some("agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update" | "plan")) {
            self.heard();
        }
        match update.str("sessionUpdate").unwrap_or_default() {
            kind @ ("agent_message_chunk" | "agent_thought_chunk") => {
                let text = update.get("content").and_then(|c| c.str("text")).unwrap_or_default().to_owned();
                let thought = kind == "agent_thought_chunk";
                if self.parts == 0 || (if thought { self.thought.is_none() } else { self.text.is_none() }) {
                    self.parts += 1;
                    let id = format!("{}-{}-{}", if thought { "th" } else { "tx" }, self.session.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>(), self.parts);
                    self.events.push(Event::Set(J::obj().with("id", id.as_str()).with("kind", if thought { "thought" } else { "text" }).with("text", "").with("open", true)));
                    let open = if thought { &mut self.thought } else { &mut self.text };
                    *open = Some((id, String::new()));
                }
                let open = if thought { &mut self.thought } else { &mut self.text };
                if let Some((id, all)) = open.as_mut()
                    && !text.is_empty()
                {
                    all.push_str(&text);
                    self.events.push(Event::Grow { id: id.clone(), field: "text", text });
                }
            }
            "tool_call" | "tool_call_update" => {
                self.close_words();
                let id = update.str("toolCallId").unwrap_or_default().to_owned();
                let mut step = self.steps.get(&id).cloned().unwrap_or_else(|| J::obj().with("id", id.as_str()).with("kind", "step").with("state", "doing"));
                if let Some(title) = update.str("title") {
                    step.set("what", title);
                }
                if let Some(kind) = update.str("kind") {
                    step.set("tool", kind);
                }
                let kind = step.str("tool").unwrap_or_default().to_owned();
                let (verb, doing, done) = match kind.as_str() {
                    "read" => ("read", "Reading", "Read"),
                    "edit" | "delete" | "move" => ("edit", "Editing", "Edited"),
                    "search" => ("search", "Searching", "Searched"),
                    "execute" => ("run", "Running", "Ran"),
                    "fetch" => ("fetch", "Fetching", "Fetched"),
                    _ => ("tool", "Using", "Used"),
                };
                step.set("verb", verb);
                if let Some(command) = update.get("rawInput").and_then(command_of) {
                    step.set("what", command);
                }
                let mut out = String::new();
                for part in update.arr("content") {
                    match part.str("type") {
                        Some("diff") => {
                            let (path, diff) = diff(part, &self.folder);
                            let counted = |mark: char| diff.lines().filter(|l| l.starts_with(mark) && !l.starts_with("+++") && !l.starts_with("---")).count();
                            step.set("add", counted('+'));
                            step.set("del", counted('-'));
                            step.set("diff", diff);
                            step.set("what", path);
                        }
                        Some("content") => out += part.get("content").and_then(|c| c.str("text")).unwrap_or_default(),
                        _ => {}
                    }
                }
                if !out.is_empty() {
                    step.set("out", out);
                }
                crate::chat::pictures::give(&mut step, update.get("content"), None);
                let from = step.remove(crate::chat::pictures::FROM);
                match update.str("status") {
                    Some("completed") => step.set("state", "done"),
                    Some("failed") => step.set("state", "failed"),
                    _ => {}
                }
                step.set("title", if step.str("state") == Some("doing") { doing } else { done });
                self.steps.insert(id, step.clone());
                let mut shown = step;
                shown.remove("tool");
                if let Some(from) = from {
                    shown.set(crate::chat::pictures::FROM, from);
                }
                self.events.push(Event::Set(shown));
            }
            "plan" => {
                let steps: Vec<J> = update
                    .arr("entries")
                    .iter()
                    .map(|e| {
                        let state = match e.str("status") {
                            Some("completed") => "done",
                            Some("in_progress") => "doing",
                            _ => "next",
                        };
                        J::obj().with("text", e.str("content").unwrap_or_default()).with("state", state)
                    })
                    .collect();
                self.events.push(Event::Set(J::obj().with("id", format!("plan-{}", self.session.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>())).with("kind", "plan").with("steps", J::Arr(steps))));
            }
            "current_mode_update" => {
                self.mode = update.str("currentModeId").map(str::to_owned);
                self.said_mode.clone_from(&self.mode);
                self.events.push(Event::State(J::obj().with("options", self.options())));
            }
            _ => {}
        }
    }

    /// What streamed is whole once a step comes between.
    fn close_words(&mut self) {
        for (kind, open) in [("text", self.text.take()), ("thought", self.thought.take())] {
            if let Some((id, all)) = open {
                self.events.push(Event::Set(J::obj().with("id", id).with("kind", kind).with("text", all)));
            }
        }
    }

    fn asked(&mut self, id: &J, method: &str, params: J) {
        if method != "session/request_permission" {
            let error = J::obj().with("code", -32601.0).with("message", format!("Moonship does not answer {method}"));
            if let Some(p) = self.process.as_mut() {
                p.say(&J::obj().with("jsonrpc", "2.0").with("id", id.clone()).with("error", error).text());
            }
            return;
        }
        self.heard();
        self.close_words();
        let call = params.get("toolCall").cloned().unwrap_or_default();
        let key = format!("ask-{}", match id { J::Num(n) => n.to_string(), J::Str(s) => s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect(), _ => "0".into() });
        let mut item = J::obj().with("id", key.as_str()).with("kind", "ask").with("state", "open").with("of", "allow");
        if let Some(step) = call.str("toolCallId") {
            item.set("step", step);
        }
        let input = call.get("rawInput").cloned().unwrap_or_default();
        // The command itself: ACP names it in rawInput, agy as its title.
        let whole = command_of(&input).map(str::to_owned);
        // agy names a command only in the title of the call, which it may
        // shorten: the card says that it is all there is.
        let titled = (call.str("kind") == Some("execute")).then(|| call.str("title").map(str::to_owned)).flatten();
        let command = whole.clone().or(titled);
        let title = match (&command, call.str("kind")) {
            (Some(_), _) => "Run this command?".to_owned(),
            (_, Some("edit")) => "Make this edit?".to_owned(),
            _ => format!("Allow {}?", call.str("title").unwrap_or("this")),
        };
        item.set("title", title);
        let diff = diff_of(&call, &self.folder);
        match command {
            Some(command) => item.set("code", command),
            None => {
                if let Some(what) = call.str("title") {
                    item.set("what", what);
                }
                // What it is given, whole: the change, else its input.
                match (&diff, &input) {
                    (Some(diff), _) => {
                        item.set("code", diff.as_str());
                        item.set("diff", diff.as_str());
                    }
                    (None, J::Obj(members)) if !members.is_empty() => item.set("code", input.pretty()),
                    _ => {}
                }
            }
        }
        if item.get("code").is_none() || (whole.is_none() && call.str("kind") == Some("execute")) {
            item.set("partial", super::PARTIAL);
        }
        if let Some(why) = input.str("toolSummary").or_else(|| input.str("description")) {
            item.set("why", why);
        }
        // The agent's own answers, in its words, their ids unchanged.
        let choices: Vec<J> = params
            .arr("options")
            .iter()
            .map(|o| {
                let mut c = J::obj().with("id", o.str("optionId").unwrap_or_default()).with("name", o.str("name").unwrap_or_default());
                match o.str("kind") {
                    Some("allow_once") => c.set("main", true),
                    Some("allow_always") => c.set("standing", true),
                    Some("reject_once" | "reject_always") => c.set("no", true),
                    _ => {}
                }
                c
            })
            .collect();
        item.set("choices", J::Arr(choices));
        self.asks.insert(key, (id.clone(), item.clone()));
        self.events.push(Event::Set(item));
    }

    fn end(&mut self, how: &'static str) {
        if self.prompt.take().is_none() {
            return;
        }
        if let Some(p) = self.process.as_mut() {
            p.turn(false);
        }
        self.stopping = false;
        self.close_words();
        self.steps.clear();
        for (_, (id, item)) in std::mem::take(&mut self.asks) {
            self.reply(&id, J::obj().with("outcome", J::obj().with("outcome", "cancelled")));
            self.events.push(Event::Set(item.with("state", "gone")));
        }
        self.events.push(Event::Ended(how));
    }

    fn lost(&mut self) {
        let Some(process) = self.process.take() else { return };
        self.ready = false;
        self.booted = None;
        self.held.clear();
        if let Some((_, item, sent)) = self.prompt.clone() {
            if !sent {
                self.events.push(Event::Unsure(item));
            }
            let mut words = format!("{} ended unexpectedly ({}).", Self::name(&self.agent), process.exit_words());
            let said = String::from_utf8_lossy(&process.said).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned();
            if !said.is_empty() {
                words = format!("{words} It said: {said}");
            }
            if !self.stopping {
                self.note("bad", &words);
            }
            let how = if self.stopping { "stopped" } else { "failed" };
            self.asks.clear();
            self.end(how);
        }
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
    }
}

/// The command a tool call runs, as agents name it in its input.
/// A diff of ACP's content, unified, its path in the folder where it is.
fn diff(part: &J, folder: &str) -> (String, String) {
    let path = part.str("path").unwrap_or_default();
    let path = path.strip_prefix(folder).map(|p| p.trim_start_matches('/')).unwrap_or(path).to_owned();
    let diff = crate::chat::diff::unified(&path, part.str("oldText"), part.str("newText").unwrap_or_default());
    (path, diff)
}

/// The change a call makes, from the diffs in its content.
fn diff_of(call: &J, folder: &str) -> Option<String> {
    let diffs: Vec<String> = call.arr("content").iter().filter(|c| c.str("type") == Some("diff")).map(|c| diff(c, folder).1).collect();
    (!diffs.is_empty()).then(|| diffs.concat())
}

fn command_of(input: &J) -> Option<&str> {
    input.str("command").or_else(|| input.str("CommandLine")).or_else(|| input.str("cmd"))
}

impl Driver for Acp {
    fn blocked(&self) -> bool {
        super::process::leaving() || !self.gate.open()
    }

    fn waiting(&mut self) {
        if let Some(card) = self.gate.ask() {
            self.events.push(Event::Set(card));
        }
    }

    fn fds(&self) -> Vec<std::os::fd::RawFd> {
        self.process.as_ref().map(Process::fds).unwrap_or_default()
    }

    fn ready(&mut self, fd: std::os::fd::RawFd) {
        let Some(process) = self.process.as_mut() else { return };
        for line in process.read(fd) {
            self.line(&line);
        }
        self.tick(Instant::now());
    }

    fn wake(&self) -> Option<Instant> {
        let closed = self.process.as_ref().and_then(Process::closed).map(|_| Instant::now() + Duration::from_millis(20));
        closed.into_iter().chain(self.booted.map(|at| at + BOOT)).min()
    }

    fn tick(&mut self, now: Instant) {
        if self.process.as_mut().is_some_and(Process::gone) {
            self.lost();
        } else if self.booted.is_some_and(|at| now >= at + BOOT) {
            if let Some(process) = self.process.as_mut() {
                process.end();
            }
            self.lost();
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn send(&mut self, message: &Message) -> Result<bool, String> {
        if message.steer {
            return Err("It reads messages between turns.".into());
        }
        self.start()?;
        let mut prompt = Vec::new();
        let mut text = message.text.to_owned();
        for file in message.files {
            let path = file.str("path").unwrap_or_default();
            let kind = file.str("type").unwrap_or_default();
            match std::fs::read(path) {
                Ok(bytes) if kind.starts_with("image/") => prompt.push(J::obj().with("type", "image").with("mimeType", kind).with("data", crate::resume::encoded(&bytes))),
                _ => text += &format!("\n\n[Attached file: {path}]"),
            }
        }
        prompt.push(J::obj().with("type", "text").with("text", text));
        let id = self.call("session/prompt", J::obj().with("sessionId", self.session.as_str()).with("prompt", J::Arr(prompt)), "prompt", false);
        self.prompt = Some((id, message.id.to_owned(), false));
        if let Some(p) = self.process.as_mut() {
            p.turn(true);
        }
        Ok(true)
    }

    /// An answer here has no words with it.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let key = ask.str("id").unwrap_or_default();
        if let Some(yes) = self.gate.answer(key, answer.str("choice").unwrap_or_default()) {
            if !yes {
                self.events.push(Event::Set(self.gate.refused()));
                self.events.push(Event::NotStarted);
            }
            return Ok(false);
        }
        let (id, _) = self.asks.remove(key).ok_or("It no longer waits for this.")?;
        let choice = answer.str("choice").unwrap_or_default();
        self.reply(&id, J::obj().with("outcome", J::obj().with("outcome", "selected").with("optionId", choice)));
        Ok(false)
    }

    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if self.prompt.is_none() {
            return Ok(());
        }
        self.stopping = true;
        if hard {
            if let Some(process) = self.process.as_mut() {
                process.end();
            }
            self.lost();
            return Ok(());
        }
        // A client must answer every request it left open with cancelled.
        for (_, (id, item)) in std::mem::take(&mut self.asks) {
            self.reply(&id, J::obj().with("outcome", J::obj().with("outcome", "cancelled")));
            self.events.push(Event::Set(item.with("state", "gone")));
        }
        self.notify("session/cancel", J::obj().with("sessionId", self.session.as_str()));
        Ok(())
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        let value = value.as_str().ok_or("Choose one of the choices.")?.to_owned();
        let live = self.ready;
        match id {
            "model" => {
                if live {
                    self.call("session/set_model", J::obj().with("sessionId", self.session.as_str()).with("modelId", value.as_str()), "model", true);
                }
                self.model = Some(value);
            }
            "mode" => {
                if live {
                    let asked = self.call("session/set_mode", J::obj().with("sessionId", self.session.as_str()).with("modeId", value.as_str()), "mode", true);
                    self.mode_asked = Some((asked, value.clone()));
                }
                self.mode = Some(value);
            }
            _ => return Err("It has no such option.".into()),
        }
        self.events.push(Event::State(J::obj().with("options", self.options())));
        Ok(())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("It does not do that here.".into())
    }

    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Err("It does not do that here yet.".into())
    }

    fn end(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.end();
        }
    }

    fn busy(&self) -> bool {
        self.prompt.is_some() || (self.process.is_some() && !self.ready)
    }

    fn rest(&mut self) -> bool {
        let Some(mut process) = self.process.take() else { return false };
        process.rest();
        self.ready = false;
        true
    }
}
