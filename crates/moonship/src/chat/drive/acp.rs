//! Agents over the Agent Client Protocol (ACP): JSON-RPC 2.0, one object a
//! line, both ways (t3.md 2.3, orca.md 2.3). Every agent that speaks it is
//! one entry of Moonship's table (`agents::acp`): Antigravity (`agy acp`),
//! OpenCode (`opencode acp`), Gemini CLI and the others. One process, one
//! session; a profile's program, home, arguments and variables are its.
//!
//! ACP gives a message no id of the client's: a message is `sent` once the
//! agent tells anything of the turn its prompt began, and the answer to
//! `session/prompt` ends the turn. Option ids of permission requests go
//! back unchanged, and every request can be declined, also on a stop.
//!
//! What it can do comes from what it says: pictures where its prompt takes
//! them, a conversation taken up again where it can load or resume one
//! (and only then does its process rest), its model, mode and effort as it
//! offers them (`models`, `modes` or `configOptions`), its commands, its
//! title and the room its context has where it tells them.

use super::process::Process;
use super::{Driver, Event, Message, dialect};
use crate::agents::Agent;
use crate::chat::js::J;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const BOOT: Duration = Duration::from_secs(90);

#[derive(Debug)]
pub struct Acp {
    /// Whether the agent may start in its folder, and the card that asks:
    /// none of these asks over ACP.
    gate: super::Gate,
    who: Agent,
    chat: String,
    folder: String,
    session: String,
    model: Option<String>,
    mode: Option<String>,
    effort: Option<String>,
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
    /// Qwen's questions asked as a permission, by card: each its words and
    /// its choices' labels.
    asked_questions: HashMap<String, Vec<(String, Vec<String>)>>,
    models: J,
    modes: J,
    /// The mode the agent itself said it is in, and the change asked of it
    /// that it has not answered yet.
    said_mode: Option<String>,
    mode_asked: Option<(u64, String)>,
    /// Its options as ACP's newer `configOptions` tell them.
    config: Vec<J>,
    commands: Vec<J>,
    /// It can go on with a conversation it had: by `session/resume`, else
    /// by `session/load`, which tells it all over again.
    resume: Option<&'static str>,
    /// Its prompt takes pictures.
    images: bool,
    /// A conversation is being loaded: what it tells is the conversation so
    /// far, shown where the chat has none of it yet (`replay`).
    loading: bool,
    replay: bool,
    /// This run's own mark in the ids it makes: an id is never another's
    /// later, after a restart of the program either.
    nonce: String,
    runs: u64,
    prompts: u64,
    notes: u64,
}

impl Acp {
    pub fn new(agent: &str, chat: &str, folder: &str, session: &str, model: Option<String>, mode: Option<String>) -> Acp {
        let who = Self::agent(agent).unwrap_or(Agent::Antigravity);
        let trust = if who == Agent::Antigravity { crate::chat::trust::Agent::Antigravity } else { crate::chat::trust::Agent::Other };
        Acp {
            gate: super::Gate::new(trust, who.title(), folder, None),
            who,
            chat: chat.to_owned(),
            folder: folder.to_owned(),
            session: session.to_owned(),
            model,
            mode,
            effort: None,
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
            asked_questions: HashMap::new(),
            models: J::Null,
            modes: J::Null,
            said_mode: None,
            mode_asked: None,
            config: Vec::new(),
            commands: Vec::new(),
            resume: None,
            images: true,
            loading: false,
            replay: false,
            nonce: crate::chat::journal_id().chars().take(8).collect(),
            runs: 0,
            prompts: 0,
            notes: 0,
        }
    }

    /// The agent a chat names: one that speaks ACP, by its name as a chat.
    pub fn agent(name: &str) -> Option<Agent> {
        crate::agents::OFFERED.into_iter().find(|agent| agent.chat_name() == name && crate::agents::acp::start(*agent).is_some())
    }

