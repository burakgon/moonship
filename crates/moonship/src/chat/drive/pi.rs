//! Pi over its own RPC: `pi --mode rpc`, JSON lines both ways (t3.md 2.5,
//! orca.md 2.4). Pi asks no approvals of its own: its tools run as its
//! settings let them, and no mode is shown that Pi does not enforce.
//!
//! Not offered yet: no model was left on this Mac to run a real turn with.
//! Set `PROVEN` once one has; until then `--unproven` starts it, for tests.

use super::process::Process;
use super::{Driver, Event, Message};
use crate::chat::js::J;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const PROVEN: bool = false;

#[derive(Debug)]
pub struct Pi {
    chat: String,
    folder: String,
    /// Pi's session file: its own name of the conversation.
    session: String,
    process: Option<Process>,
    next: u64,
    events: Vec<Event>,
    working: bool,
    stopping: bool,
    message: Option<(String, bool)>,
    text: Option<(String, String)>,
    parts: u64,
    steps: HashMap<String, J>,
    notes: u64,
}

impl Pi {
    pub fn new(chat: &str, folder: &str, session: &str) -> Pi {
        Pi {
            chat: chat.to_owned(),
            folder: folder.to_owned(),
            session: session.to_owned(),
            process: None,
            next: 0,
            events: Vec::new(),
            working: false,
            stopping: false,
            message: None,
            text: None,
            parts: 0,
            steps: HashMap::new(),
            notes: 0,
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.process.is_some() {
            return Ok(());
        }
        let path = crate::agents::Agent::Pi.program().ok_or("Pi is not installed on this computer.")?;
        let mut command = crate::agents::command(&path);
        command.args(["--mode", "rpc"]);
        if !self.session.is_empty() {
            command.args(["--session", &self.session]);
        }
        command.current_dir(&self.folder).env("PWD", &self.folder);
        self.process = Some(Process::start(command, &self.chat).map_err(|e| format!("Pi did not start ({e})."))?);
        self.say(J::obj().with("type", "get_state"));
        self.events.push(Event::State(J::obj().with("can", J::Arr(["images", "steer", "queue", "stop"].map(J::from).to_vec()))));
        Ok(())
    }

    fn say(&mut self, mut line: J) {
        self.next += 1;
        line.set("id", format!("m{}", self.next));
        if let Some(p) = self.process.as_mut() {
            p.say(&line.text());
        }
    }

    fn note(&mut self, tone: &str, text: &str) {
        self.notes += 1;
        let id = format!("note-{}-{}", self.notes, &crate::chat::journal_id()[..8]);
        self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", tone).with("text", text)));
    }

    fn close_words(&mut self) {
        if let Some((id, all)) = self.text.take() {
            self.events.push(Event::Set(J::obj().with("id", id).with("kind", "text").with("text", all)));
        }
    }

    fn line(&mut self, line: &str) {
        let Some(event) = J::parse(line) else { return };
        match event.str("type").unwrap_or_default() {
            "response" => {
                if event.str("command") == Some("get_state") {
                    let file = event.get("data").and_then(|d| d.str("sessionFile")).unwrap_or_default().to_owned();
                    if !file.is_empty() && file != self.session {
                        self.session = file;
                        self.events.push(Event::Session(self.session.clone()));
                    }
                } else if event.str("command") == Some("prompt") && event.get("success") == Some(&J::Bool(false)) {
                    let why = event.str("error").unwrap_or("Pi did not take the message.").to_owned();
                    self.note("bad", &why);
                    self.end("failed");
                }
            }
            "agent_start" => {
                if let Some((id, sent)) = self.message.as_mut()
                    && !*sent
                {
                    *sent = true;
                    let id = id.clone();
                    self.events.push(Event::Sent(id));
                }
            }
            "message_update" => {
                let inner = event.get("assistantMessageEvent").cloned().unwrap_or_default();
                if inner.str("type") == Some("text_delta") {
                    let delta = inner.str("delta").unwrap_or_default().to_owned();
                    if self.text.is_none() {
                        self.parts += 1;
                        let id = format!("pi-{}-{}", std::process::id(), self.parts);
                        self.events.push(Event::Set(J::obj().with("id", id.as_str()).with("kind", "text").with("text", "").with("open", true)));
                        self.text = Some((id, String::new()));
                    }
                    if let Some((id, all)) = self.text.as_mut() {
                        all.push_str(&delta);
                        let id = id.clone();
                        self.events.push(Event::Grow { id, field: "text", text: delta });
                    }
                }
            }
            "tool_execution_start" | "tool_execution_end" => {
                self.close_words();
                let id = event.str("toolCallId").unwrap_or_default().to_owned();
                let done = event.str("type") == Some("tool_execution_end");
                let tool = event.str("toolName").unwrap_or_default().to_owned();
                let args = event.get("args").cloned().unwrap_or_default();
                let (verb, doing, past) = match tool.as_str() {
                    "bash" => ("run", "Running", "Ran"),
                    "read" => ("read", "Reading", "Read"),
                    "edit" | "write" => ("edit", "Editing", "Edited"),
                    "grep" | "find" | "ls" => ("search", "Searching", "Searched"),
                    _ => ("tool", "Using", "Used"),
                };
                let mut step = self.steps.get(&id).cloned().unwrap_or_else(|| {
                    let what = args.str("command").or_else(|| args.str("path")).or_else(|| args.str("pattern")).unwrap_or(&tool).to_owned();
                    J::obj().with("id", id.as_str()).with("kind", "step").with("verb", verb).with("what", what)
                });
                step.set("title", if done { past } else { doing });
                step.set("state", if !done { "doing" } else if event.flag("isError") { "failed" } else { "done" });
                if done {
                    let out = event.get("result").and_then(|r| r.arr("content").first().and_then(|c| c.str("text")).map(str::to_owned)).unwrap_or_default();
                    step.set("out", out);
                    if let Some(patch) = event.get("result").and_then(|r| r.get("details")).and_then(|d| d.str("patch")) {
                        step.set("diff", patch);
                    }
                }
                self.steps.insert(id, step.clone());
                self.events.push(Event::Set(step));
            }
            "agent_end" => {
                self.close_words();
                let how = if self.stopping { "stopped" } else { "done" };
                self.end(how);
            }
            _ => {}
        }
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
        self.message = None;
        self.steps.clear();
        self.close_words();
        self.events.push(Event::Ended(how));
    }

    fn lost(&mut self) {
        let Some(process) = self.process.take() else { return };
        if let Some((id, false)) = self.message.clone() {
            self.events.push(Event::Unsure(id));
        }
        if self.working {
            if !self.stopping {
                self.note("bad", &format!("Pi ended unexpectedly ({}).", process.exit_words()));
            }
            let how = if self.stopping { "stopped" } else { "failed" };
            self.end(how);
        }
    }
}

impl Driver for Pi {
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
        self.process.as_ref().and_then(Process::closed).map(|_| Instant::now() + Duration::from_millis(20))
    }

