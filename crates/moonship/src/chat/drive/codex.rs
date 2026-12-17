//! Codex over `codex app-server`: JSON-RPC 2.0, one object a line, both
//! ways (t3.md 2.2, orca.md 2.2, `codex-json/`, Codex 0.178). One process
//! per chat, one thread in it. Item ids are Codex's own.
//!
//! Not offered yet: no real turn has run through this file, as Codex had
//! no quota left while it was written; only its handshake, `model/list`
//! and an ephemeral `thread/start` were tried on the real one. Set
//! `PROVEN` once a real turn with an approval has run through it; until
//! then `moonship chat --agent codex --unproven` starts it, for tests.

use super::process::Process;
use super::{Driver, Event, Message};
use crate::chat::js::J;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const PROVEN: bool = false;

// Trust, for the day Codex is proven: Codex keeps its own in
// `~/.codex/config.toml` (`[projects."<folder>"] trust_level = "trusted"`),
// asked for in its own program, not in `app-server`. Its driver must hold a
// `Gate` as Claude's and Antigravity's do, with an agent of its own in
// `trust.rs` that reads that table (only ever reads it), before
// `thread/start` in a folder it does not trust.
const BOOT: Duration = Duration::from_secs(60);

#[derive(Debug)]
struct Ask {
    request: J,
    kind: String,
    input: J,
    item: J,
}

#[derive(Debug)]
pub struct Codex {
    chat: String,
    folder: String,
    thread: String,
    model: Option<String>,
    effort: Option<String>,
    mode: Option<String>,
    process: Option<Process>,
    next: u64,
    /// What each request of ours asked.
    pending: HashMap<u64, &'static str>,
    ready: bool,
    booted: Option<Instant>,
    held: Vec<J>,
    events: Vec<Event>,
    turn: Option<String>,
    working: bool,
    stopping: bool,
    /// Each message given, by its uuid: its item and whether Codex has it.
    sent: HashMap<String, (String, bool)>,
    asks: HashMap<String, Ask>,
    /// Items Codex started, as told so far.
    items: HashMap<String, J>,
    models: Vec<J>,
    notes: u64,
}

fn mode_of(mode: &str) -> Option<(&'static str, &'static str)> {
    match mode {
        "ask" => Some(("untrusted", "read-only")),
        "edit" => Some(("on-request", "workspace-write")),
        "full" => Some(("never", "danger-full-access")),
        _ => None,
    }
}

