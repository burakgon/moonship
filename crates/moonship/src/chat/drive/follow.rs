//! A conversation that goes on in a Terminal, shown as a chat without
//! stopping it: Claude Code's own program runs there as it did; this reads
//! the conversation from Claude's transcript as it grows, and the
//! Terminal's Status from the Core. Stop is one Esc into the Terminal; a
//! message is pasted into its prompt, as a person would, once what is typed
//! there is put aside; an approval is answered with the number of its
//! answer on the screen. Nothing of it is kept: it ends a minute after its
//! last client, or once the Terminal, its conversation or its program is
//! gone, or the Terminal shows another, which has a follower of its own.
use super::asks::{self, Asks};
use super::prompt::{self, Menu};
use super::transcript::{Transcript, unmarked};
use super::{Driver, ELSEWHERE, Event, Message};
use crate::chat::js::J;
use crate::wire::{Reply, Request};
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod asked;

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
/// How long it may take to show a paste with files: it reads the pictures
/// among them first.
const READS: Duration = Duration::from_secs(15);
/// How long a message may stay in the prompt after its Return before it is
/// told unsure.
const LANDS: Duration = Duration::from_secs(20);
/// How long what a message opened in the Terminal in place of its prompt
/// may stand before the chat tells of it.
const DRAWN: Duration = Duration::from_millis(1500);

/// How long the card of a question waits for its dialog: Claude Code draws
/// it right after its Status tells of it.
const HELD: Duration = Duration::from_millis(600);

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
    /// The process the conversation goes on in, and its session.
    pid: i32,
    session: String,
    folder: String,
    status: String,
    kind: String,
    message: String,
    reports: u64,
}

#[derive(Debug)]
pub struct Follow {
    terminal: u32,
    core: Option<UnixStream>,
    told: Told,
    /// The sessions it has followed: another one after each `/clear`.
    served: Vec<String>,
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
    /// The Status report the ask came with: one ask is told from the next
    /// by it, or by a new question on the screen; kept once a client
    /// answered, until it asks no more.
    asking: Option<u64>,
    /// What Claude Code asks with a dialog of its own, as the screen showed
    /// it last; which of several questions clients answered; and until when
    /// the card waits for the dialog.
    shown: Option<Asks>,
    answered: Vec<usize>,
    held: Option<Instant>,
    /// The questions asked that are over, as far as the cards tell: their
    /// titles, with the card of one answered in the Terminal, whose answer
    /// the transcript tells once all are answered.
    ended: Vec<(String, Option<J>)>,
    /// The plan its card came with, whole, as its file had it.
    planned: Option<String>,
    /// What a client said to change in a plan: the transcript has it, too.
    change: Option<String>,
    lands: Duration,
    /// A message was taken: by then the prompt is back, or Claude Code works
    /// or asks, else it shows something of its own there.
    drawn: Option<Instant>,
    notes: u32,
}