    fn tick(&mut self, _now: Instant) {
        if self.process.as_mut().is_some_and(Process::gone) {
            self.lost();
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn send(&mut self, message: &Message) -> Result<bool, String> {
        self.start()?;
        let mut line = J::obj().with("type", "prompt").with("message", message.text);
        let images: Vec<J> = message
            .files
            .iter()
            .filter(|f| f.str("type").is_some_and(|t| t.starts_with("image/")))
            .filter_map(|f| Some(J::obj().with("type", "image").with("mimeType", f.str("type")?).with("data", crate::resume::encoded(&std::fs::read(f.str("path")?).ok()?))))
            .collect();
        if !images.is_empty() {
            line.set("images", J::Arr(images));
        }
        if message.steer {
            line.set("streamingBehavior", "steer");
        } else {
            self.working = true;
            self.message = Some((message.id.to_owned(), false));
        if let Some(p) = self.process.as_mut() {
            p.turn(true);
        }
        }
        self.say(line);
        Ok(!message.steer)
    }

    fn answer(&mut self, _ask: &J, _answer: &J) -> Result<(), String> {
        Err("Pi asks nothing here.".into())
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
        } else {
            // Abort leaves queued steers for Pi's next prompt (t3.md 2.5).
            self.say(J::obj().with("type", "clear_queue"));
            self.say(J::obj().with("type", "abort"));
        }
        Ok(())
    }

    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Err("Pi has no such option here.".into())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("Pi does not do that here.".into())
    }

    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Err("Pi does not do that here yet.".into())
    }

    fn end(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.end();
        }
    }

    fn busy(&self) -> bool {
        self.working
    }

    fn rest(&mut self) -> bool {
        let Some(mut process) = self.process.take() else { return false };
        process.rest();
        true
    }
}
