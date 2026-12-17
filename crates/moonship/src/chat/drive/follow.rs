//! A conversation that goes on in a Terminal, shown as a chat without
//! stopping it: Claude Code's own program runs there as it did; this reads
//! the conversation from Claude's transcript as it grows, and the
//! Terminal's Status from the Core. Stop is one Esc into the Terminal; a
//! message is pasted into its prompt, as a person would, once what is typed
//! there is put aside; an approval is answered with the number of its
//! answer on the screen. Nothing of it is kept: it ends a minute after its
//! last client, or once the Terminal, its conversation or its program is
//! gone.
use super::prompt::{self, Menu};
use super::transcript::Transcript;
use super::{Driver, Event, Message};
use crate::chat::js::J;
use crate::wire::{Reply, Request};
use std::collections::VecDeque;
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
/// How often the screen is looked at while a message is typed.
const STEP: Duration = Duration::from_millis(50);
/// How long Claude Code may take to put what is typed aside, and to show a
/// paste.
const SHOWS: Duration = Duration::from_secs(2);
/// How long a message typed may take to reach the transcript before it is
/// told unsure.
const LANDS: Duration = Duration::from_secs(20);

/// A client's message on its way into the Terminal.
#[derive(Debug)]
struct Out {
    id: String,
    key: String,
    text: String,
    files: Vec<J>,
    /// What is pasted: the text, and the files' paths.
    words: String,
    step: Step,
    /// When the step is looked at next, and until when it may take.
    at: Instant,
    until: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// Held while the Terminal asks something.
    Waits,
    /// What was typed there is being put aside.
    Stashes,
    /// Pasted; Return once the prompt shows it.
    Pastes,
    /// Return pressed: the transcript tells when Claude has it.
    Lands,
}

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
    out: VecDeque<Out>,
    /// The answers of what the Terminal asks, as its screen showed them
    /// for the card, and until when they are looked for.
    menu: Option<Menu>,
    looking: Option<Instant>,
    /// The card a client answered: not made again while the Status still
    /// asks.
    answered: Option<String>,
    lands: Duration,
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
            out: VecDeque::new(),
            menu: None,
            looking: None,
            answered: None,
            lands: std::env::var("MOONSHIP_FOLLOW_LANDS_MS").ok().and_then(|ms| ms.parse().ok()).map_or(LANDS, Duration::from_millis),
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
        // Blocked but for a sign-in: it asks the person something.
        let asks = told.status == "blocked" && told.kind != "auth";
        // A card answered there ends before what came after it is read; one
        // that Stop's Esc refused goes with its turn.
        if !asks {
            self.answered = None;
            self.menu = None;
            self.looking = None;
            if let Some(card) = self.card.take() {
                let ended = if self.stopped.is_some() && self.stopped.as_deref() == card.str("turn") {
                    card.with("state", "gone")
                } else {
                    card.with("state", "answered").with("answer", J::obj().with("by", "Terminal"))
                };
                self.events.push(Event::Set(ended));
            }
        }
        if told.session != self.told.session {
            if !self.told.session.is_empty() {
                // What the old conversation said last is read before the new one.
                self.grow();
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
        self.told = told;
        if !matches!(self.told.status.as_str(), "working" | "blocked") {
            self.stopped = None;
        }
        self.grow();
        if asks && self.card.is_none() {
            self.ask_card();
        }
        self.tell_state();
    }

    /// The card of what the Terminal asks: from the tool Claude asked for,
    /// as a chat's card shows it, else in the Status's words. An approval
    /// has the answers its screen shows, once they are read whole; anything
    /// else is answered in the Terminal.
    fn ask_card(&mut self) {
        self.asked += 1;
        let mut card = J::obj().with("kind", "ask").with("state", "open");
        // Claude Code writes the tool it asks for down once it is answered:
        // the screen and the Status tell what it is until then.
        let approval = self.told.kind == "permission" || (self.told.kind.is_empty() && !self.reader.asked().is_some_and(|(_, name, _)| matches!(name.as_str(), "AskUserQuestion" | "ExitPlanMode")));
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
                let what = self.told.message.strip_prefix("approve ").or_else(|| self.told.message.strip_prefix("answer: ")).unwrap_or(&self.told.message);
                if !what.is_empty() {
                    card.set("what", what);
                }
            }
        }
        if card.str("id").is_some() && card.str("id") == self.answered.as_deref() {
            return;
        }
        if let Some(turn) = self.reader.turn() {
            card.set("turn", turn);
        }
        card.set("choices", J::Arr(Vec::new()));
        card.set("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
        self.menu = None;
        self.looking = approval.then(|| Instant::now() + SHOWS);
        self.look();
    }

    /// The answers of the approval asked, off the screen: plain yes and
    /// no, and those that allow more, whole; once all of them are read.
    fn look(&mut self) {
        let (Some(card), Some(until)) = (self.card.as_ref(), self.looking) else { return };
        if Instant::now() > until {
            self.looking = None;
            return;
        }
        let Some(menu) = self.screen().ok().as_ref().and_then(prompt::menu) else { return };
        let mut choices = Vec::new();
        for (number, words) in &menu.answers {
            let id = number.to_string();
            match words.as_deref() {
                Some("Yes") => choices.push(J::obj().with("id", id).with("name", "Allow").with("main", true)),
                Some("No") => choices.push(J::obj().with("id", id).with("name", "Don’t Allow").with("no", true)),
                Some(words) if words.starts_with("Yes, ") => choices.push(J::obj().with("id", id).with("name", words).with("standing", true)),
                _ => {}
            }
        }
        self.looking = None;
        if !choices.iter().any(|c| c.flag("main")) {
            return;
        }
        let mut card = card.clone().with("choices", J::Arr(choices));
        // Its own words, where the card has none of the tool's.
        if card.str("title") == Some("Claude Code asks something in the Terminal.") {
            card.set("title", menu.question.as_str());
        }
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
        self.menu = Some(menu);
    }

    /// The Terminal's screen as it is now.
    fn screen(&self) -> Result<vt::Screen, String> {
        crate::screen_of(&self.terminal.to_string())
    }

    /// Writes into the Terminal, as keys typed there.
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.core.is_none() {
            self.core = core();
        }
        let core = self.core.as_mut().ok_or("Moonship's Core cannot be reached.")?;
        match crate::cli::exchange(core, &Request::Write { id: self.terminal, bytes: bytes.to_vec() }) {
            Ok(Reply::Failed { reason }) => Err(reason),
            Ok(_) => Ok(()),
            Err(e) => {
                self.core = None;
                Err(e.to_string())
            }
        }
    }

    /// The message being typed, a step on: put aside what the person typed
    /// there, paste, Return once the prompt shows it, then wait for the
    /// transcript to have it.
    fn typing(&mut self, now: Instant) {
        let Some(out) = self.out.front() else { return };
        if now < out.at {
            return;
        }
        let (step, until) = (out.step, out.until);
        if step == Step::Lands {
            // Claude did not write it down in time: it may have it.
            let id = out.id.clone();
            self.events.push(Event::Unsure(id));
            self.next_out(now);
            return;
        }
        // Held while it asks: the answer is the person's.
        if step == Step::Waits && self.told.status == "blocked" {
            self.out[0].at = now + EVERY;
            return;
        }
        let Ok(screen) = self.screen() else {
            self.out[0].at = now + EVERY;
            return;
        };
        let Some(shown) = prompt::prompt(&screen) else {
            return self.fail("The Terminal shows something else now.", now);
        };
        let out = &self.out[0];
        let words = out.words.clone();
        let result = match step {
            Step::Waits if !shown.draft.is_empty() => {
                if shown.stashed {
                    return self.fail("There is unsent text in the Terminal's own prompt.", now);
                }
                self.write(b"\x13").map(|()| (Step::Stashes, now + SHOWS))
            }
            Step::Waits | Step::Stashes if shown.draft.is_empty() => {
                let paste = format!("\x1b[200~{words}\x1b[201~");
                self.write(paste.as_bytes()).map(|()| (Step::Pastes, now + SHOWS))
            }
            Step::Stashes if now >= until => return self.fail("There is unsent text in the Terminal's own prompt.", now),
            Step::Pastes if shows(&shown.draft, &words) => {
                let id = out.id.clone();
                // Return as a write of its own, once the paste is in.
                self.write(b"\r").map(|()| {
                    self.reader.expect(&words, &id);
                    (Step::Lands, now + self.lands)
                })
            }
            Step::Pastes if now >= until => return self.fail("The Terminal did not take the message.", now),
            _ => Ok((step, until)),
        };
        match result {
            Ok((step, until)) => {
                let out = &mut self.out[0];
                out.step = step;
                out.until = until;
                out.at = if step == Step::Lands { until } else { now + STEP };
            }
            Err(_) => self.fail("The Terminal could not be written to.", now),
        }
    }

    /// The message being typed did not go: its item says why.
    fn fail(&mut self, why: &str, now: Instant) {
        let Some(out) = self.out.front() else { return };
        let item = J::obj()
            .with("id", out.id.as_str())
            .with("kind", "user")
            .with("text", out.text.as_str())
            .with("files", J::Arr(out.files.clone()))
            .with("key", out.key.as_str())
            .with("state", "failed")
            .with("why", why);
        self.events.push(Event::Set(item));
        self.next_out(now);
    }

    fn next_out(&mut self, now: Instant) {
        self.out.pop_front();
        if let Some(next) = self.out.front_mut() {
            next.at = now;
        }
    }

    /// The message typed last is in the transcript: the next is typed.
    fn landed(&mut self, now: Instant) {
        let Some(out) = self.out.front().filter(|o| o.step == Step::Lands) else { return };
        if self.events.iter().any(|e| matches!(e, Event::Sent(id) if *id == out.id)) {
            self.next_out(now);
        }
    }

    fn tell_state(&mut self) {
        // Stop only while Claude Code works there.
        let mut can = vec![J::from("images"), J::from("queue"), J::from("steer")];
        if matches!(self.told.status.as_str(), "working" | "blocked") {
            can.push(J::from("stop"));
        }
        // The Status tells whether it works, with or without a turn in the
        // transcript: a compaction, a long hook, the moment after Return.
        let phase = match self.told.status.as_str() {
            "working" => "working",
            "blocked" => "asking",
            _ => "quiet",
        };
        let mut state = J::obj().with("follows", true).with("form", "chat").with("phase", phase).with("can", J::Arr(can));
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
        let typing = self.out.front().map(|o| o.at);
        let polling = match self.alone {
            Some(since) => since + ALONE,
            None => self.next,
        };
        [Some(polling), typing].into_iter().flatten().min()
    }

    fn tick(&mut self, now: Instant) {
        if self.alone.is_some_and(|since| now >= since + ALONE) && self.out.is_empty() {
            self.over = true;
            return;
        }
        self.typing(now);
        if (self.clients == 0 && self.out.is_empty()) || now < self.next {
            return;
        }
        self.next = now + EVERY;
        if self.core.is_none() {
            self.core = core();
        }
        let Some(core) = self.core.as_mut() else { return };
        match ask(core, self.terminal) {
            Ok(Ok(told)) => {
                self.heard(told);
                self.landed(now);
                self.look();
            }
            // The Terminal, its conversation or its program is gone.
            Ok(Err(_)) => self.over = true,
            // The Core went, as for an update: the next is asked.
            Err(_) => self.core = None,
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Typed into the Terminal, one message at a time; the files as their
    /// paths. The turn is the transcript's.
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        let mut words = message.text.trim_end().to_owned();
        for path in message.files.iter().filter_map(|f| f.str("path")) {
            if !words.is_empty() {
                words.push('\n');
            }
            words.push_str(path);
        }
        let now = Instant::now();
        let at = if self.out.is_empty() { now } else { now + LANDS };
        self.out.push_back(Out { id: message.id.to_owned(), key: message.key.to_owned(), text: message.text.to_owned(), files: message.files.to_vec(), words, step: Step::Waits, at, until: now });
        Ok(false)
    }

    /// The number of the answer, pressed once the screen still shows the
    /// same question with the same answers.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<(), String> {
        let menu = self.menu.clone().filter(|_| self.card.as_ref().and_then(|c| c.str("id")) == ask.str("id")).ok_or("Answer it in the Terminal.")?;
        let number: u32 = answer.str("choice").and_then(|c| c.parse().ok()).ok_or("That is not one of the choices.")?;
        if prompt::menu(&self.screen()?).as_ref() != Some(&menu) || !menu.answers.iter().any(|(n, _)| *n == number) {
            return Err("The Terminal asks something else now.".into());
        }
        self.write(number.to_string().as_bytes())?;
        self.answered = self.card.take().and_then(|c| c.str("id").map(str::to_owned));
        self.menu = None;
        Ok(())
    }

    /// One Esc into the Terminal, as a person stops Claude Code there; never
    /// a second in the same turn.
    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if hard {
            return Err("Claude Code in a Terminal is stopped with Esc only.".into());
        }
        // It stopped already: nothing to press.
        if !matches!(self.told.status.as_str(), "working" | "blocked") {
            return Ok(());
        }
        let turn = self.reader.turn().unwrap_or_default();
        if self.stopped.as_deref() == Some(turn.as_str()) {
            return Ok(());
        }
        self.write(b"\x1b")?;
        self.stopped = Some(turn);
        Ok(())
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

/// Whether the prompt shows what was pasted: its beginning, or Claude
/// Code's short form of a long paste.
fn shows(draft: &str, words: &str) -> bool {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let begins: String = squash(words).chars().take(40).collect();
    draft.contains("[Pasted text #") || squash(draft).starts_with(&begins)
}