/// The ask of the Core, or why there is none.
fn ask(core: &mut UnixStream, terminal: u32) -> std::io::Result<Result<Told, String>> {
    match crate::cli::exchange(core, &Request::Talk { id: terminal })? {
        Reply::Talk { session, folder, pid, status, kind, message, reports } => Ok(Ok(Told { pid, session, folder, status, kind, message, reports })),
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
            served: Vec::new(),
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
            asking: None,
            shown: None,
            answered: Vec::new(),
            held: None,
            ended: Vec::new(),
            planned: None,
            change: None,
            lands: std::env::var("MOONSHIP_FOLLOW_LANDS_MS").ok().and_then(|ms| ms.parse().ok()).map_or(LANDS, Duration::from_millis),
            drawn: None,
            notes: 0,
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
            self.tell();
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
            (self.asking, self.menu, self.looking, self.shown, self.held) = (None, None, None, None, None);
            self.asked_there();
        }
        if told.session != self.told.session {
            if !self.told.session.is_empty() {
                // What the old conversation said last is read before the new one.
                self.grow();
                self.reader.finish("done");
                self.tell();
                let id = format!("note-{}", &told.session[..8.min(told.session.len())]);
                self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", "A new conversation began in the Terminal.")));
            }
            self.served.push(told.session.clone());
            self.reader = self.reader.anew(&told.folder);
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
        if asks && self.asking != Some(self.told.reports) {
            self.asked_there();
            self.asking = Some(self.told.reports);
            self.shown = None;
            self.answered.clear();
            self.ended.clear();
            if self.told.kind == "question" || self.told.message == "approve plan" {
                self.held = Some(Instant::now() + HELD);
                self.look();
            } else {
                self.held = None;
                self.ask_card();
            }
        }
        self.tell_state();
    }

    /// The open card ends: answered in the Terminal, or gone with the turn
    /// Stop's Esc refused it in.
    fn asked_there(&mut self) {
        if let Some(card) = self.card.take() {
            let ended = if self.stopped.is_some() && self.stopped.as_deref() == card.str("turn") {
                card.with("state", "gone")
            } else {
                card.with("state", "answered").with("answer", J::obj().with("by", "Terminal"))
            };
            if ended.str("of") == Some("choose") {
                self.ended.push((ended.str("title").unwrap_or_default().to_owned(), Some(ended.clone())));
            }
            self.events.push(Event::Set(ended));
        }
    }

    /// What the transcript told goes on to the clients, but for what they
    /// have from the screen already: of questions asked there the cards that
    /// do not know their answer get it.
    fn tell(&mut self) {
        for event in self.reader.take() {
            let Event::Set(mut item) = event else {
                self.events.push(event);
                continue;
            };
            if item.str("kind") == Some("ask") {
                let mut left = Vec::new();
                for question in item.arr("questions") {
                    let same = |title: &str| asked::plain(title) == asked::plain(question.str("title").unwrap_or_default());
                    let given = item.get("answer").and_then(|a| a.get("answers")).and_then(|a| a.get(question.str("id").unwrap_or_default())).cloned().unwrap_or_default();
                    let mut told = false;
                    for (_, card) in self.ended.iter_mut().filter(|(title, _)| same(title)) {
                        told = true;
                        if let Some(card) = card.take() {
                            let answer = card.get("answer").cloned().unwrap_or_default().with("answers", J::obj().with("q1", given.clone()));
                            self.events.push(Event::Set(card.with("answer", answer)));
                        }
                    }
                    if !told {
                        left.push(question.clone());
                    }
                }
                let Some(title) = left.first().map(|q| q.str("title").unwrap_or_default().to_owned()) else { continue };
                item = item.with("title", title).with("questions", J::Arr(left));
            } else if item.str("id").is_some_and(|id| id.ends_with("-words")) && self.change.take().is_some() {
                continue;
            }
            self.events.push(Event::Set(item));
        }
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
        // The tool written down is the one asked about only if the screen
        // shows it; else the card is what the screen shows.
        let screen = self.screen().ok();
        let tool = self.reader.asked().filter(|(_, name, input)| matches!(name.as_str(), "AskUserQuestion" | "ExitPlanMode") || screen.as_ref().is_some_and(|s| shows_tool(s, name, input)));
        match tool.cloned() {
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
                card = card.with("id", format!("ask-{}-{}", self.told.reports, self.asked)).with("of", "allow");
                let said = self.told.message.as_str();
                // Of several questions it tells the first.
                let told = said.strip_prefix("answer: ").filter(|question| !question.is_empty() && self.ended.is_empty());
                match told {
                    // Its question, with the answers it offers behind.
                    Some(question) => {
                        let (question, answers) = offered(question);
                        card.set("title", question);
                        if !answers.is_empty() {
                            card.set("why", answers);
                        }
                    }
                    None => {
                        card.set("title", "Claude Code asks something in the Terminal.");
                        let what = said.strip_prefix("approve ").unwrap_or(said);
                        if !what.is_empty() && !what.starts_with("answer: ") {
                            card.set("what", what);
                        }
                    }
                }
            }
        }
        self.asking = Some(self.told.reports);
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

    /// What the screen asks: a question other than the one read before is a
    /// new ask, with no Status report between. An approval's card gets the
    /// answers it shows: plain yes and no, and those that allow more, whole;
    /// a card without Claude's own tool shows all the dialog shows, and has
    /// answers only when the screen shows the dialog whole.
    fn look(&mut self) {
        if self.asking.is_none() {
            return;
        }
        let screen = self.screen().ok().filter(|screen| !screen.modes().synchronized);
        if let Some(asks) = screen.as_ref().and_then(asks::asks) {
            return self.dialog(asks);
        }
        // Answered there: the Status tells of it, or the next question, which
        // gets a card once nothing more is drawn of it if it cannot be read.
        if let Some(shown) = &self.shown {
            if screen.as_ref().is_some_and(|screen| asks::stands(screen) && !asks::may_be(screen, shown)) {
                self.asked_there();
                self.shown = None;
                self.held = Some(Instant::now() + HELD);
            }
            return;
        }
        if let Some(until) = self.held {
            if Instant::now() >= until {
                self.held = None;
                self.ask_card();
            }
            return;
        }
        let Some(menu) = screen.as_ref().and_then(prompt::menu) else { return };
        if self.menu.as_ref().is_some_and(|before| !before.same(&menu)) {
            self.asked_there();
            return self.ask_card();
        }
        let (Some(card), Some(until)) = (self.card.as_ref(), self.looking) else {
            self.menu.get_or_insert(menu);
            return;
        };
        if Instant::now() > until {
            self.looking = None;
            self.menu.get_or_insert(menu);
            return;
        }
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
        let mut card = card.clone();
        // Its own words, where the card has none of the tool's.
        if card.get("step").is_none() && card.str("title") == Some("Claude Code asks something in the Terminal.") {
            let Some(body) = menu.body.clone() else {
                self.menu = Some(menu);
                return;
            };
            match menu.command.clone() {
                Some((command, about)) => {
                    card.set("title", "Run this command?");
                    card.set("code", command);
                    if !about.is_empty() {
                        card.set("why", about);
                    }
                }
                None => {
                    card.set("title", menu.question.as_str());
                    card.set("code", body);
                }
            }
            // Its line breaks are the screen's, not the command's own.
            card.set("drawn", true);
            card.remove("what");
        }
        if !choices.iter().any(|c| c.flag("main")) {
            self.menu = Some(menu);
            return;
        }
        card.set("choices", J::Arr(choices));
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
        self.menu = Some(menu);
    }

    /// The Terminal's screen as it is now.
    fn screen(&self) -> Result<vt::Screen, String> {
        crate::screen_of(&self.terminal.to_string())
    }

    /// Writes into the Terminal, as keys typed there, while it shows this
    /// conversation still: Claude Code's list of sessions has a prompt, too,
    /// where words begin a new one.
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.core.is_none() {
            self.core = core();
        }
        let failed = || "The Terminal could not be written to.".to_owned();
        let core = self.core.as_mut().ok_or_else(failed)?;
        let there = ask(core, self.terminal).map(|told| told.is_ok_and(|told| told.pid == self.told.pid));
        match there.and_then(|there| if there { crate::cli::exchange(core, &Request::Write { id: self.terminal, bytes: bytes.to_vec() }).map(Some) } else { Ok(None) }) {
            Ok(None) => Err(ELSEWHERE.into()),
            Ok(Some(Reply::Failed { .. })) => Err(failed()),
            Ok(Some(_)) => Ok(()),
            Err(_) => {
                self.core = None;
                Err(failed())
            }
        }
    }

    /// Asks the Core what goes on in the Terminal.
    fn hear(&mut self, now: Instant) {
        self.next = now + EVERY;
        if self.core.is_none() {
            self.core = core();
        }
        let Some(core) = self.core.as_mut() else { return };
        match ask(core, self.terminal) {
            Ok(Ok(told)) if told.pid != self.told.pid => self.end(now),
            Ok(Ok(told)) => {
                self.heard(told);
                self.landed(now);
                self.look();
            }
            Ok(Err(_)) => self.end(now),
            // The Core went, as for an update: the next is asked.
            Err(_) => self.core = None,
        }
        if self.held.is_some() {
            self.next = now + STEP;
        }
    }

    /// The Terminal, its conversation or its program is gone, or it shows
    /// another: what was not typed yet never is, and its messages say so.
    fn end(&mut self, now: Instant) {
        while let Some(out) = self.out.front() {
            if out.step == Step::Lands {
                self.events.push(Event::Unsure(out.id.clone()));
                self.next_out(now);
            } else {
                self.fail(ELSEWHERE, now);
            }
        }
        self.over = true;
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
            // Taken once the prompt no longer shows it: empty, the words put
            // aside back, or something else drawn in its place. The
            // transcript then only ties it to its turn.
            let taken = self.screen().ok().map(|screen| prompt::prompt(&screen).is_none_or(|p| !out.shown(&p.draft)));
            let id = self.out[0].id.clone();
            if taken == Some(true) {
                self.events.push(Event::Sent(id));
                self.drawn = Some(now + DRAWN);
                self.next_out(now);
            } else if now >= until {
                // Return did not seem to take it: it may have.
                self.events.push(Event::Unsure(id));
                self.next_out(now);
            } else {
                self.out[0].at = now + STEP;
            }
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
        let modes = screen.modes();
        let Some(shown) = prompt::prompt(&screen).filter(|_| modes.bracketed_paste) else {
            self.fail(ELSEWHERE, now);
            return self.shown_there();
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
                // Pasted as a person pastes: nothing in it acts as a key.
                let takes = if out.files.is_empty() { SHOWS } else { READS };
                self.write(&modes.paste(&words)).map(|()| (Step::Pastes, now + takes))
            }
            Step::Stashes if now >= until => return self.fail("There is unsent text in the Terminal's own prompt.", now),
            Step::Pastes if out.shown(&shown.draft) => {
                let (id, files, command) = (out.id.clone(), out.paths(), out.text.trim_start().starts_with('/'));
                // Return as a write of its own, once the paste is in.
                self.write(b"\r").map(|()| {
                    // A command is not written down as said.
                    if !command {
                        self.reader.expect(&words, files, &id);
                    }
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
                out.at = now + STEP;
            }
            Err(why) => self.fail(&why, now),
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

    /// Claude Code shows something of its own in the Terminal, a picker or a
    /// pager: the chat says so, and leads there.
    fn shown_there(&mut self) {
        self.notes += 1;
        let note = J::obj()
            .with("id", format!("note-there-{}-{}", std::process::id(), self.notes))
            .with("kind", "note")
            .with("tone", "plain")
            .with("text", "Claude Code shows this in the Terminal.")
            .with("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        self.events.push(Event::Set(note));
    }

    /// What a message opened in the Terminal, once it stands there.
    fn drawn(&mut self, now: Instant) {
        if self.drawn.is_none_or(|at| now < at) {
            return;
        }
        self.drawn = None;
        if matches!(self.told.status.as_str(), "working" | "blocked") {
            return;
        }
        if self.screen().is_ok_and(|screen| prompt::prompt(&screen).is_none()) {
            self.shown_there();
        }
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
        let book = crate::chat::pictures::Book::new(&path, &meta);
        let mut buffer = vec![0u8; CHUNK];
        while self.read < size {
            let Ok(n) = file.read(&mut buffer) else { break };
            if n == 0 {
                break;
            }
            let mut start = 0;
            for end in buffer[..n].iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(at, _)| at) {
                self.reader.lean = self.read + (end as u64) + KEPT < size;
                // Where the line begins: the first may have before this.
                let before = self.partial.len();
                self.reader.here = Some((book.clone(), self.read + start as u64 - before as u64, before + end - start));
                if before == 0 {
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
            self.tell();
        }
    }
}

impl Follow {
    /// Words with an answer are the next message, once the prompt is back:
    /// a no ends Claude Code's turn.
    fn say_after(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        if let Some(words) = answer.str("words").filter(|w| !w.trim().is_empty()) {
            let item = said_with(ask, words, "sending");
            let id = item.str("id").unwrap_or_default().to_owned();
            self.events.push(Event::Set(item));
            let message = Message { id: &id, key: "", text: words, files: &[], steer: false };
            self.send(&message)?;
        }
        Ok(true)
    }
}

/// Words given with the answer to `ask`, as a message of the person's.
pub fn said_with(ask: &J, words: &str, state: &str) -> J {
    J::obj().with("id", format!("{}-words", ask.str("id").unwrap_or_default())).with("kind", "user").with("text", words).with("files", J::Arr(Vec::new())).with("state", state)
}

impl Driver for Follow {
    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn follows(&self) -> bool {
        true
    }

    /// Every session it went on in since it was first followed. One begun a
    /// moment ago is known to the client before it is here.
    fn serves(&mut self, session: &str) -> bool {
        let served = |this: &Self| this.served.iter().any(|s| s == session);
        if !served(self) {
            self.hear(Instant::now());
        }
        served(self) && !self.over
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
        let typing = self.out.front().map(|o| o.at).or(self.drawn);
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
        self.drawn(now);
        if (self.clients > 0 || !self.out.is_empty()) && now >= self.next {
            self.hear(now);
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Typed into the Terminal, one message at a time; the files as their
    /// paths. The turn is the transcript's.
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        let mut words = pasted(message.text.trim_end());
        // A paste that begins with `!` runs as a command in Claude Code's
        // prompt: a space before it keeps it words, as Claude keeps them.
        if words.starts_with('!') {
            words.insert(0, ' ');
        }
        for path in paths(message.files) {
            if !words.is_empty() {
                words.push('\n');
            }
            words.push_str(&path);
        }
        let now = Instant::now();
        let at = if self.out.is_empty() { now } else { now + LANDS };
        self.out.push_back(Out { id: message.id.to_owned(), key: message.key.to_owned(), text: message.text.to_owned(), files: message.files.to_vec(), words, step: Step::Waits, at, until: now });
        Ok(false)
    }

    /// The number of the answer, pressed once the screen still shows the
    /// same question with the same answers.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        if let Some(asked) = self.shown.clone().filter(|_| self.card.as_ref().is_some_and(|c| c.str("id") == ask.str("id"))) {
            self.choose(&asked, answer)?;
            // What to change in a plan was told with it.
            if !matches!(&asked, Asks::Plan(plan, _) if answer.str("choice") == Some((plan.choices.len() + 1).to_string().as_str())) {
                return self.say_after(ask, answer);
            }
            if let Some(words) = answer.str("words").filter(|w| !w.trim().is_empty()) {
                self.change = Some(words.to_owned());
                self.events.push(Event::Set(said_with(ask, words, "sent")));
            }
            return Ok(true);
        }
        let menu = self.menu.clone().filter(|_| self.card.as_ref().is_some_and(|c| c.str("id") == ask.str("id") && !c.arr("choices").is_empty())).ok_or("Answer it in the Terminal.")?;
        let number: u32 = answer.str("choice").and_then(|c| c.parse().ok()).ok_or("That is not one of the choices.")?;
        if !prompt::menu(&self.screen()?).is_some_and(|now| now.same(&menu)) || !menu.answers.iter().any(|(n, _)| *n == number) {
            return Err("The Terminal asks something else now.".into());
        }
        self.write(number.to_string().as_bytes())?;
        self.card = None;
        self.say_after(ask, answer)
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

/// Words as a paste keeps them: no control character but tabs and line ends.
fn pasted(words: &str) -> String {
    words.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|&c| matches!(c, '\t' | '\n') || !c.is_control()).collect()
}

/// A question as the Status tells it, and the answers it offers behind it:
/// in the parentheses that end it, as an answer may have its own.
fn offered(words: &str) -> (&str, &str) {
    let mut open = 0;
    let begins = words.char_indices().rev().take_while(|_| words.ends_with(')')).find(|(_, c)| {
        open += i32::from(*c == ')') - i32::from(*c == '(');
        open == 0
    });
    match begins {
        Some((at, _)) if words[..at].ends_with(' ') && words[at..].contains(" · ") => (words[..at].trim_end(), &words[at + 1..words.len() - 1]),
        _ => (words, ""),
    }
}

/// Whether the screen shows the tool Claude wrote down: a line of its
/// command, or the name of the file it writes.
fn shows_tool(screen: &vt::Screen, name: &str, input: &J) -> bool {
    let rows: Vec<String> = (0..screen.size().1 as usize)
        .map(|at| screen.line(at).iter().map(|cell| Some(screen.text(cell)).filter(|t| !t.is_empty()).unwrap_or(" ")).collect())
        .collect();
    let on = |words: &str| !words.is_empty() && rows.iter().any(|row| row.contains(words));
    match name {
        "Bash" => input.str("command").unwrap_or_default().lines().map(|l| l.trim().chars().take(24).collect::<String>()).any(|l| on(&l)),
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => {
            let path = input.str("file_path").or_else(|| input.str("notebook_path")).unwrap_or_default();
            on(path.rsplit('/').next().unwrap_or_default())
        }
        _ => false,
    }
}

/// The paths of a message's files, as they go into its words.
fn paths(files: &[J]) -> Vec<String> {
    files.iter().filter_map(|f| f.str("path")).map(str::to_owned).collect()
}

impl Out {
    fn paths(&self) -> Vec<String> {
        paths(&self.files)
    }

    /// Whether the field shows this message.
    fn shown(&self, draft: &str) -> bool {
        let alone = self.text.trim().is_empty() && !self.files.is_empty();
        shows(draft, &self.words, alone)
    }
}

/// Whether the field shows what was just pasted: its beginning, or Claude
/// Code's short form of a long paste, after a mark for each picture whose
/// path was among the words; of pictures `alone`, nothing but the marks.
fn shows(draft: &str, words: &str, alone: bool) -> bool {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let bare = unmarked(draft);
    if alone && bare.trim().is_empty() && !draft.trim().is_empty() {
        return true;
    }
    // The prompt's first row holds the first line, or its start.
    let first = words.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    let begins: String = squash(first).chars().take(40).collect();
    draft.contains("[Pasted text #") || (!begins.is_empty() && squash(bare).starts_with(&begins))
}

#[cfg(test)]
mod tests {
    use super::{offered, shows};

    #[test]
    fn a_question_is_told_from_its_answers_also_where_one_has_parentheses() {
        assert_eq!(offered("Tea or coffee? (Tea · Coffee)"), ("Tea or coffee?", "Tea · Coffee"));
        assert_eq!(offered("Which database? (SQLite (Recommended) · PostgreSQL · Redis)"), ("Which database?", "SQLite (Recommended) · PostgreSQL · Redis"));
        assert_eq!(offered("Which one (for now)? (One · Two (2))"), ("Which one (for now)?", "One · Two (2)"));
        // No answers behind it, or none that can be told.
        assert_eq!(offered("Go on (as said)"), ("Go on (as said)", ""));
        assert_eq!(offered("Which? (Sad :( · Glad)"), ("Which? (Sad :( · Glad)", ""));
        assert_eq!(offered("Which?"), ("Which?", ""));
    }

    #[test]
    fn a_paste_shows_by_its_first_line_or_as_pasted_text() {
        assert!(shows("Say the single word two.", "Say the single word two.", false));
        assert!(shows("first line", "first line\nsecond line\nthird", false));
        assert!(shows("Run the shell command: sleep 12 && echo over and then some more words that wr", "Run the shell command: sleep 12 && echo over and then some more words that wrap", false));
        assert!(shows("[Pasted text #1 +60 lines]", "line 1\nline 2", false));
        assert!(!shows("half a thought", "from the window", false));
        assert!(!shows("", "from the window", false));
        // A picture's path becomes a mark before the words; of pictures
        // alone, nothing else stands there.
        assert!(shows("[Image #1] [Image #12] Look at these", "Look at these\n/tmp/a.png\n/tmp/b.jpg", false));
        assert!(shows("[Image #3] [Pasted text #4 +11 lines]", "line 1\nline 2\n/tmp/a.png", false));
        assert!(shows("[Image #7]", "/tmp/a.png", true) && shows("/tmp/a.png", "/tmp/a.png", true));
        assert!(!shows("[Image #7]", "Look at this\n/tmp/a.png", false), "its words are not there yet");
        assert!(!shows("", "/tmp/a.png", true) && !shows("half a thought", "/tmp/a.png", true));
    }
}
