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
//! title and the room its context has where it tells them, and the
//! sub-agents it names (`helpers`).

mod helpers;
mod servers;
mod took;
mod voice;

use super::process::Process;
use super::{Driver, Event, Message, dialect, offers};
use crate::agents::Agent;
use crate::agents::folders::{self, Folders};
use crate::chat::failed::{self, Failed, Kind, Limit};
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
    /// It goes on without one, on what a sub-agent brought back: when it
    /// told something last.
    own: Option<Instant>,
    stopping: bool,
    /// What the conversation says and does, apart from its sub-agents.
    voice: voice::Voice,
    helpers: helpers::Helpers,
    parts: u64,
    asks: HashMap<String, (J, J)>,
    /// It told how full the conversation is.
    total: bool,
    /// Qwen's questions asked as a permission, by card: each its words and
    /// its choices' labels.
    asked_questions: HashMap<String, Vec<(String, Vec<String>)>>,
    /// What it offers is of before its program: that has not said it yet; and
    /// the models asked for where it never told any.
    before: bool,
    asks_for: offers::Asks,
    models: J,
    modes: J,
    /// The mode the agent itself said it is in, and the change asked of it
    /// that it has not answered yet.
    said_mode: Option<String>,
    mode_asked: Option<(u64, String)>,
    /// What its profile has it do unasked, while no mode is chosen here.
    begins: Option<&'static str>,
    /// Its options as ACP's newer `configOptions` tell them.
    config: Vec<J>,
    commands: Vec<J>,
    /// It can go on with a conversation it had: by `session/resume`, else
    /// by `session/load`, which tells it all over again.
    resume: Option<&'static str>,
    /// Its prompt takes pictures.
    images: bool,
    /// What it was given of the person's MCP servers.
    told: servers::Told,
    /// A conversation is being loaded: what it tells is the conversation so
    /// far, shown where the chat has none of it yet (`replay`).
    loading: bool,
    replay: bool,
    /// The project's repositories, as its program was given them and as our
    /// words tell of them now.
    given: Folders,
    folders: Folders,
    /// It takes folders beside its own (`additionalDirectories`).
    takes: bool,
    /// It was not given all of those that it would take.
    lacks: bool,
    /// Those that the conversation has.
    had: super::joins::Had,
    /// This run's own mark in the ids it makes: an id is never another's
    /// later, after a restart of the program either.
    nonce: String,
    runs: u64,
    prompts: u64,
    notes: u64,
}

/// What a mode of that id lets an agent do, in the words every agent's are
/// said in, or `plan`: each names its own.
fn kind(id: &str) -> Option<&'static str> {
    Some(match id {
        "default" => "ask",
        "accept-edits" | "acceptEdits" | "autoEdit" | "auto-edit" | "auto_edit" => "edits",
        "auto" => "auto",
        "yolo" => "full",
        "plan" => "plan",
        _ => return None,
    })
}

/// The question whether `who` may work in `folder`.
pub fn gate(who: Agent, folder: &str) -> super::Gate {
    let trust = if who == Agent::Antigravity { crate::chat::trust::Agent::Antigravity } else { crate::chat::trust::Agent::Other };
    super::Gate::new(trust, who.title(), folder, None)
}

