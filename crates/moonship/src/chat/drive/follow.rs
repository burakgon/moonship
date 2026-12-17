//! A conversation that goes on in a Terminal, shown as a chat without
//! stopping it: Claude Code's own program runs there as it did; this reads
//! the conversation from Claude's transcript as it grows, and the
//! Terminal's Status from the Core. Stop is one Esc into the Terminal.
//! Nothing of it is kept: it ends a minute after its last client, or once
//! the Terminal, its conversation or its program is gone.
use super::transcript::Transcript;
use super::{Driver, Event, Message};
use crate::chat::js::J;
use crate::wire::{Reply, Request};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How often the transcript and the Core are looked at while a client is
/// there.
const EVERY: Duration = Duration::from_millis(250);
/// How long it waits for a client once the last has gone.
const ALONE: Duration = Duration::from_secs(60);
/// Of a long conversation, how much of its end keeps the steps' outputs
/// and diffs.
const KEPT: u64 = 16 << 20;
/// The most read of the transcript at once.
const CHUNK: usize = 4 << 20;

/// What the Terminal's program does, as the Core tells it.
#[derive(Debug, Default, Clone, PartialEq)]
struct Told {
    session: String,
    folder: String,
    status: String,
    kind: String,
    message: String,
}

#[derive(Debug)]
pub struct Follow {
    terminal: u32,
    core: Option<UnixStream>,
    told: Told,
    /// The transcript, its identity, and how far it is read.
    path: Option<PathBuf>,
    file: Option<u64>,
    read: u64,
    partial: Vec<u8>,
    reader: Transcript,
    events: Vec<Event>,
    next: Instant,
    clients: usize,
    alone: Option<Instant>,
    over: bool,
    /// The turn one Esc was pressed in: never a second.
    stopped: Option<String>,
    /// The card of what the Terminal asks, while it asks.
    card: Option<J>,
    asked: u32,
    state: J,
}

/// The ask of the Core, or why there is none.
fn ask(core: &mut UnixStream, terminal: u32) -> std::io::Result<Result<Told, String>> {
    match crate::cli::exchange(core, &Request::Talk { id: terminal })? {
        Reply::Talk { session, folder, status, kind, message, .. } => Ok(Ok(Told { session, folder, status, kind, message })),
        Reply::Failed { reason } => Ok(Err(reason)),
        _ => Ok(Err("This Moonship cannot show a Terminal's conversation.".into())),
    }
}

fn core() -> Option<UnixStream> {
    let core = crate::cli::connect_running().ok().flatten()?;
    let _ = core.set_read_timeout(Some(Duration::from_secs(2)));
    Some(core)
}

impl Follow {
    /// The conversation in Terminal `terminal`, as the Core tells of it:
    /// `read` reads it.
    pub fn open(terminal: u32) -> Result<Follow, String> {
        let mut core = core().ok_or("Moonship is not running.")?;
        let told = ask(&mut core, terminal).map_err(|e| e.to_string())??;
        Ok(Follow {
            terminal,
            core: Some(core),
            reader: Transcript::new(&told.folder),
            told,
            path: None,
            file: None,
            read: 0,
            partial: Vec::new(),
            events: Vec::new(),
            next: Instant::now(),
            clients: 0,
            alone: Some(Instant::now()),
            over: false,
            stopped: None,
            card: None,
            asked: 0,
            state: J::obj(),
        })
    }

    /// Reads the conversation so far.
    pub fn read(&mut self) {
        let told = std::mem::take(&mut self.told);
        self.heard(told);
        // A turn the transcript leaves open while Claude Code waits has
        // ended.
        if self.reader.running() && !matches!(self.told.status.as_str(), "working" | "blocked") {
            self.reader.finish("done");
            self.events.extend(self.reader.take());
        }
    }

    /// The session, as the chat's head names it.
    pub fn session(&self) -> &str {
        &self.told.session
    }

    pub fn folder(&self) -> &str {
        &self.told.folder
    }