impl Codex {
    pub fn new(chat: &str, folder: &str, thread: &str, model: Option<String>, effort: Option<String>, mode: Option<String>) -> Codex {
        Codex {
            chat: chat.to_owned(),
            folder: folder.to_owned(),
            thread: thread.to_owned(),
            model,
            effort,
            mode,
            process: None,
            next: 0,
            pending: HashMap::new(),
            ready: false,
            booted: None,
            held: Vec::new(),
            events: Vec::new(),
            turn: None,
            working: false,
            stopping: false,
            sent: HashMap::new(),
            asks: HashMap::new(),
            items: HashMap::new(),
            models: Vec::new(),
            notes: 0,
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.process.is_some() {
            return Ok(());
        }
        let path = crate::agents::Agent::Codex.program().ok_or("Codex is not installed on this computer.")?;
        let mut command = crate::agents::command(&path);
        command.arg("app-server").current_dir(&self.folder).env("PWD", &self.folder).env_remove("CODEX_THREAD_ID");
        self.process = Some(Process::start(command, &self.chat).map_err(|e| format!("Codex did not start ({e})."))?);
        self.ready = false;
        self.booted = Some(Instant::now());
        self.events.push(Event::State(J::obj().with("phase", "starting")));
        let version = env!("CARGO_PKG_VERSION");
        let info = J::obj().with("name", "moonship").with("title", "Moonship").with("version", version);
        self.call("initialize", J::obj().with("clientInfo", info).with("capabilities", J::obj().with("experimentalApi", true)), "initialize", true);
        Ok(())
    }

    /// A request of ours; before `initialize` is answered only that one goes.
    fn call(&mut self, method: &str, params: J, what: &'static str, now: bool) {
        self.next += 1;
        self.pending.insert(self.next, what);
        let line = J::obj().with("id", self.next).with("method", method).with("params", params);
        if now || self.ready {
            if let Some(p) = self.process.as_mut() {
                p.say(&line.text());
            }
        } else {
            self.held.push(line);
        }
    }

    fn reply(&mut self, id: &J, result: J) {
        let line = J::obj().with("id", id.clone()).with("result", result);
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
        let model = self.model.clone().unwrap_or_default();
        let found = self.models.iter().find(|m| m.str("id") == Some(model.as_str()));
        let choices: Vec<J> = self
            .models
            .iter()
            .filter(|m| !m.flag("hidden"))
            .map(|m| J::obj().with("id", m.str("id").unwrap_or_default()).with("name", m.str("displayName").unwrap_or_default()).with("about", m.str("description").unwrap_or_default()))
            .collect();
        let shown = found.and_then(|m| m.str("displayName")).unwrap_or(&model).to_owned();
        let mut options = vec![J::obj().with("id", "model").with("name", "Model").with("value", model.as_str()).with("shown", shown).with("choices", J::Arr(choices))];
        let efforts: Vec<J> = found
            .map(|m| m.arr("supportedReasoningEfforts").to_vec())
            .unwrap_or_default()
            .iter()
            .filter_map(|e| e.str("reasoningEffort"))
            .map(|e| J::obj().with("id", e).with("name", crate::models::effort_label(e)))
            .collect();
        if !efforts.is_empty() {
            let value = self.effort.clone().unwrap_or_default();
            options.push(J::obj().with("id", "effort").with("name", "Effort").with("value", value.as_str()).with("shown", crate::models::effort_label(&value)).with("choices", J::Arr(efforts)));
        }
        let mode = self.mode.clone().unwrap_or_else(|| "settings".into());
        let modes = [("settings", "As in your settings", "Codex's own"), ("ask", "Ask before edits", "untrusted, read-only"), ("edit", "Edit without asking", "on-request, workspace-write"), ("full", "Full access", "never, danger-full-access")];
        let shown = modes.iter().find(|m| m.0 == mode).map_or("As in your settings", |m| m.1);
        let choices: Vec<J> = modes.iter().map(|(id, name, about)| J::obj().with("id", *id).with("name", *name).with("about", *about)).collect();
        options.push(J::obj().with("id", "mode").with("name", "Mode").with("value", mode.as_str()).with("shown", shown).with("choices", J::Arr(choices)));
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
            (None, Some(method)) => self.told(method, message.get("params").cloned().unwrap_or_default()),
            _ => {}
        }
    }