impl Acp {
    pub fn new(agent: &str, chat: &str, folder: &str, session: &str, model: Option<String>, mode: Option<String>) -> Acp {
        let who = Self::agent(agent).unwrap_or(Agent::Antigravity);
        let gate = gate(who, folder);
        Acp {
            had: super::joins::Had::new(gate.all()),
            gate,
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
            own: None,
            stopping: false,
            voice: voice::Voice::default(),
            helpers: helpers::Helpers::default(),
            parts: 0,
            asks: HashMap::new(),
            total: false,
            asked_questions: HashMap::new(),
            before: false,
            asks_for: Default::default(),
            models: J::Null,
            modes: J::Null,
            said_mode: None,
            mode_asked: None,
            begins: crate::profiles::access::begins(who),
            config: Vec::new(),
            commands: Vec::new(),
            resume: None,
            images: true,
            told: servers::Told::default(),
            loading: false,
            replay: false,
            given: Folders::default(),
            folders: Folders::default(),
            takes: false,
            lacks: false,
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

    /// What the chat's `head` says of the project's repositories.
    pub fn knows(&mut self, head: &J) {
        self.had.knows(head);
    }

    /// Its program has the folders it was started with. Where the project has
    /// others now, it begins anew for the message about to go. One that could
    /// not go on with the conversation then, or whose sub-agents still work,
    /// is told of them alone.
    fn give_folders(&mut self) {
        if !self.ready || !self.gate.open() {
            return;
        }
        let now = self.gate.folders();
        let by_words = matches!(self.who, Agent::Acp(at) if crate::agents::acp::spoken(at).is_some_and(|spoken| spoken.folders.is_some()));
        self.lacks = (self.takes || by_words) && !now.others().eq(self.given.others());
        if !self.lacks || self.busy() || !self.rest() {
            self.folders = now;
        }
    }

    fn title(&self) -> &'static str {
        self.who.title()
    }

    /// Opened again, its program begins with the next message only: what it can
    /// and what there is to choose are told as it told them last.
    pub fn opens_again(&mut self) {
        if let Some((told, young)) = offers::had(self.who) {
            let said = |key: &str| told.get(key).cloned().unwrap_or_default();
            (self.models, self.modes, self.config) = (said("models"), said("modes"), told.arr("config").to_vec());
            self.images = !matches!(told.get("images"), Some(J::Bool(false)));
            // It begins as its profile has it.
            if let Some(mode) = self.begins_in() {
                self.modes.set("currentModeId", mode);
            }
            if young {
                self.asks_for.need_not();
            }
        }
        self.before = true;
        self.events.push(Event::State(J::obj().with("can", self.can()).with("options", self.options())));
    }

    /// Somebody looks at a chat whose program begins with the next message: the
    /// models of one that never told any are asked for.
    fn asks_before(&mut self) {
        if !self.before || !self.models.arr("availableModels").is_empty() || !self.config.is_empty() {
            return;
        }
        let Some(program) = crate::profiles::program(self.who) else { return self.asks_for.need_not() };
        let name = self.who.name();
        self.asks_for.ask(move || crate::models::raw_of(name, &program));
    }

    fn told_before(&mut self) {
        let Some(models) = self.asks_for.told().filter(|models| self.before && !models.is_empty()) else { return };
        self.models = J::obj().with("availableModels", J::Arr(models));
        self.events.push(Event::State(J::obj().with("options", self.options())));
    }

    /// What it told of itself is kept for the next chat, by what it begins with.
    fn keeps_its_offers(&self) {
        let told = [("models", &self.models), ("modes", &self.modes)].into_iter().filter(|(_, told)| **told != J::Null).fold(J::obj(), |all, (key, told)| all.with(key, told.clone()));
        if !told.members().is_empty() || !self.config.is_empty() {
            offers::says(self.who, told.with("config", J::Arr(self.config.clone())).with("images", self.images));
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
        let crate::agents::acp::Start { args, env, .. } = crate::agents::acp::start(self.who).ok_or_else(|| format!("{} speaks no ACP that Moonship knows.", self.title()))?;
        let path = crate::profiles::program(self.who).ok_or_else(|| format!("{} is not installed on this computer.", self.title()))?;
        let mut command = crate::agents::command(&path);
        // What the profile adds comes first, then what starts its ACP.
        command.args(crate::profiles::chat_words(self.who, &crate::profiles::told(self.who).words));
        self.folders = self.gate.folders();
        (self.given, self.lacks) = (self.folders.clone(), false);
        if matches!(self.who, Agent::Acp(_)) {
            self.folders.give(self.who, &mut command);
        }
        command.args(args).current_dir(&self.folder).env("PWD", &self.folder);
        for (name, value) in env {
            command.env(name, value);
        }
        self.process = Some(Process::start(command, &self.chat).map_err(|e| super::unstarted::said(self.title(), &e))?);
        self.runs += 1;
        self.helpers.forget();
        self.ready = false;
        self.booted = Some(Instant::now());
        self.begins_without_servers();
        if !self.begins_quietly() {
            self.events.push(Event::State(J::obj().with("phase", "starting")));
        }
        let capabilities = J::obj().with("fs", J::obj().with("readTextFile", false).with("writeTextFile", false)).with("terminal", false).with("subagents", J::obj());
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
        let words = format!("{} is not signed in on this computer. Sign in with {} in a Terminal, then send again.", self.title(), self.who.name());
        self.failure(&Failed::new(Kind::SignIn, words).helps(&[failed::ACCOUNT]));
    }

    /// Why a turn failed.
    fn failure(&mut self, failed: &Failed) {
        self.notes += 1;
        let id = format!("note-{}-{}", self.nonce, self.notes);
        self.events.push(Event::Set(failed.on(J::obj().with("id", id))));
    }

    /// An id no other item has.
    fn made(&mut self, of: &str) -> String {
        self.parts += 1;
        format!("{of}-{}-{}", self.nonce, self.parts)
    }

    fn note(&mut self, tone: &str, text: &str) {
        self.notes += 1;
        let id = format!("note-{}-{}", self.nonce, self.notes);
        self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", tone).with("text", text)));
    }

    /// The prompt of `message` with our words on the project's repositories
    /// behind it, as a text of their own, where the conversation has not
    /// heard them yet; the chat says so in a note above it. A command of the
    /// agent's goes as it is, and the next message has them.
    fn with_repositories(&mut self, params: J, message: &str) -> J {
        let command = params.arr("prompt").iter().any(|part| part.str("text").is_some_and(folders::commands));
        let Some(words) = self.folders.words().filter(|_| !command) else { return params };
        let Some(news) = self.had.news(&self.folders) else { return params };
        let (title, joins) = (self.title(), !news.joined.is_empty());
        let only = (self.lacks || !self.takes && !self.folders.given(self.who)).then(|| if joins { &news.joined } else { &self.folders }.told_only(title)).flatten();
        self.events.extend(match only.or_else(|| news.joined.joined(title)) {
            Some(says) => news.events(message, Some(says), Some(&words)),
            None => news.events(message, Some(format!("{title} was told: {words}")), None),
        });
        let mut prompt = params.arr("prompt").to_vec();
        prompt.push(J::obj().with("type", "text").with("text", format!("\n\n{words}")));
        params.with("prompt", J::Arr(prompt))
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
                match kind(id) {
                    Some("plan") => super::plan_choice(id, about),
                    Some(kind) => super::access_choice(id, kind, about),
                    None => J::obj().with("id", id).with("name", name).with("about", about),
                }
            };
            // Chosen, or what its profile has it begin in, which it was asked
            // for; else what it said last.
            let asked = self.mode.as_ref().or(self.mode_asked.as_ref().map(|(_, mode)| mode)).or(self.said_mode.as_ref()).cloned();
            let value = asked.or_else(|| self.modes.str("currentModeId").map(str::to_owned)).unwrap_or_default();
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
            (None, Some("session/update")) => self.told(message.get("params").unwrap_or(&J::Null)),
            // It asks no longer: its request is answered all the same.
            (None, Some("$/cancel_request")) => {
                let over = message.get("params").and_then(|p| p.get("requestId"));
                let card = self.asks.iter().find(|(_, (id, _))| Some(id) == over).map(|(card, _)| card.clone());
                self.unasked(|item| item.str("id") == card.as_deref());
            }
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
                self.takes = capabilities.get("sessionCapabilities").and_then(|c| c.get("additionalDirectories")).is_some_and(|a| !matches!(a, J::Null | J::Bool(false)));
                if self.resume.is_none() && !self.session.is_empty() {
                    self.note("plain", &format!("{} cannot go on with a conversation it had: this one begins anew.", self.title()));
                }
                let servers = self.servers_for(&capabilities);
                self.open(servers);
            }
            "session" => {
                // What a load told is whole by its answer.
                let loaded = std::mem::take(&mut self.loading);
                if loaded {
                    self.close_words();
                }
                let with_servers = self.opened();
                if let Some(error) = error {
                    let signed_out = dialect::signed_out(self.who.name(), message.get("error").unwrap_or(&J::Null));
                    if with_servers.is_some() && !signed_out {
                        return self.opens_without_servers(error);
                    }
                    self.has_opened(None, false);
                    if signed_out {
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
                    self.helpers_lost();
                    self.held.clear();
                    self.ready = false;
                    self.events.push(Event::State(J::obj().with("phase", J::Null)));
                    return;
                }
                self.has_opened(with_servers, true);
                // The chat has it from now on: another process that takes it
                // up shows nothing of it again.
                self.replay &= !loaded;
                if let Some(session) = result.str("sessionId").filter(|s| *s != self.session) {
                    self.session = session.to_owned();
                    self.events.push(Event::Session(self.session.clone()));
                }
                // What it told before holds no more.
                if std::mem::take(&mut self.before) {
                    (self.models, self.modes, self.config) = (J::Null, J::Null, Vec::new());
                    self.asks_for.need_not();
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
                self.keeps_its_offers();
                self.ready = true;
                self.choose_all();
                self.events.push(Event::State(J::obj().with("phase", J::Null).with("options", self.options()).with("can", self.can())));
                self.ready = !self.waits_for_tools();
                if self.ready {
                    self.let_go();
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
                        self.failure(&Failed::limit(&Limit::default()).saying(&error));
                    } else {
                        let failed = failed::by_status(self.title(), None, dialect::status(agent, &refusal), &error);
                        self.failure(&failed);
                    }
                } else if how == "failed" {
                    let why = reason(result.str("stopReason").unwrap_or_default(), self.title());
                    self.failure(&why);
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

    /// Asks for its conversation, with `servers`: the one it had, where it can
    /// take that up, else a new one.
    fn open(&mut self, servers: J) {
        let mut params = J::obj().with("cwd", self.folder.as_str()).with("mcpServers", servers);
        // Said each time: a conversation taken up without them has them no
        // more.
        let others: Vec<J> = self.folders.others().map(J::from).collect();
        if self.takes && !others.is_empty() {
            params.set("additionalDirectories", J::Arr(others));
        }
        match self.resume.filter(|_| !self.session.is_empty()) {
            Some(method) => {
                self.loading = method == "session/load";
                self.call(method, params.with("sessionId", self.session.as_str()), "session", true);
            }
            None => {
                self.had.anew();
                self.call("session/new", params, "session", true);
            }
        }
    }

    /// Its conversation is open: what was held for that goes to it.
    fn let_go(&mut self) {
        self.ready = true;
        let message = self.prompt.as_ref().map(|(_, message, _)| message.clone()).unwrap_or_default();
        for line in std::mem::take(&mut self.held) {
            let line = match line.get("params") {
                Some(p) => {
                    let params = self.with_repositories(p.clone().with("sessionId", self.session.as_str()), &message);
                    line.with("params", params)
                }
                None => line,
            };
            if let Some(p) = self.process.as_mut() {
                p.say(&line.text());
            }
        }
    }

    /// What was chosen before it started, now that it can be told.
    fn choose_all(&mut self) {
        if let Some(model) = self.model.clone() {
            self.choose("model", &model);
        }
        if let Some(mode) = self.mode.clone().or_else(|| self.begins_in()) {
            self.choose("mode", &mode);
        }
        if let Some(effort) = self.effort.clone() {
            self.choose("effort", &effort);
        }
    }

    /// The mode its profile has it begin in, as it names it, where it has one
    /// for that and is in another.
    fn begins_in(&self) -> Option<String> {
        let ids = self.modes.arr("availableModes").iter().filter_map(|mode| mode.str("id"));
        let id = ids.clone().find(|id| kind(id).is_some_and(|kind| Some(kind) == self.begins))?;
        (self.modes.str("currentModeId") != Some(id)).then(|| id.to_owned())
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
            self.own_work();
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
            "agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update" => self.says(None, &update),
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
                    self.total = true;
                    let mut told = J::obj().with("context", J::obj().with("used", used).with("of", of));
                    // The whole conversation's, its sub-agents' in it: shown
                    // where it is in dollars, as every cost here is.
                    if let Some(cost) = update.get("cost").filter(|cost| cost.str("currency") == Some("USD")).and_then(|cost| cost.num("amount")) {
                        told.set("usage", J::obj().with("cost", cost));
                    }
                    self.events.push(Event::State(told));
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
        self.events.extend(self.voice.close());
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
        // The conversation asks, or a sub-agent of it.
        let session = params.str("sessionId").unwrap_or_default();
        if !self.helpers.has(session) {
            self.own_work();
            self.heard();
            self.close_words();
        }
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
            let item = self.whose(session, item);
            self.asks.insert(key, (id.clone(), item.clone()));
            self.events.push(Event::Set(item));
            return;
        }
        let mut item = J::obj().with("id", key.as_str()).with("kind", "ask").with("state", "open").with("of", "allow");
        if let Some(step) = call.str("toolCallId") {
            item.set("step", step);
        }
        if let Some(plan) = dialect::plan(self.who.name(), &call, self.planning()) {
            item.set("title", "Start on this plan?");
            let text = match &plan {
                dialect::Plan::Text(text) => Some(text.clone()),
                dialect::Plan::File(named) => super::plan_file(&dialect::plan_at(named, &self.folder)),
            };
            match (text, plan) {
                // It stands in the conversation, over the card, also where a
                // sub-agent asks: in that one's step it would be out of sight.
                (Some(text), _) => {
                    let planned = format!("planned-{}-{}-{own}", self.nonce, self.runs);
                    self.events.push(Event::Set(super::plan_text(&planned, &text)));
                    item.set("plan", planned);
                }
                (None, dialect::Plan::File(named)) => {
                    item.set("what", named);
                    item.set("partial", super::PARTIAL);
                }
                (None, dialect::Plan::Text(_)) => {}
            }
            item.set("choices", choices(&params));
            let item = self.whose(session, item);
            self.asks.insert(key, (id.clone(), item.clone()));
            self.events.push(Event::Set(item));
            return;
        }
        let input = call.get("rawInput").cloned().unwrap_or_default();
        let tool = dialect::servers_tool(self.who.name(), &call);
        // The command itself: ACP names it in rawInput, agy as its title.
        let whole = command_of(&input).map(str::to_owned);
        // agy names a command only in the title of the call, which it may
        // shorten: the card says that it is all there is.
        let runs = call.str("kind") == Some("execute") && tool.is_none();
        let titled = runs.then(|| call.str("title").map(str::to_owned)).flatten();
        let command = whole.clone().or(titled);
        let title = match (&command, call.str("kind")) {
            _ if tool.is_some() => "Use this tool?".to_owned(),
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
                let (what, input) = match &tool {
                    Some((tool, input)) => (Some(tool.as_str()), input),
                    None => (call.str("title"), &input),
                };
                if let Some(what) = what {
                    item.set("what", what);
                }
                // What it is given, whole: the change, else its input.
                match (&diff, input) {
                    (Some(diff), _) => {
                        item.set("code", diff.as_str());
                        item.set("diff", diff.as_str());
                    }
                    (None, J::Obj(members)) if !members.is_empty() => item.set("code", input.pretty()),
                    _ => {}
                }
            }
        }
        if tool.is_none() && (item.get("code").is_none() || (whole.is_none() && runs)) {
            item.set("partial", super::PARTIAL);
        }
        if let Some(why) = input.str("toolSummary").or_else(|| input.str("description")) {
            item.set("why", why);
        }
        item.set("choices", choices(&params));
        let item = self.whose(session, item);
        self.asks.insert(key, (id.clone(), item.clone()));
        self.events.push(Event::Set(item));
    }

    /// Whether the agent said last that it plans.
    fn planning(&self) -> bool {
        let said = self.said_mode.as_deref().or_else(|| self.modes.str("currentModeId")).or_else(|| self.config_of("mode")?.str("currentValue"));
        said == Some("plan")
    }

    /// The turn is over. Its sub-agents may work on, and what they ask stays
    /// asked.
    fn end(&mut self, how: &'static str) {
        if self.prompt.take().is_none() && self.own.take().is_none() {
            return;
        }
        if let Some(p) = self.process.as_mut() {
            p.turn(false);
        }
        self.own = None;
        self.stopping = false;
        self.close_words();
        self.voice.forget();
        let stay: Vec<String> = self.asks.iter().filter(|(_, (_, item))| item.get("in").is_some() && (how == "done" || self.of_one_at_work(item))).map(|(key, _)| key.clone()).collect();
        self.unasked(|item| !stay.iter().any(|key| item.str("id") == Some(key)));
        if how == "done" && !self.total {
            self.events.push(Event::State(J::obj().with(crate::chat::telling::SILENT, true)));
        }
        self.events.push(Event::Ended(how));
        self.servers_are_due();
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
        if self.lost_over_servers() {
            return self.begin_again_without_servers();
        }
        let Some(process) = self.process.take() else { return };
        self.ready = false;
        self.booted = None;
        self.held.clear();
        self.loading = false;
        self.helpers_lost();
        if self.prompt.is_some() || self.own.is_some() {
            if let Some((_, item, false)) = &self.prompt {
                self.events.push(Event::Unsure(item.clone()));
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

/// Why an agent stopped, by the protocol's word for it.
fn reason(why: &str, agent: &str) -> Failed {
    match why {
        "max_tokens" => Failed::new(Kind::Other, "The answer reached the greatest length it may have."),
        "max_turn_requests" => Failed::new(Kind::Other, "The turn reached the greatest number of steps it may have."),
        "refusal" => Failed::new(Kind::Refused, "The model turned this request down."),
        _ => Failed::new(Kind::Other, format!("{agent} could not finish this turn.")),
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

/// The agent's own answers to what it asks, in its words, their ids
/// unchanged.
fn choices(params: &J) -> J {
    let choice = |o: &J| {
        let mut c = J::obj().with("id", o.str("optionId").unwrap_or_default()).with("name", o.str("name").unwrap_or_default());
        match o.str("kind") {
            Some("allow_once") => c.set("main", true),
            Some("allow_always") => c.set("standing", true),
            Some("reject_once" | "reject_always") => c.set("no", true),
            _ => {}
        }
        c
    };
    J::Arr(params.arr("options").iter().map(choice).collect())
}

/// The command a tool call runs, as agents name it in its input.
fn command_of(input: &J) -> Option<&str> {
    input.str("command").or_else(|| input.str("CommandLine")).or_else(|| input.str("cmd"))
}

/// The folder a command's call runs it in, as agents name it in its input,
/// or none.
fn folder_of(input: &J) -> &str {
    ["workdir", "cwd", "directory", "dir_path", "working_directory", "workingDirectory", "Cwd"].iter().find_map(|name| input.str(name)).unwrap_or_default()
}

impl Driver for Acp {
    fn blocked(&self) -> bool {
        super::process::leaving() || !self.gate.open()
    }

    fn waits_for_person(&self) -> bool {
        !self.gate.open()
    }

    fn waiting(&mut self) {
        if let Some(card) = self.gate.ask() {
            self.events.push(Event::Set(card));
        }
    }

    fn outdated(&mut self) -> bool {
        self.begins_with_others()
    }

    fn given(&self) -> crate::chat::holds::servers::Given {
        self.has_servers()
    }

    fn about(&mut self) {
        if self.prompt.is_none() && self.own.is_none() {
            self.gate.look();
            self.give_folders();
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
        closed.into_iter().chain(self.booted.map(|at| at + BOOT)).chain(self.own_over()).chain(self.servers_wake()).chain(self.asks_for.wake()).min()
    }

    fn clients(&mut self, count: usize) {
        if count > 0 {
            self.asks_before();
        }
    }

    fn tick(&mut self, now: Instant) {
        self.told_before();
        if self.process.as_mut().is_some_and(Process::gone) {
            self.lost();
        } else if self.booted.is_some_and(|at| now >= at + BOOT) {
            if let Some(process) = self.process.as_mut() {
                process.end();
            }
            self.lost();
        } else if self.own_over().is_some_and(|at| now >= at) {
            self.end(if self.stopping { "stopped" } else { "done" });
        }
        self.servers_tick(now);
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
        let mut params = J::obj().with("sessionId", self.session.as_str()).with("prompt", J::Arr(prompt));
        // Before it is ready, what waits hears of them as it goes.
        if self.ready {
            params = self.with_repositories(params, message.id);
        }
        let id = self.call("session/prompt", params, "prompt", false);
        self.prompt = Some((id, message.id.to_owned(), false));
        self.waits_for_servers();
        if let Some(p) = self.process.as_mut() {
            p.turn(true);
        }
        Ok(true)
    }

    /// An answer here has no words with it.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let key = ask.str("id").unwrap_or_default();
        if let Some(yes) = self.gate.answer(key, answer.str("choice").unwrap_or_default()) {
            if yes {
                self.waiting();
            } else {
                self.events.push(Event::Set(self.gate.refused(self.process.is_some())));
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
        self.allowed(ask.str("step").unwrap_or_default());
        self.reply(&id, J::obj().with("outcome", J::obj().with("outcome", "selected").with("optionId", choice)));
        Ok(false)
    }

    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if self.prompt.is_none() && self.own.is_none() {
            return Ok(());
        }
        self.stopping = true;
        if self.takes_the_message_back() {
            return Ok(());
        }
        if hard {
            if let Some(process) = self.process.as_mut() {
                process.end();
            }
            self.lost();
            return Ok(());
        }
        // A client must answer every request it left open with cancelled;
        // those of a sub-agent once the agent says that it stopped, too.
        self.unasked(|item| item.get("in").is_none());
        self.notify("session/cancel", J::obj().with("sessionId", self.session.as_str()));
        // Only a prompt is answered.
        self.own = self.own.map(|_| Instant::now());
        Ok(())
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        let value = value.as_str().ok_or("Choose one of the choices.")?.to_owned();
        let live = self.is_open();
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

    fn act(&mut self, item: &J, action: &str) -> Result<(), String> {
        if action == "stop" {
            return self.stop_helper(item.str("id").unwrap_or_default());
        }
        Err(format!("Sign in with {} in a Terminal, then send again.", self.who.name()))
    }

    /// It lists no sub-agents, and says which work only by naming them.
    fn asks(&mut self, _key: &str, what: &str, _request: &J) -> Result<Option<J>, String> {
        match what {
            "listed-agents" => Ok(Some(J::obj().with("untold", !self.helpers.named))),
            _ => Err(crate::chat::asked::NOT_HERE.into()),
        }
    }

    fn commands(&mut self) -> J {
        J::Arr(
            self.commands
                .iter()
                .map(|c| {
                    let about = crate::chat::holds::said(c.str("description").unwrap_or_default());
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
        // Not while it only waits for servers and nobody waits for it.
        self.prompt.is_some() || self.own.is_some() || self.helpers.works() || (self.process.is_some() && !self.ready && !self.opens_quietly())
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
        // An output is told whole, and one of more than a chat keeps is cut
        // at a character's edge.
        let mut prints = |times: usize| {
            a.line(&format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"tool_call_update","toolCallId":"c2","content":[{{"type":"content","content":{{"type":"text","text":"{}"}}}}]}}}}}}"#, "ş".repeat(times)));
            let step = a.events().into_iter().find_map(|e| match e {
                Event::Set(item) if item.str("id") == Some("c2") => Some(item),
                _ => None,
            });
            let step = step.unwrap();
            assert!(step.str("out").unwrap().chars().all(|c| c == 'ş'));
            (step.str("out").unwrap().len(), step.num("cut"))
        };
        let most = crate::chat::talk::OUT_KEPT;
        assert_eq!(prints(most / 2 + 1), (most, Some(2.)));
        assert_eq!(prints(5000), (10_000, None));
        // Its model from its newer options, in groups.
        let options = a.options();
        assert_eq!(options.as_arr().first().and_then(|o| o.str("value")), Some("a"));
    }

    #[test]
    fn a_chat_offers_what_its_agent_told_last_before_that_runs() {
        offers::tests::kept_for("acp-before");
        let offered = |acp: &mut Acp| {
            let told = acp.events().into_iter().rev().find_map(|event| if let Event::State(state) = event { state.get("options").cloned() } else { None });
            told.unwrap_or_default().as_arr().iter().map(|option| format!("{} {} of {}", option.str("id").unwrap(), option.str("value").unwrap(), option.arr("choices").len())).collect::<Vec<_>>()
        };
        let session = |current: &str| format!(r#"{{"jsonrpc":"2.0","id":1,"result":{{"sessionId":"s-1","models":{{"availableModels":[{{"modelId":"neon-low","name":"Neon (Low)"}},{{"modelId":"neon-high","name":"Neon (High)"}}],"currentModelId":"{current}"}},"modes":{{"currentModeId":"default","availableModes":[{{"id":"default","name":"Default"}},{{"id":"accept-edits","name":"Accept edits"}},{{"id":"yolo","name":"All"}}]}}}}}}"#);
        let mut first = acp("agy");
        first.opens_again();
        assert_eq!(offered(&mut first), [""; 0]);
        first.pending.insert(1, "session");
        first.line(&session("neon-low"));
        assert_eq!(offered(&mut first), ["model neon-low of 2", "mode default of 3"]);
        let mut next = acp("agy");
        next.begins = Some("full");
        next.opens_again();
        // As its profile has it begin.
        assert_eq!(offered(&mut next), ["model neon-low of 2", "mode yolo of 3"]);
        next.clients(1);
        assert!(!next.asks_for.runs());
        next.option("model", &"neon-high".into()).unwrap();
        next.option("mode", &"accept-edits".into()).unwrap();
        assert_eq!(offered(&mut next), ["model neon-high of 2", "mode accept-edits of 3"]);
        // What it says as it begins holds.
        next.pending.insert(1, "session");
        next.line(r#"{"jsonrpc":"2.0","id":1,"result":{"sessionId":"s-2"}}"#);
        assert_eq!(offered(&mut next), [""; 0]);
    }

    /// Its chat has no Terminal to go to: a press that leads there would do
    /// nothing.
    #[test]
    fn one_that_is_not_signed_in_offers_what_a_chat_without_a_terminal_can_do() {
        let mut a = acp("gemini");
        a.signed_out();
        let note = a.events().into_iter().find_map(|event| if let Event::Set(item) = event { Some(item) } else { None }).unwrap();
        assert_eq!(note.get("failure").and_then(|failure| failure.str("kind")), Some("signin"));
        assert!(note.str("text").is_some_and(|text| text.ends_with("in a Terminal, then send again.")), "{}", note.text());
        assert_eq!(note.arr("actions").iter().chain(note.get("action")).filter_map(|action| action.str("id")).collect::<Vec<_>>(), ["other-account", "other-account"]);
        assert!(a.terminal().is_err());
    }

    #[test]
    fn a_command_says_where_it_ran_and_how_long_it_took() {
        let mut a = acp("opencode");
        let mut told = |update: &str| {
            a.line(&format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{update}}}}}"#));
            a.events().into_iter().find_map(|e| if let Event::Set(item) = e { Some(item) } else { None }).unwrap()
        };
        let here = |item: &J| item.str(crate::chat::ran::HERE).map(str::to_owned);
        let step = told(r#"{"sessionUpdate":"tool_call","toolCallId":"c1","kind":"execute","status":"pending","title":"bash","rawInput":{}}"#);
        assert_eq!((here(&step), step.num("ms")), (None, None));
        let step = told(r#"{"sessionUpdate":"tool_call_update","toolCallId":"c1","status":"in_progress","rawInput":{"command":"npm test","workdir":"web"}}"#);
        assert_eq!((here(&step).as_deref(), step.num("ms")), (Some("web"), None));
        std::thread::sleep(Duration::from_millis(30));
        let step = told(r#"{"sessionUpdate":"tool_call_update","toolCallId":"c1","status":"completed","rawOutput":{"output":"ok","metadata":{"exit":0}}}"#);
        assert!(step.num("ms").is_some_and(|ms| (30.0..20_000.0).contains(&ms)), "{}", step.text());
        assert_eq!((here(&step).as_deref(), step.num("exit")), (Some("web"), Some(0.0)));
        // One that names no folder runs in the chat's.
        assert_eq!(here(&told(r#"{"sessionUpdate":"tool_call","toolCallId":"c2","kind":"execute","rawInput":{"command":"ls"}}"#)).as_deref(), Some(""));
        // A file read has none.
        assert_eq!(here(&told(r#"{"sessionUpdate":"tool_call","toolCallId":"c3","kind":"read","rawInput":{"path":"a"}}"#)), None);
        // Of its own tools one that only writes down what is to do ran
        // nothing.
        let tame = |item: J| item.get(crate::chat::ran::TAME).is_some();
        assert!(tame(told(r#"{"sessionUpdate":"tool_call","toolCallId":"c4","kind":"other","title":"todowrite","rawInput":{"todos":[{"content":"Look"}]}}"#)));
        assert!(tame(told(r#"{"sessionUpdate":"tool_call_update","toolCallId":"c4","status":"completed","title":"1 todos"}"#)));
        assert!(!tame(told(r#"{"sessionUpdate":"tool_call","toolCallId":"c5","kind":"other","title":"task","rawInput":{"prompt":"todos"}}"#)));
    }

    /// Antigravity tells of the tool of a server as of a command that is
    /// called “MCP Tool …”: whose it is, and what it is given, says its input
    /// alone.
    #[test]
    fn the_tool_of_a_server_is_named_with_it_and_is_no_command() {
        let mut a = acp("agy");
        let call = r#""toolCallId":"c1","name":"call_mcp_tool","kind":"execute","title":"MCP Tool create_issue","rawInput":{"Arguments":{"title":"Late"},"ServerName":"linear","ToolName":"create_issue"}"#;
        a.line(&format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"tool_call","status":"in_progress",{call}}}}}}}"#));
        a.line(&format!(r#"{{"jsonrpc":"2.0","id":"1","method":"session/request_permission","params":{{"toolCall":{{{call}}},"options":[{{"optionId":"allow","name":"Allow","kind":"allow_once"}}]}}}}"#));
        let told: Vec<J> = a.events().into_iter().filter_map(|e| if let Event::Set(item) = e { Some(item) } else { None }).collect();
        let [step, card] = told.as_slice() else { panic!("{told:?}") };
        assert_eq!((step.str("verb"), step.str("title"), step.str("what")), (Some("tool"), Some("Calling"), Some("linear · create_issue")));
        assert!(step.get(crate::chat::ran::HERE).is_none(), "{}", step.text());
        assert_eq!((card.str("title"), card.str("what")), (Some("Use this tool?"), Some("linear · create_issue")));
        assert_eq!((card.str("code").and_then(J::parse), card.get("partial")), (Some(J::obj().with("title", "Late")), None));
        // A command of its own is one still.
        a.line(r#"{"jsonrpc":"2.0","id":"2","method":"session/request_permission","params":{"toolCall":{"toolCallId":"c2","name":"run_command","kind":"execute","title":"make"},"options":[]}}"#);
        let card = a.events().into_iter().find_map(|e| if let Event::Set(item) = e { Some(item) } else { None }).unwrap();
        assert_eq!((card.str("title"), card.str("code"), card.str("partial")), (Some("Run this command?"), Some("make"), Some(super::super::PARTIAL)));
    }

    #[test]
    fn a_conversation_loaded_again_is_shown_only_where_the_chat_has_none_of_it() {
        let told = [
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"Fix the list"}}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Done."}}}}"#,
        ];
        for replay in [false, true] {
            let mut a = Acp::new("opencode", "0123456789abcdef0123456789abcdef", "/tmp/orbit", "ses_1", None, None);
            a.replays(replay);
            // Its process, and the one after it, as once it has rested or is to
            // have other servers: that one tells it all again.
            for first in [true, false] {
                a.ready = false;
                a.call("initialize", J::obj(), "initialize", true);
                a.line(&format!(r#"{{"jsonrpc":"2.0","id":{},"result":{{"agentCapabilities":{{"loadSession":true}}}}}}"#, a.next));
                assert!(a.loading);
                for line in told {
                    a.line(line);
                }
                a.line(&format!(r#"{{"jsonrpc":"2.0","id":{},"result":{{"sessionId":"ses_1"}}}}"#, a.next));
                let mut said: Vec<String> = a.events().into_iter().filter_map(|e| if let Event::Set(item) = e { item.str("kind").map(str::to_owned) } else { None }).collect();
                said.dedup();
                assert_eq!(said, if replay && first { vec!["user", "text"] } else { vec![] }, "{replay} {first}");
                assert!(!a.loading && a.ready);
                // It can take the conversation up again, so it may rest.
                assert_eq!(a.resume, Some("session/load"));
            }
        }
    }
}