    /// What the Core told: a new conversation is read from its start, the
    /// Status asks or no longer does.
    fn heard(&mut self, told: Told) {
        if told.session != self.told.session {
            if !self.told.session.is_empty() {
                self.reader.finish("done");
                self.events.extend(self.reader.take());
                let id = format!("note-{}", &told.session[..8.min(told.session.len())]);
                self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", "A new conversation began in the Terminal.")));
            }
            let model = self.reader.model.take();
            self.reader = Transcript::new(&told.folder);
            self.reader.model = model;
            self.path = None;
            self.file = None;
            self.read = 0;
            self.partial.clear();
            self.stopped = None;
        }
        // Blocked but for a sign-in: it asks the person something.
        let asks = told.status == "blocked" && told.kind != "auth";
        self.told = told;
        self.grow();
        if asks && self.card.is_none() {
            self.ask_card();
        } else if !asks && let Some(card) = self.card.take() {
            let answered = card.with("state", "answered").with("answer", J::obj().with("by", "Terminal"));
            self.events.push(Event::Set(answered));
        }
        self.tell_state();
    }

    /// The card of what the Terminal asks: from the tool Claude asked for,
    /// as a chat's card shows it, else in the Status's words. It has no
    /// choices: the answer is given in the Terminal.
    fn ask_card(&mut self) {
        self.asked += 1;
        let mut card = J::obj().with("kind", "ask").with("state", "open");
        match self.reader.asked().cloned() {
            Some((step, name, input)) if name == "AskUserQuestion" => {
                let question = input.arr("questions").first().cloned().unwrap_or_default();
                let choices: Vec<&str> = question.arr("options").iter().filter_map(|o| o.str("label")).collect();
                card = card.with("id", format!("ask-{step}")).with("of", "allow").with("title", question.str("question").unwrap_or("Claude Code asks you something."));
                if !choices.is_empty() {
                    card.set("why", choices.join(" · "));
                }
            }
            Some((step, name, input)) => {
                card = super::claude::allow_card(card.with("id", format!("ask-{step}")), &name, &input, None, None, &self.told.folder);
                if name != "ExitPlanMode" {
                    card.set("step", step.as_str());
                }
                if matches!(name.as_str(), "Edit" | "MultiEdit" | "Write")
                    && let Some(code) = card.str("code").map(str::to_owned)
                {
                    card.set("diff", code);
                }
            }
            None => {
                card = card.with("id", format!("ask-{}", self.asked)).with("of", "allow").with("title", "Claude Code asks something in the Terminal.");
                if !self.told.message.is_empty() {
                    card.set("what", self.told.message.as_str());
                }
            }
        }
        if let Some(turn) = self.reader.turn() {
            card.set("turn", turn);
        }
        card.set("choices", J::Arr(Vec::new()));
        card.set("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
    }

    fn tell_state(&mut self) {
        // Until a message can go to the Terminal, Stop is all it can do,
        // while Claude Code works there.
        let can = if matches!(self.told.status.as_str(), "working" | "blocked") { vec![J::from("stop")] } else { Vec::new() };
        let mut state = J::obj().with("follows", true).with("form", "chat").with("can", J::Arr(can));
        if let Some(model) = &self.reader.model {
            let option = J::obj()
                .with("id", "model")
                .with("name", "Model")
                .with("value", model.as_str())
                .with("shown", super::claude::model_name(model))
                .with("locked", true)
                .with("choices", J::Arr(Vec::new()));
            state.set("options", J::Arr(vec![option]));
        }
        if let Some(used) = self.reader.used {
            let of = if used > 200_000.0 { 1_000_000.0 } else { 200_000.0 };
            state.set("context", J::obj().with("used", used).with("of", of));
        }
        if state.text() != self.state.text() {
            self.state = state.clone();
            self.events.push(Event::State(state));
        }
    }

    /// Reads what the transcript has that was not read: anew if another
    /// file took its place or it is shorter.
    fn grow(&mut self) {
        use std::os::unix::fs::MetadataExt;
        if self.path.is_none() {
            self.path = super::claude::transcript(&self.told.session);
        }
        let Some(path) = self.path.clone() else { return };
        let Ok(mut file) = std::fs::File::open(&path) else {
            self.path = None;
            return;
        };
        let Ok(meta) = file.metadata() else { return };
        let identity = meta.ino() ^ (meta.dev() << 32);
        if self.file.is_some_and(|f| f != identity) || meta.len() < self.read {
            let model = self.reader.model.take();
            self.reader = Transcript::new(&self.told.folder);
            self.reader.model = model;
            self.read = 0;
            self.partial.clear();
        }
        self.file = Some(identity);
        if meta.len() == self.read || file.seek(SeekFrom::Start(self.read)).is_err() {
            return;
        }
        let size = meta.len();
        let mut buffer = vec![0u8; CHUNK];
        while self.read < size {
            let Ok(n) = file.read(&mut buffer) else { break };
            if n == 0 {
                break;
            }
            let mut start = 0;
            for end in buffer[..n].iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(at, _)| at) {
                self.reader.lean = self.read + (end as u64) + KEPT < size;
                if self.partial.is_empty() {
                    self.reader.line(&buffer[start..end]);
                } else {
                    self.partial.extend_from_slice(&buffer[start..end]);
                    let line = std::mem::take(&mut self.partial);
                    self.reader.line(&line);
                }
                start = end + 1;
            }
            // A line not yet whole waits for its end.
            self.partial.extend_from_slice(&buffer[start..n]);
            self.read += n as u64;
            self.events.extend(self.reader.take());
        }
    }
}