    fn answered(&mut self, id: u64, message: &J) {
        let what = self.pending.remove(&id).unwrap_or("");
        let result = message.get("result").cloned().unwrap_or_default();
        if let Some(error) = message.get("error") {
            let words = error.str("message").unwrap_or("an error").to_owned();
            match what {
                "start" | "resume" => {
                    self.note("bad", &format!("Codex could not open this conversation: {words}"));
                    if self.working {
                        self.end("failed");
                    }
                }
                "turn" => {
                    self.note("bad", &format!("Codex did not take the message: {words}"));
                    self.end("failed");
                }
                _ => {}
            }
            return;
        }
        match what {
            "initialize" => {
                if let Some(p) = self.process.as_mut() {
                    p.say(r#"{"method":"initialized"}"#);
                }
                self.booted = None;
                self.call("model/list", J::obj(), "models", true);
                let mut params = J::obj().with("cwd", self.folder.as_str());
                if let Some((approval, sandbox)) = self.mode.as_deref().and_then(mode_of) {
                    params.set("approvalPolicy", approval);
                    params.set("sandbox", sandbox);
                }
                if self.thread.is_empty() {
                    if let Some(model) = &self.model {
                        params.set("model", model.as_str());
                    }
                    self.call("thread/start", params, "start", true);
                } else {
                    self.call("thread/resume", params.with("threadId", self.thread.as_str()), "resume", true);
                }
            }
            "models" => {
                self.models = result.arr("data").to_vec();
                self.events.push(Event::State(J::obj().with("options", self.options())));
            }
            "start" | "resume" => {
                self.ready = true;
                let thread = result.get("thread").cloned().unwrap_or_default();
                if let Some(id) = thread.str("id").filter(|id| *id != self.thread) {
                    self.thread = id.to_owned();
                    self.events.push(Event::Session(self.thread.clone()));
                }
                if self.model.is_none() {
                    self.model = result.str("model").map(str::to_owned);
                }
                self.events.push(Event::State(J::obj().with("phase", J::Null).with("options", self.options()).with("can", J::Arr(["images", "steer", "queue", "compact", "stop"].map(J::from).to_vec()))));
                for line in std::mem::take(&mut self.held) {
                    let line = match line.get("params") {
                        Some(p) => line.clone().with("params", p.clone().with("threadId", self.thread.as_str())),
                        None => line,
                    };
                    if let Some(p) = self.process.as_mut() {
                        p.say(&line.text());
                    }
                }
            }
            "turn" => {
                if let Some(turn) = result.get("turn").and_then(|t| t.str("id")) {
                    self.turn = Some(turn.to_owned());
                }
            }
            _ => {}
        }
    }

    /// What Codex tells of the turn.
    fn told(&mut self, method: &str, params: J) {
        match method {
            "turn/started" => self.turn = params.get("turn").and_then(|t| t.str("id")).map(str::to_owned),
            "item/started" | "item/completed" => {
                let done = method == "item/completed";
                let item = params.get("item").cloned().unwrap_or_default();
                self.item(item, done);
            }
            "item/agentMessage/delta" | "item/reasoning/summaryTextDelta" | "item/commandExecution/outputDelta" => {
                let id = params.str("itemId").unwrap_or_default().to_owned();
                let field = if method.contains("commandExecution") { "out" } else { "text" };
                if let Some(text) = params.str("delta").filter(|t| !t.is_empty()) {
                    self.events.push(Event::Grow { id, field, text: text.to_owned() });
                }
            }
            "turn/completed" => {
                let turn = params.get("turn").cloned().unwrap_or_default();
                let how = match turn.str("status") {
                    Some("completed") => "done",
                    Some("interrupted") => "stopped",
                    _ => "failed",
                };
                if how == "failed" {
                    let words = turn.get("error").and_then(|e| e.str("message")).unwrap_or("The turn failed.").to_owned();
                    self.note("bad", &words);
                }
                self.end(how);
            }
            "thread/tokenUsage/updated" => {
                let usage = params.get("tokenUsage").cloned().unwrap_or_default();
                // The last request's, not the total, fills the window.
                let used = usage.get("last").and_then(|l| l.num("totalTokens").or_else(|| l.num("inputTokens"))).unwrap_or(0.0);
                if let Some(of) = usage.num("modelContextWindow") {
                    self.events.push(Event::State(J::obj().with("context", J::obj().with("used", used).with("of", of))));
                }
            }
            "error" => {
                let words = params.get("error").and_then(|e| e.str("message")).unwrap_or("Codex reported an error.").to_owned();
                self.note("bad", &words);
            }
            _ => {}
        }
    }

    fn item(&mut self, item: J, done: bool) {
        let id = item.str("id").unwrap_or_default().to_owned();
        let open = !done;
        let out = match item.str("type").unwrap_or_default() {
            "userMessage" => {
                if let Some(client) = item.str("clientId")
                    && let Some((our, started)) = self.sent.get_mut(client)
                    && !*started
                {
                    *started = true;
                    let our = our.clone();
                    self.events.push(Event::Sent(our));
                }
                None
            }
            "agentMessage" => Some(J::obj().with("kind", "text").with("text", item.str("text").unwrap_or_default())),
            "reasoning" => {
                let text = item.arr("summary").iter().filter_map(J::as_str).collect::<Vec<_>>().join("\n");
                Some(J::obj().with("kind", "thought").with("text", text))
            }
            "commandExecution" => {
                let failed = item.str("status") == Some("failed") || item.num("exitCode").is_some_and(|c| c != 0.0);
                let mut step = J::obj()
                    .with("kind", "step")
                    .with("verb", "run")
                    .with("title", if done { "Ran" } else { "Running" })
                    .with("what", item.str("command").unwrap_or_default())
                    .with("state", if !done { "doing" } else if failed { "failed" } else { "done" });
                if done {
                    step.set("out", item.str("aggregatedOutput").unwrap_or_default());
                    if let Some(code) = item.num("exitCode") {
                        step.set("exit", code);
                    }
                    if let Some(ms) = item.num("durationMs") {
                        step.set("ms", ms);
                    }
                } else {
                    step.set("out", "");
                }
                Some(step)
            }
            "fileChange" => {
                let changes = item.arr("changes");
                let paths: Vec<String> = changes.iter().filter_map(|c| c.str("path")).map(|p| p.strip_prefix(&self.folder).map(|r| r.trim_start_matches('/')).unwrap_or(p).to_owned()).collect();
                let mut diff = String::new();
                let (mut add, mut del) = (0, 0);
                for (change, path) in changes.iter().zip(&paths) {
                    // Codex's diffs have no headers of their own.
                    diff += &format!("--- a/{path}\n+++ b/{path}\n");
                    for line in change.str("diff").unwrap_or_default().lines() {
                        add += usize::from(line.starts_with('+') && !line.starts_with("+++"));
                        del += usize::from(line.starts_with('-') && !line.starts_with("---"));
                        diff += line;
                        diff.push('\n');
                    }
                }
                let state = match (done, item.str("status")) {
                    (false, _) => "doing",
                    (true, Some("failed")) => "failed",
                    (true, Some("declined")) => "refused",
                    _ => "done",
                };
                Some(J::obj().with("kind", "step").with("verb", "edit").with("title", if done { "Edited" } else { "Editing" }).with("what", paths.join(", ")).with("state", state).with("add", add).with("del", del).with("diff", diff))
            }
            "mcpToolCall" | "dynamicToolCall" => Some(
                J::obj()
                    .with("kind", "step")
                    .with("verb", "tool")
                    .with("title", if done { "Called" } else { "Calling" })
                    .with("what", format!("{} · {}", item.str("server").or_else(|| item.str("namespace")).unwrap_or_default(), item.str("tool").unwrap_or_default()))
                    .with("state", if done { "done" } else { "doing" }),
            ),
            "webSearch" => Some(J::obj().with("kind", "step").with("verb", "fetch").with("title", if done { "Searched the web" } else { "Searching the web" }).with("what", item.str("query").unwrap_or_default()).with("state", if done { "done" } else { "doing" })),
            "contextCompaction" if done => Some(J::obj().with("kind", "note").with("tone", "plain").with("text", "Context compacted.")),
            _ => None,
        };
        let Some(mut out) = out else { return };
        out.set("id", id.as_str());
        if open && matches!(out.str("kind"), Some("text" | "thought")) {
            out.set("open", true);
        }
        let out = J::Obj([vec![("id".to_owned(), J::Str(id.clone()))], out.members().iter().filter(|(k, _)| k != "id").cloned().collect()].concat());
        self.items.insert(id, out.clone());
        self.events.push(Event::Set(out));
    }

    /// Codex asks: a card for the person, or an answer it is given at once.
    fn asked(&mut self, id: &J, method: &str, params: J) {
        let key = format!("ask-{}", match id { J::Num(n) => n.to_string(), J::Str(s) => s.clone(), _ => "0".into() });
        let mut item = J::obj().with("id", key.as_str()).with("kind", "ask").with("state", "open");
        if let Some(step) = params.str("itemId") {
            item.set("step", step);
        }
        match method {
            "item/commandExecution/requestApproval" => {
                let command = params.str("command").unwrap_or_default().to_owned();
                item.set("of", "allow");
                item.set("title", "Run this command?");
                if command.is_empty() {
                    item.set("partial", super::PARTIAL);
                } else {
                    item.set("code", command.as_str());
                }
                if let Some(why) = params.str("reason") {
                    item.set("why", why);
                }
                // Codex keeps a session answer for this exact command only.
                let choices = vec![
                    J::obj().with("id", "allow").with("name", "Allow").with("main", true),
                    J::obj()
                        .with("id", "always")
                        .with("name", if command.chars().count() <= 40 { format!("Always allow {command} in this chat") } else { "Always allow this command in this chat".to_owned() })
                        .with("about", command.as_str())
                        .with("standing", true),
                    J::obj().with("id", "deny").with("name", "Don’t Allow").with("no", true),
                ];
                item.set("choices", J::Arr(choices));
            }
            "item/fileChange/requestApproval" => {
                let change = params.str("itemId").and_then(|i| self.items.get(i)).cloned().unwrap_or_default();
                item.set("of", "allow");
                item.set("title", "Make these edits?");
                if let Some(what) = change.str("what") {
                    item.set("what", what);
                }
                match change.str("diff").filter(|d| !d.is_empty()) {
                    Some(diff) => {
                        item.set("code", diff);
                        item.set("diff", diff);
                    }
                    // Codex names the change by its item only.
                    None => item.set("partial", super::PARTIAL),
                }
                if let Some(why) = params.str("reason") {
                    item.set("why", why);
                }
                let choices = vec![
                    J::obj().with("id", "allow").with("name", "Allow").with("main", true),
                    J::obj().with("id", "always").with("name", "Allow these edits for the rest of this chat").with("standing", true),
                    J::obj().with("id", "deny").with("name", "Don’t Allow").with("no", true),
                ];
                item.set("choices", J::Arr(choices));
            }
            "item/tool/requestUserInput" => {
                let questions: Vec<J> = params
                    .arr("questions")
                    .iter()
                    .map(|q| {
                        let choices: Vec<J> = q.arr("options").iter().map(|o| J::obj().with("id", o.str("label").unwrap_or_default()).with("name", o.str("label").unwrap_or_default()).with("about", o.str("description").unwrap_or_default())).collect();
                        J::obj().with("id", q.str("id").unwrap_or_default()).with("title", q.str("question").or_else(|| q.str("header")).unwrap_or_default()).with("own", q.flag("isOther")).with("choices", J::Arr(choices))
                    })
                    .collect();
                item.set("of", "choose");
                item.set("title", questions.first().and_then(|q| q.str("title")).unwrap_or("A question"));
                item.set("questions", J::Arr(questions));
            }
            "mcpServer/elicitation/request" => {
                self.reply(id, J::obj().with("action", "decline"));
                return;
            }
            _ => {
                // Never left waiting (t3.md, trap 9).
                let error = J::obj().with("code", -32000.0).with("message", format!("Moonship does not answer {method}"));
                if let Some(p) = self.process.as_mut() {
                    p.say(&J::obj().with("id", id.clone()).with("error", error).text());
                }
                return;
            }
        }
        self.asks.insert(key, Ask { request: id.clone(), kind: method.to_owned(), input: params, item: item.clone() });
        self.events.push(Event::Set(item));
    }

    fn end(&mut self, how: &'static str) {
        if !self.working {
            return;
        }
        if let Some(p) = self.process.as_mut() {
            p.turn(false);
        }
        self.working = false;
        self.stopping = false;
        self.turn = None;
        // A request open when the turn is done stays, for work in the
        // background; a turn stopped or failed declines what it asked, so
        // that nothing waits.
        if how != "done" {
            for (_, ask) in std::mem::take(&mut self.asks) {
                self.reply(&ask.request, J::obj().with("decision", "decline"));
                self.events.push(Event::Set(ask.item.with("state", "gone")));
            }
        }
        self.events.push(Event::Ended(how));
    }

    fn lost(&mut self) {
        let Some(process) = self.process.take() else { return };
        self.ready = false;
        self.booted = None;
        self.held.clear();
        for (_, (item, started)) in std::mem::take(&mut self.sent) {
            if !started {
                self.events.push(Event::Unsure(item));
            }
        }
        if self.working {
            let said = String::from_utf8_lossy(&process.said).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned();
            let mut words = format!("Codex ended unexpectedly ({}).", process.exit_words());
            if !said.is_empty() {
                words = format!("{words} It said: {said}");
            }
            self.note("bad", &words);
            self.end("failed");
        }
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
    }

    fn input(message: &Message) -> J {
        let mut input = Vec::new();
        let mut text = message.text.to_owned();
        for file in message.files {
            let path = file.str("path").unwrap_or_default();
            if file.str("type").is_some_and(|t| t.starts_with("image/"))
                && let Ok(bytes) = std::fs::read(path)
            {
                let url = format!("data:{};base64,{}", file.str("type").unwrap_or_default(), crate::resume::encoded(&bytes));
                input.push(J::obj().with("type", "image").with("url", url));
                continue;
            }
            text += &format!("\n\n[Attached file: {path}]");
        }
        input.push(J::obj().with("type", "text").with("text", text));
        J::Arr(input)
    }
}

impl Driver for Codex {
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
        self.start()?;
        let uuid = super::claude::uuid_of(message.key);
        self.sent.insert(uuid.clone(), (message.id.to_owned(), false));
        let input = Self::input(message);
        if message.steer {
            let turn = self.turn.clone().ok_or("Codex has no turn to read it in.")?;
            let params = J::obj().with("threadId", self.thread.as_str()).with("expectedTurnId", turn).with("input", input).with("clientUserMessageId", uuid);
            self.call("turn/steer", params, "steer", false);
            return Ok(false);
        }
        let mut params = J::obj().with("threadId", self.thread.as_str()).with("input", input).with("clientUserMessageId", uuid);
        if let Some(model) = &self.model {
            params.set("model", model.as_str());
        }
        if let Some(effort) = &self.effort {
            params.set("effort", effort.as_str());
        }
        if let Some((approval, _)) = self.mode.as_deref().and_then(mode_of) {
            params.set("approvalPolicy", approval);
        }
        self.call("turn/start", params, "turn", false);
        self.working = true;
        if let Some(p) = self.process.as_mut() {
            p.turn(true);
        }
        Ok(true)
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let id = ask.str("id").unwrap_or_default();
        let info = self.asks.remove(id).ok_or("Codex no longer waits for this.")?;
        let result = if info.kind == "item/tool/requestUserInput" {
            let mut answers = J::obj();
            for (question, values) in answer.get("answers").map(J::members).unwrap_or_default() {
                answers.set(question, J::obj().with("answers", values.clone()));
            }
            J::obj().with("answers", answers)
        } else {
            let decision = match answer.str("choice") {
                Some("allow") => "accept",
                Some("always") => "acceptForSession",
                _ => "decline",
            };
            J::obj().with("decision", decision)
        };
        self.reply(&info.request, result);
        // "Don't, do this instead": the words go to the turn as a message.
        let mut told = false;
        if let (Some(words), Some(turn)) = (answer.str("words").filter(|w| !w.trim().is_empty()), self.turn.clone()) {
            told = true;
            let input = J::Arr(vec![J::obj().with("type", "text").with("text", words)]);
            self.call("turn/steer", J::obj().with("threadId", self.thread.as_str()).with("expectedTurnId", turn).with("input", input), "steer", false);
        }
        let _ = info.input;
        Ok(told)
    }

    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if !self.working {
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
        if let Some(turn) = self.turn.clone() {
            self.call("turn/interrupt", J::obj().with("threadId", self.thread.as_str()).with("turnId", turn), "interrupt", false);
        }
        Ok(())
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        let value = value.as_str().ok_or("Choose one of the choices.")?.to_owned();
        match id {
            "model" => self.model = Some(value),
            "effort" => self.effort = Some(value),
            "mode" => self.mode = Some(value).filter(|m| m != "settings"),
            _ => return Err("Codex has no such option.".into()),
        }
        // Codex takes them with the next turn.
        self.events.push(Event::State(J::obj().with("options", self.options())));
        Ok(())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("Send a message once the limit resets.".into())
    }