    /// What it is called, by its name as a chat.
    pub fn name(agent: &str) -> &'static str {
        Self::agent(agent).map_or("Agent", Agent::title)
    }

    /// The effort it starts with, as the chat was told.
    pub fn effort(&mut self, effort: Option<String>) {
        self.effort = effort;
    }

    /// The chat has nothing of the conversation it goes on with: what the
    /// agent tells of it as it loads it is shown.
    pub fn replays(&mut self, replay: bool) {
        self.replay = replay;
    }

    fn title(&self) -> &'static str {
        self.who.title()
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
        let crate::agents::acp::Start { args, env, .. } = crate::agents::acp::start(self.who).ok_or_else(|| format!("{} speaks no ACP that Moonship knows.", self.title()))?;
        let path = crate::profiles::program(self.who).ok_or_else(|| format!("{} is not installed on this computer.", self.title()))?;
        let mut command = crate::agents::command(&path);
        // What the profile adds comes first, then what starts its ACP.
        command.args(crate::profiles::chat_words(self.who, &crate::profiles::told(self.who).words)).args(args).current_dir(&self.folder).env("PWD", &self.folder);
        for (name, value) in env {
            command.env(name, value);
        }
        self.process = Some(Process::start(command, &self.chat).map_err(|e| format!("{} did not start ({e}).", self.title()))?);
        self.runs += 1;
        self.ready = false;
        self.booted = Some(Instant::now());
        self.events.push(Event::State(J::obj().with("phase", "starting")));
        let capabilities = J::obj().with("fs", J::obj().with("readTextFile", false).with("writeTextFile", false)).with("terminal", false);
        let info = J::obj().with("name", "moonship").with("title", "Moonship").with("version", env!("CARGO_PKG_VERSION"));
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

    /// Not signed in: what to do, in its own Terminal, since a chat of an
    /// ACP agent has no Terminal form to sign in from.
    fn signed_out(&mut self) {
        self.note("bad", &format!("{} is not signed in on this computer. Sign in with {} in a Terminal, then send again.", self.title(), self.who.name()));
    }

    fn note(&mut self, tone: &str, text: &str) {
        self.notes += 1;
        let id = format!("note-{}-{}", self.nonce, self.notes);
        self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", tone).with("text", text)));
    }

    /// The `configOptions` entry of a category: `model`, `mode` or
    /// `thought_level`.
    fn config_of(&self, category: &str) -> Option<&J> {
        self.config.iter().find(|option| option.str("category") == Some(category) || option.str("id") == Some(category))
    }

    /// The choices of a `configOptions` entry, also where they come in
    /// groups.
    fn config_choices(option: &J) -> Vec<J> {
        let mut choices = Vec::new();
        for choice in option.arr("options") {
            if choice.get("options").is_some() {
                choices.extend(choice.arr("options").iter().cloned());
            } else {
                choices.push(choice.clone());
            }
        }
        choices.into_iter().filter(|c| c.str("value").is_some_and(|v| !v.is_empty())).take(400).collect()
    }

    /// One of its options as a chat shows it, from a `configOptions` entry.
    fn config_option(&self, category: &str, id: &str, name: &str, chosen: Option<&String>) -> Option<J> {
        let option = self.config_of(category)?;
        let choices = Self::config_choices(option);
        if choices.is_empty() {
            return None;
        }
        let value = chosen.cloned().or_else(|| option.str("currentValue").map(str::to_owned)).unwrap_or_default();
        let shown = choices.iter().find(|c| c.str("value") == Some(value.as_str())).and_then(|c| c.str("name")).unwrap_or(&value).to_owned();
        let choices: Vec<J> = choices
            .iter()
            .map(|c| {
                let mut choice = J::obj().with("id", c.str("value").unwrap_or_default()).with("name", c.str("name").unwrap_or_default());
                if let Some(about) = c.str("description").filter(|a| !a.is_empty()) {
                    choice.set("about", about);
                }
                choice
            })
            .collect();
        Some(J::obj().with("id", id).with("name", name).with("value", value.as_str()).with("shown", shown).with("choices", J::Arr(choices)))
    }

    fn options(&self) -> J {
        let mut options = Vec::new();
        let models = self.models.arr("availableModels");
        if !models.is_empty() {
            let value = self.model.clone().or_else(|| self.models.str("currentModelId").map(str::to_owned)).unwrap_or_default();
            let shown = models.iter().find(|m| m.str("modelId") == Some(value.as_str())).and_then(|m| m.str("name")).unwrap_or(&value).to_owned();
            let choices: Vec<J> = models.iter().take(400).map(|m| J::obj().with("id", m.str("modelId").unwrap_or_default()).with("name", m.str("name").unwrap_or_default())).collect();
            options.push(J::obj().with("id", "model").with("name", "Model").with("value", value.as_str()).with("shown", shown).with("choices", J::Arr(choices)));
        } else if let Some(model) = self.config_option("model", "model", "Model", self.model.as_ref()) {
            options.push(model);
        }
        if let Some(effort) = self.config_option("thought_level", "effort", "Effort", self.effort.as_ref()) {
            options.push(effort);
        }
        let modes = self.modes.arr("availableModes");
        if !modes.is_empty() {
            // Moonship's words for every agent (0.29), the agent's own in
            // `about`.
            let choice = |m: &J| -> J {
                let (id, name) = (m.str("id").unwrap_or_default(), m.str("name").unwrap_or_default());
                let about = m.str("description").filter(|d| !d.is_empty()).unwrap_or(name);
                match id {
                    "default" => super::access_choice(id, "ask", about),
                    "accept-edits" | "acceptEdits" => super::access_choice(id, "edits", about),
                    "auto" => super::access_choice(id, "auto", about),
                    "yolo" => super::access_choice(id, "full", about),
                    "plan" => super::plan_choice(id, about),
                    _ => J::obj().with("id", id).with("name", name).with("about", about),
                }
            };
            let value = self.mode.clone().or_else(|| self.modes.str("currentModeId").map(str::to_owned)).unwrap_or_default();
            let choices: Vec<J> = modes.iter().map(choice).collect();
            let shown = choices.iter().find(|c| c.str("id") == Some(value.as_str())).and_then(|c| c.str("name")).unwrap_or(value.as_str()).to_owned();
            let mut option = J::obj().with("id", "mode").with("name", "Mode").with("value", value.as_str()).with("shown", shown).with("choices", J::Arr(choices));
            // What the agent itself said, for one that must know it is so.
            if let Some(said) = &self.said_mode {
                option.set("said", said.as_str());
            }
            options.push(option);
        } else if let Some(mut mode) = self.config_option("mode", "mode", "Mode", self.mode.as_ref()) {
            // Its options as it last told them are its own word.
            if let Some(said) = self.config_of("mode").and_then(|o| o.str("currentValue")) {
                mode.set("said", said);
            }
            options.push(mode);
        }
        J::Arr(options)
    }

    fn can(&self) -> J {
        let mut can = vec![J::from("queue"), J::from("stop")];
        if self.images {
            can.insert(0, J::from("images"));
        }
        J::Arr(can)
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
            (Some(J::Num(id)), None) if *id >= 0.0 => self.answered(*id as u64, &message),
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
                if let Some(error) = error {
                    self.note("bad", &format!("{} did not start: {error}", self.title()));
                    if let Some(mut process) = self.process.take() {
                        process.end();
                    }
                    return self.lost_quietly();
                }
                let capabilities = result.get("agentCapabilities").cloned().unwrap_or_default();
                // A chat that has none of the conversation loads it, which
                // tells it whole once more (Orca prefers a load for that,
                // acp/protocol/acp-session-setup.ts); one that has it
                // resumes where it can, which tells nothing again.
                let resumes = capabilities.get("sessionCapabilities").and_then(|c| c.get("resume")).is_some_and(|r| !matches!(r, J::Null));
                let loads = capabilities.flag("loadSession");
                self.resume = match (resumes, loads) {
                    (_, true) if self.replay => Some("session/load"),
                    (true, _) => Some("session/resume"),
                    (false, true) => Some("session/load"),
                    (false, false) => None,
                };
                self.images = capabilities.get("promptCapabilities").and_then(|p| p.get("image")).is_none_or(|image| *image == J::Bool(true)) && dialect::takes_pictures(self.who.name());
                let params = J::obj().with("cwd", self.folder.as_str()).with("mcpServers", J::Arr(Vec::new()));
                match self.resume.filter(|_| !self.session.is_empty()) {
                    Some(method) => {
                        self.loading = method == "session/load";
                        self.call(method, params.with("sessionId", self.session.as_str()), "session", true);
                    }
                    None => {
                        if !self.session.is_empty() {
                            self.note("plain", &format!("{} cannot go on with a conversation it had: this one begins anew.", self.title()));
                        }
                        self.call("session/new", params, "session", true);
                    }
                }
            }
            "session" => {
                // What a load told is whole by its answer.
                if self.loading {
                    self.close_words();
                }
                self.loading = false;
                if let Some(error) = error {
                    if dialect::signed_out(self.who.name(), message.get("error").unwrap_or(&J::Null)) {
                        self.signed_out();
                    } else {
                        self.note("bad", &format!("{} could not open this conversation: {error}", self.title()));
                    }
                    // Nothing it was given will be read.
                    if let Some((_, item, _)) = self.prompt.take() {
                        self.events.push(Event::NotSent(item));
                        self.events.push(Event::Ended("failed"));
                    }
                    if let Some(mut process) = self.process.take() {
                        process.end();
                    }
                    self.held.clear();
                    self.ready = false;
                    self.events.push(Event::State(J::obj().with("phase", J::Null)));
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
                if let Some(J::Arr(config)) = result.get("configOptions") {
                    self.config.clone_from(config);
                }
                self.ready = true;
                self.choose_all();
                self.events.push(Event::State(J::obj().with("phase", J::Null).with("options", self.options()).with("can", self.can())));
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
            "config" => {
                if let Some(J::Arr(config)) = result.get("configOptions") {
                    self.config.clone_from(config);
                    self.events.push(Event::State(J::obj().with("options", self.options())));
                }
                if let Some(error) = error {
                    self.note("warn", &error);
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
                    let refusal = message.get("error").cloned().unwrap_or_default();
                    let agent = self.who.name();
                    if dialect::signed_out(agent, &refusal) {
                        self.signed_out();
                    } else if dialect::busy(agent, &refusal) {
                        // It never took this one.
                        if let Some((_, item, false)) = &self.prompt {
                            self.events.push(Event::NotSent(item.clone()));
                        }
                        self.note("plain", &format!("{} is finishing work of its own. Send again in a moment.", self.title()));
                    } else if dialect::limited(agent, &refusal) {
                        // Its provider's limit stops this turn: the chat waits for it (0.29).
                        self.events.push(Event::State(J::obj().with("usedUp", true)));
                        self.note("bad", &format!("{} reached a usage limit of its model's provider: {error}", self.title()));
                    } else {
                        self.note("bad", &error);
                    }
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

    /// What was chosen before it started, now that it can be told.
    fn choose_all(&mut self) {
        if let Some(model) = self.model.clone() {
            self.choose("model", &model);
        }
        if let Some(mode) = self.mode.clone() {
            self.choose("mode", &mode);
        }
        if let Some(effort) = self.effort.clone() {
            self.choose("effort", &effort);
        }
    }

    /// Tells the agent what is chosen, as it takes it.
    fn choose(&mut self, id: &str, value: &str) {
        let session = self.session.clone();
        match id {
            "model" if !self.models.arr("availableModels").is_empty() => {
                self.call("session/set_model", J::obj().with("sessionId", session).with("modelId", value), "model", true);
            }
            "mode" if !self.modes.arr("availableModes").is_empty() => {
                let asked = self.call("session/set_mode", J::obj().with("sessionId", session).with("modeId", value), "mode", true);
                self.mode_asked = Some((asked, value.to_owned()));
            }
            _ => {
                let category = if id == "effort" { "thought_level" } else { id };
                let Some(config) = self.config_of(category).and_then(|o| o.str("id")).map(str::to_owned) else { return };
                self.call("session/set_config_option", J::obj().with("sessionId", session).with("configId", config).with("value", value), "config", true);
            }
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
        let kind = update.str("sessionUpdate").unwrap_or_default().to_owned();
        // What it tells of the conversation while loading it is shown only
        // where the chat has none of it; what it can do counts either way.
        let content = matches!(kind.as_str(), "agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update" | "plan" | "user_message_chunk");
        if self.loading && content && !self.replay {
            return;
        }
        // Only its words, thoughts and steps say it read the prompt; what it
        // tells of its commands, modes or usage may come before (rule 1).
        if !self.loading && matches!(kind.as_str(), "agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update" | "plan") {
            self.heard();
        }
        match kind.as_str() {
            // A person's words as the agent tells them back: only of what it
            // loads; of a turn, the chat has them already.
            "user_message_chunk" if self.loading => {
                self.close_words();
                let text = update.get("content").and_then(|c| c.str("text")).unwrap_or_default();
                if !text.trim().is_empty() {
                    self.parts += 1;
                    let id = format!("us-{}-{}", self.nonce, self.parts);
                    self.events.push(Event::Set(J::obj().with("id", id).with("kind", "user").with("text", text).with("state", "sent")));
                }
            }
            "agent_message_chunk" | "agent_thought_chunk" => {
                let text = update.get("content").and_then(|c| c.str("text")).unwrap_or_default().to_owned();
                // Kimi sends an empty thought beside each answer
                // (kimi-dialect.ts): nothing to show.
                if text.is_empty() {
                    return;
                }
                let thought = kind == "agent_thought_chunk";
                if if thought { self.thought.is_none() } else { self.text.is_none() } {
                    self.parts += 1;
                    let id = format!("{}-{}-{}", if thought { "th" } else { "tx" }, self.nonce, self.parts);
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
                if id.is_empty() {
                    return;
                }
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
                    "think" => ("tool", "Thinking", "Thought"),
                    _ => ("tool", "Using", "Used"),
                };
                step.set("verb", verb);
                let agent = self.who.name();
                let command = match dialect::command(agent, &update) {
                    Some(own) => own,
                    None => update.get("rawInput").and_then(command_of).map(str::to_owned),
                };
                if let Some(command) = command {
                    if let Some(short) = super::short(&command, &self.folder) {
                        step.set("short", short);
                    }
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
                // The output and exit as the agent gives them apart; its
                // words only repeat them.
                if let Some(shell) = dialect::shell(agent, &update) {
                    out = shell.out;
                    if let Some(exit) = shell.exit {
                        step.set("exit", exit as f64);
                    }
                }
                if !out.is_empty() {
                    let cut = out.len().saturating_sub(4096);
                    let mut from = cut;
                    while !out.is_char_boundary(from) {
                        from += 1;
                    }
                    step.set("out", out.get(from..).unwrap_or_default());
                    if from > 0 {
                        step.set("cut", from);
                    }
                }
                crate::chat::pictures::give(&mut step, update.get("content"), None);
                let from = step.remove(crate::chat::pictures::FROM);
                match update.str("status") {
                    Some("completed") if dialect::failed_within(agent, &update) => step.set("state", "failed"),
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
                self.events.push(Event::Set(J::obj().with("id", format!("plan-{}-{}", self.nonce, self.prompts)).with("kind", "plan").with("steps", J::Arr(steps))));
            }
            "current_mode_update" => {
                self.mode = update.str("currentModeId").map(str::to_owned);
                self.said_mode.clone_from(&self.mode);
                self.events.push(Event::State(J::obj().with("options", self.options())));
            }
            "config_option_update" => {
                if let Some(J::Arr(config)) = update.get("configOptions") {
                    self.config.clone_from(config);
                    self.events.push(Event::State(J::obj().with("options", self.options())));
                }
            }
            "available_commands_update" => {
                self.commands = update.arr("availableCommands").iter().take(200).cloned().collect();
            }
            // The room its context has, where it tells it (unstable in ACP).
            "usage_update" => {
                if let (Some(used), Some(of)) = (update.num("used"), update.num("size"))
                    && used >= 0.0
                    && of > 0.0
                {
                    self.events.push(Event::State(J::obj().with("context", J::obj().with("used", used).with("of", of))));
                }
            }
            "session_info_update" => {
                if let Some(title) = update.str("title").and_then(crate::conversations::titled) {
                    self.events.push(Event::Head(J::obj().with("title", title)));
                }
                match dialect::compaction(&update) {
                    Some(("started", _)) => self.events.push(Event::State(J::obj().with("phase", "compacting"))),
                    Some((how, said)) => {
                        self.events.push(Event::State(J::obj().with("phase", J::Null)));
                        match (how, said) {
                            ("completed", _) => self.note("plain", "The conversation was compacted."),
                            ("failed", Some(said)) => self.note("bad", &format!("It could not compact the conversation: {said}")),
                            ("failed", None) => self.note("bad", "It could not compact the conversation."),
                            _ => {}
                        }
                    }
                    None => {}
                }
                if let Some((attempt, why)) = dialect::retry(&update) {
                    let tries = attempt.map(|n| format!(" ({n})")).unwrap_or_default();
                    self.note("plain", &format!("It tries again{tries}: {why}"));
                }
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
        if let Some(result) = dialect::reply(self.who.name(), method) {
            return self.reply(id, result);
        }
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
        let own = match id {
            J::Num(n) => format!("{n}"),
            J::Str(s) => s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect(),
            _ => "0".into(),
        };
        let key = format!("ask-{}-{}-{own}", self.nonce, self.runs);
        // Qwen's questions come this way (qwen-code-questions.ts).
        if let Some(asked) = dialect::questions(self.who.name(), &params) {
            let title = asked.first().map(|(t, _)| t.clone()).unwrap_or_default();
            let questions: Vec<J> = asked
                .iter()
                .enumerate()
                .map(|(n, (words, labels))| {
                    let choices: Vec<J> = labels.iter().enumerate().map(|(k, l)| J::obj().with("id", format!("o{}", k + 1)).with("name", l.as_str())).collect();
                    J::obj().with("id", n.to_string()).with("title", words.as_str()).with("own", true).with("choices", J::Arr(choices))
                })
                .collect();
            let item = J::obj().with("id", key.as_str()).with("kind", "ask").with("state", "open").with("of", "choose").with("title", title).with("questions", J::Arr(questions));
            self.asked_questions.insert(key.clone(), asked);
            self.asks.insert(key, (id.clone(), item.clone()));
            self.events.push(Event::Set(item));
            return;
        }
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
            Some(command) => {
                if let Some(short) = super::short(&command, &self.folder) {
                    item.set("short", short);
                }
                item.set("code", command);
            }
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

    /// Gone before it could take anything: what waits for it is told so.
    fn lost_quietly(&mut self) {
        self.ready = false;
        self.booted = None;
        self.held.clear();
        if let Some((_, item, _)) = self.prompt.take() {
            self.events.push(Event::NotSent(item));
            self.events.push(Event::Ended("failed"));
        }
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
    }

    fn lost(&mut self) {
        let Some(process) = self.process.take() else { return };
        self.ready = false;
        self.booted = None;
        self.held.clear();
        self.loading = false;
        if let Some((_, item, sent)) = self.prompt.clone() {
            if !sent {
                self.events.push(Event::Unsure(item));
            }
            let mut words = format!("{} ended unexpectedly ({}).", self.title(), process.exit_words());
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
        } else if !self.stopping && !self.pending.is_empty() {
            // It went before it was ready: why, where it said.
            let said = String::from_utf8_lossy(&process.said).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned();
            let words = if said.is_empty() { format!("{} ended as it started ({}).", self.title(), process.exit_words()) } else { format!("{} ended as it started. It said: {said}", self.title()) };
            self.note("bad", &words);
        }
        self.pending.clear();
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
    }
}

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

/// The command a tool call runs, as agents name it in its input.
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
        // Each picture is looked at before the agent is started for it; one
        // it cannot see goes by its path, unread.
        let (pictures, words) = super::given(message.files, self.images);
        let mut prompt: Vec<J> = pictures.into_iter().map(|(kind, bytes)| J::obj().with("type", "image").with("mimeType", kind).with("data", crate::resume::encoded(&bytes))).collect();
        let text = format!("{}{words}", message.text);
        self.start()?;
        prompt.push(J::obj().with("type", "text").with("text", text));
        self.prompts += 1;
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
        // Qwen takes each answer as words: the labels chosen, then what
        // was written (qwen-code-questions.ts).
        if let Some(asked) = self.asked_questions.remove(key) {
            let given = answer.get("answers").cloned().unwrap_or_default();
            let mut answers = J::obj();
            for (n, (_, labels)) in asked.iter().enumerate() {
                let words: Vec<String> = given
                    .arr(&n.to_string())
                    .iter()
                    .filter_map(J::as_str)
                    .map(|a| a.strip_prefix('o').and_then(|k| k.parse::<usize>().ok()).and_then(|k| labels.get(k.wrapping_sub(1)).cloned()).unwrap_or_else(|| a.trim().to_owned()))
                    .filter(|w| !w.is_empty())
                    .collect();
                if words.is_empty() {
                    return Err("Answer each question.".into());
                }
                answers.set(&n.to_string(), words.join(", "));
            }
            self.reply(&id, J::obj().with("outcome", J::obj().with("outcome", "selected").with("optionId", "proceed_once")).with("answers", answers));
            return Ok(false);
        }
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
            "model" => self.model = Some(value.clone()),
            "mode" => self.mode = Some(value.clone()),
            "effort" => self.effort = Some(value.clone()),
            _ => return Err("It has no such option.".into()),
        }
        if live {
            self.choose(id, &value);
        }
        self.events.push(Event::State(J::obj().with("options", self.options())));
        Ok(())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err(format!("Sign in with {} in a Terminal, then send again.", self.who.name()))
    }

    fn commands(&mut self) -> J {
        J::Arr(
            self.commands
                .iter()
                .map(|c| {
                    let about: String = c.str("description").unwrap_or_default().chars().take(200).collect();
                    let hint = c.get("input").and_then(|i| i.str("hint")).unwrap_or_default();
                    J::obj().with("name", format!("/{}", c.str("name").unwrap_or_default())).with("about", about).with("hint", hint)
                })
                .collect(),
        )
    }

    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Err(format!("{} does not do that in a chat.", self.title()))
    }

    fn end(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.end();
        }
    }

    fn busy(&self) -> bool {
        self.prompt.is_some() || (self.process.is_some() && !self.ready)
    }

    /// Only one that can take its conversation up again rests: another
    /// would begin anew with the next message.
    fn rest(&mut self) -> bool {
        if self.resume.is_none() {
            return false;
        }
        let Some(mut process) = self.process.take() else { return false };
        process.rest();
        self.ready = false;
        self.booted = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acp(agent: &str) -> Acp {
        Acp::new(agent, "0123456789abcdef0123456789abcdef", "/tmp/orbit", "", None, None)
    }

    #[test]
    fn whatever_an_agent_says_is_read_without_a_fall_and_odd_lines_are_left() {
        let mut a = acp("opencode");
        for line in [
            "",
            "{",
            "[]",
            r#"{"jsonrpc":"2.0","id":-4,"result":{}}"#,
            r#"{"jsonrpc":"2.0","id":1e300,"result":{}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":""}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"c1","content":[{"type":"content","content":{"type":"text","text":"ğüşiöçé€😀"}}]}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"usage_update","used":-1,"size":0}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"config_option_update","configOptions":[{"id":"m","category":"model","currentValue":"a","options":[{"group":"g","options":[{"value":"a","name":"A"}]}]}]}}}"#,
            r#"{"jsonrpc":"2.0","id":"x","method":"session/request_permission","params":{"toolCall":{"toolCallId":"c1"},"options":"none"}}"#,
        ] {
            a.line(line);
        }
        // An output of many characters is cut at a character's edge.
        let long = format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"tool_call_update","toolCallId":"c2","content":[{{"type":"content","content":{{"type":"text","text":"{}"}}}}]}}}}}}"#, "ş".repeat(5000));
        a.line(&long);
        let events = a.events();
        let out = events.iter().find_map(|e| match e {
            Event::Set(item) if item.str("id") == Some("c2") => item.str("out").map(str::to_owned),
            _ => None,
        });
        assert!(out.is_some_and(|out| out.len() <= 4096 && out.chars().all(|c| c == 'ş')));
        // Its model from its newer options, in groups.
        let options = a.options();
        assert_eq!(options.as_arr().first().and_then(|o| o.str("value")), Some("a"));
    }

    #[test]
    fn a_conversation_loaded_again_is_shown_only_where_the_chat_has_none_of_it() {
        let load = r#"{"jsonrpc":"2.0","id":1,"result":{"agentCapabilities":{"loadSession":true}}}"#;
        let told = [
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"Fix the list"}}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Done."}}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"ses_1"}}"#,
        ];
        for replay in [false, true] {
            let mut a = Acp::new("opencode", "0123456789abcdef0123456789abcdef", "/tmp/orbit", "ses_1", None, None);
            a.replays(replay);
            a.pending.insert(1, "initialize");
            a.next = 1;
            a.line(load);
            assert!(a.loading);
            for line in told {
                a.line(line);
            }
            let mut said: Vec<String> = a.events().into_iter().filter_map(|e| if let Event::Set(item) = e { item.str("kind").map(str::to_owned) } else { None }).collect();
            said.dedup();
            if replay {
                assert_eq!(said, ["user", "text"]);
            } else {
                assert!(said.is_empty(), "{said:?}");
            }
            assert!(!a.loading && a.ready);
            // It can take the conversation up again, so it may rest.
            assert_eq!(a.resume, Some("session/load"));
        }
    }
}