impl Driver for Follow {
    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn follows(&self) -> bool {
        true
    }

    fn over(&self) -> bool {
        self.over
    }

    fn clients(&mut self, count: usize) {
        if count == self.clients {
            return;
        }
        if count > 0 && self.clients == 0 {
            self.next = Instant::now();
        }
        self.clients = count;
        self.alone = (count == 0).then(Instant::now);
    }

    fn wake(&self) -> Option<Instant> {
        if self.over {
            return Some(Instant::now());
        }
        match self.alone {
            Some(since) => Some(since + ALONE),
            None => Some(self.next),
        }
    }

    fn tick(&mut self, now: Instant) {
        if self.alone.is_some_and(|since| now >= since + ALONE) {
            self.over = true;
            return;
        }
        if self.clients == 0 || now < self.next {
            return;
        }
        self.next = now + EVERY;
        if self.core.is_none() {
            self.core = core();
        }
        let Some(core) = self.core.as_mut() else { return };
        match ask(core, self.terminal) {
            Ok(Ok(told)) => self.heard(told),
            // The Terminal, its conversation or its program is gone.
            Ok(Err(_)) => self.over = true,
            // The Core went, as for an update: the next is asked.
            Err(_) => self.core = None,
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn send(&mut self, _message: &Message) -> Result<bool, String> {
        Err("Write to this conversation in its Terminal.".into())
    }

    fn answer(&mut self, _ask: &J, _answer: &J) -> Result<(), String> {
        Err("Answer it in the Terminal.".into())
    }

    /// One Esc into the Terminal, as a person stops Claude Code there; never
    /// a second in the same turn.
    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if hard {
            return Err("Claude Code in a Terminal is stopped with Esc only.".into());
        }
        if !matches!(self.told.status.as_str(), "working" | "blocked") {
            return Err("Claude Code is not working in the Terminal.".into());
        }
        let turn = self.reader.turn().unwrap_or_default();
        if self.stopped.as_deref() == Some(turn.as_str()) {
            return Ok(());
        }
        let core = self.core.as_mut().ok_or("Moonship's Core cannot be reached.")?;
        match crate::cli::exchange(core, &Request::Write { id: self.terminal, bytes: vec![0x1b] }).map_err(|e| e.to_string())? {
            Reply::Failed { reason } => Err(reason),
            _ => {
                self.stopped = Some(turn);
                Ok(())
            }
        }
    }

    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Err("Choose it in the Terminal.".into())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("Do it in the Terminal.".into())
    }

    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Err("Do it in the Terminal.".into())
    }
}