    fn control(&mut self, what: &str, _request: &J) -> Result<(), String> {
        match what {
            "compact" if !self.working => {
                self.start()?;
                self.call("thread/compact/start", J::obj().with("threadId", self.thread.as_str()), "compact", false);
                Ok(())
            }
            "compact" => Err("Compact once it is quiet.".into()),
            _ => Err("Codex does not do that here yet.".into()),
        }
    }

    fn end(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.end();
        }
    }

    fn busy(&self) -> bool {
        self.working || (self.process.is_some() && !self.ready)
    }

    fn rest(&mut self) -> bool {
        let Some(mut process) = self.process.take() else { return false };
        process.rest();
        self.ready = false;
        self.sent.clear();
        true
    }

    fn terminal(&mut self) -> Result<std::process::Command, String> {
        if self.working {
            return Err("Codex is working: stop it first.".into());
        }
        if let Some(mut process) = self.process.take() {
            process.rest();
        }
        self.ready = false;
        let path = crate::agents::Agent::Codex.program().ok_or("Codex is not installed on this computer.")?;
        let mut command = crate::agents::command(&path);
        if !self.thread.is_empty() {
            command.args(["resume", &self.thread]);
        }
        command.current_dir(&self.folder).env(super::process::MARK, format!("{}/terminal", self.chat)).env_remove("OSC7577_TOKEN");
        Ok(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_without_headers_gets_them_and_its_counts() {
        let mut codex = Codex::new("c", "/w", "t", None, None, None);
        let item = J::parse(r#"{"type":"fileChange","id":"f1","status":"completed","changes":[{"path":"/w/src/a.rs","kind":{"type":"update"},"diff":"@@ -1 +1 @@\n-a\n+b\n+c"}]}"#).unwrap();
        codex.item(item, true);
        let Event::Set(step) = codex.events.pop().unwrap() else { panic!() };
        assert_eq!(step.str("diff"), Some("--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-a\n+b\n+c\n"));
        assert_eq!((step.num("add"), step.num("del")), (Some(2.0), Some(1.0)));
        assert_eq!(step.str("id"), Some("f1"));
    }
}
