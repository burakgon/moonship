//! A Pi that goes on in a Terminal, shown as a chat without stopping it:
//! Pi's own program runs there as it did; this reads the conversation from
//! Pi's file of it as it grows, and the Terminal's Status from the Core
//! (Pi tells it itself, OSC 7501). Stop is one Esc into the Terminal, as Pi
//! stops there. A message is pasted into Pi's prompt as a person pastes,
//! only while that prompt is empty, and Return sends it; Pi reads one sent
//! while it works at its next step. What Pi asks is answered in the
//! Terminal. Nothing of it is kept: it ends a minute after its last
//! client, or once the Terminal, its conversation or its program is gone.
//!
//! What Pi lets only an extension do, Moonship's does there where the person
//! has it ([`extension`]): it goes back in the conversation, takes pictures,
//! and tells what fills the context and what it cost. What a client asks
//! beside a message goes in one at a time ([`asks`]).

mod asks;
mod extension;

use super::file::{Grow, Moved, Said, file_there, home_of};
use super::line::Line;
use crate::chat::drive::alone;
use crate::chat::drive::asleep::FELL_ASLEEP;
use crate::chat::drive::open::{self, Open, Refusal};
use crate::chat::drive::watch::{BEHIND, CLOSED, Fault, HELD_MOST, OUT_OF_REACH, SEEN, Told, Watch, Wrote, not_sent, worked};
use crate::chat::drive::{Driver, ELSEWHERE, Event, Message, Withdrawn, closed, whole};
use crate::chat::js::J;
use asks::Wish;
use extension::Extension;
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::fd::RawFd;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The agent, as a person reads it.
const NAME: &str = "Pi";

/// How often the screen is looked at while a message is typed.
const STEP: Duration = Duration::from_millis(50);
/// How long Pi may take to show a paste.
const SHOWS: Duration = Duration::from_secs(2);
/// How long a message may stay in the prompt after its Return before it is
/// told unsure.
const LANDS: Duration = Duration::from_secs(20);
/// How long the extension may take with a message, whose pictures it reads.
const GIVEN: Duration = Duration::from_secs(10);
/// The most the extension holds a message that begins a turn: a moment
/// longer than Moonship may take to keep the files.
const HOLDS: Duration = Duration::from_secs(7);
/// How long a message that Pi's file has goes on as a turn though Pi was not
/// seen at work at it: a busy computer tells its Status so much later.
const AHEAD: Duration = Duration::from_secs(1);
/// How often it is given one again while Pi sums up its conversation.
const SUMS_UP: Duration = Duration::from_millis(500);
/// What Pi says in its Status while it does.
const COMPACTING: &str = "Compacting context";
/// Why a message is not typed there.
const RUNS: &str = "In its Terminal, Pi runs a message that begins with ! as a command. Type ! first in the empty field to run one, or begin the message with a word.";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// Held while Pi asks something.
    Waits,
    /// The Terminal's gate is shut for it: whether the prompt is empty is
    /// looked at.
    Looks,
    /// Pasted; Return once the prompt shows it.
    Pastes,
    /// Return pressed: sent once the prompt is empty again.
    Lands,
    /// Sent to a quiet Pi, whose extension holds it until the files are kept:
    /// what is typed meanwhile Pi would read only after the turn it begins,
    /// behind all that comes during that.
    Begins,
    /// Given to the extension, which answers with this number.
    Given(u64),
}

/// A client's message on its way into the Terminal, or a line run with `!`
/// (`shell`), which has no id: no message of the chat's is it, and Pi's file
/// tells its run.
#[derive(Debug)]
struct Out {
    id: String,
    key: String,
    text: String,
    files: Vec<J>,
    words: String,
    step: Step,
    at: Instant,
    until: Instant,
    /// When it was given to this program.
    since: Instant,
    /// Since when words of the person's stand in the prompt before it.
    unsent: Option<Instant>,
    /// Why it waits, told its client once: Pi is stopped in its shell, or
    /// behind another program; and since when.
    behind: Option<(String, Instant)>,
}

/// How long a line run with `!` may wait to be typed: a command never runs
/// long after it was asked for.
const LINE_MOST: Duration = Duration::from_secs(5);

/// A message sent from here, as Pi's file will tell it: its item, its words,
/// and the names of the pictures given whole with it.
#[derive(Debug, Clone)]
struct Sent {
    id: String,
    key: String,
    words: String,
    pictures: Vec<String>,
}

impl Sent {
    /// Whether `item`, a message as the file has it, is this one. Of one with
    /// pictures Pi may say more behind its words: what became of their size.
    fn is(&self, item: &J) -> bool {
        let (told, words) = (squash(item.str("text").unwrap_or_default()), squash(&self.words));
        match self.pictures.is_empty() {
            true => told == words,
            false if words.is_empty() => !item.arr("files").is_empty(),
            false => told.starts_with(&words),
        }
    }

    /// Makes `item` the one the chat has of it.
    fn name(&self, item: &mut J) {
        item.set("id", self.id.as_str());
        item.set("key", self.key.as_str());
        item.remove("by");
        if self.pictures.is_empty() {
            return;
        }
        item.set("text", self.words.as_str());
        let files = item.arr("files").to_vec();
        // Of one Pi left out, or none can say what it is, the name alone.
        let files = if files.len() == self.pictures.len() { files } else { vec![J::obj(); self.pictures.len()] };
        item.set("files", J::Arr(files.into_iter().zip(&self.pictures).map(|(file, name)| file.with("name", name.as_str())).collect()));
    }
}

/// How far an item is: its state, and how it ended.
type Far = (Option<String>, Option<String>);

#[derive(Debug)]
pub struct Follow {
    watch: Watch,
    told: Told,
    /// The sessions it has followed.
    served: Vec<String>,
    grow: Grow,
    said: Said,
    /// The turn that runs in its file, and until when it goes on though Pi
    /// waits.
    ahead: Option<(String, Instant)>,
    /// The items of the conversation that were told, each as far as it was.
    known: HashMap<String, Far>,
    events: Vec<Event>,
    over: bool,
    /// The turn one Esc was pressed in: never a second.
    stopped: Option<String>,
    /// The card of what the Terminal asks, while it asks, and the Status
    /// report it came with.
    card: Option<J>,
    asking: Option<u64>,
    asked: u32,
    state: J,
    out: VecDeque<Out>,
    /// Messages sent from here that the file does not have yet, and those it
    /// has, by its own names of them.
    expected: VecDeque<Sent>,
    sent: HashMap<String, Sent>,
    notes: u32,
    extension: Extension,
    wishes: VecDeque<Wish>,
    /// Whether a client is there.
    seen: bool,
}

impl Follow {
    /// The conversation the Core `told` of: `read` reads it.
    pub fn new(watch: Watch, told: Told) -> Follow {
        let line = Line::new(watch.terminal, told.pid);
        Follow::with(watch, told, line)
    }

    fn with(watch: Watch, told: Told, line: Line) -> Follow {
        Follow {
            watch,
            said: Said::new(&told.folder),
            told,
            served: Vec::new(),
            grow: Grow::default(),
            ahead: None,
            known: HashMap::new(),
            events: Vec::new(),
            over: false,
            stopped: None,
            card: None,
            asking: None,
            asked: 0,
            state: J::obj(),
            out: VecDeque::new(),
            expected: VecDeque::new(),
            sent: HashMap::new(),
            notes: 0,
            extension: Extension::new(line),
            wishes: VecDeque::new(),
            seen: false,
        }
    }

    /// Reads the conversation so far.
    pub fn read(&mut self) {
        let told = std::mem::take(&mut self.told);
        // What stands open there from before was left so.
        self.heard(told, Duration::ZERO);
    }

    /// Whether the last of what its file has was written so lately that its
    /// Status may not tell of it yet. One from a clock that was ahead tells
    /// nothing.
    fn just_now(&self) -> bool {
        (-1_000.0..10_000.0).contains(&(crate::chat::js::now_ms() - self.said.last))
    }

    pub fn folder(&self) -> &str {
        &self.told.folder
    }

    /// Whether Pi works or asks, as its Status says.
    fn works(&self) -> bool {
        matches!(self.told.status.as_str(), "working" | "blocked")
    }

    /// What the Core told: a new conversation is read from its start, the
    /// Status asks or no longer does. A turn that is new in the file may be
    /// `ahead` of the Status by so much.
    fn heard(&mut self, mut told: Told, ahead: Duration) {
        let asks = told.status == "blocked" && told.kind != "auth";
        let anew = crate::chat::drive::follow::counted_anew(&self.told, &told, self.asking);
        if !asks {
            self.asked_there();
            self.asking = None;
        }
        // Pi itself says which it shows, where the extension is there: the
        // Core hears of a new one with its first message.
        if let Some(shows) = self.extension.shown(Instant::now()) {
            told.session = shows.to_owned();
        }
        if told.session != self.told.session {
            self.another(told.session.clone(), &told.folder, None);
        }
        let summed_up = self.sums_up();
        self.told = told;
        // Its file has nothing of a summary that did not come to be.
        if summed_up && let Some(why) = self.failed_to_sum_up() {
            self.notes += 1;
            let id = format!("note-compact-{}-{}", std::process::id(), self.notes);
            self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", "bad").with("text", why)));
        }
        if !self.works() {
            self.stopped = None;
        }
        self.grow();
        self.left_open(Instant::now(), ahead);
        if anew {
            self.asking = Some(self.told.reports);
        }
        if asks && self.asking != Some(self.told.reports) {
            self.asked_there();
            self.ask_card();
        }
        self.tell_state();
    }

    /// Ends a turn that the file leaves open though Pi waits: at once where
    /// it was answered or Pi was seen at work in it. Its file has the next
    /// message a moment before its Status does, also as the chat opens, and a
    /// turn ended for that would leave its answer to a second one.
    fn left_open(&mut self, now: Instant, ahead: Duration) {
        let Some(turn) = self.said.turn() else { return };
        let until = match self.ahead.take() {
            _ if self.works() || self.said.answered() => now,
            Some((of, until)) if of == turn => until,
            _ if self.just_now() => now + ahead.max(AHEAD),
            _ => now + ahead,
        };
        if self.works() || now < until {
            self.ahead = Some((turn, until));
            return;
        }
        self.rests();
        self.tell(false);
    }

    /// Ends that turn: it was cut off where it ran in the Pi before this one.
    fn rests(&mut self) {
        let began = crate::sys::process(self.told.pid).map_or(0, |pi| pi.started);
        self.said.rests(began as f64 / 1000.0);
    }

    /// Pi shows conversation `session` now, in `file` where that is known:
    /// the last is told to its end, and this one read from its start.
    fn another(&mut self, session: String, folder: &str, file: Option<PathBuf>) {
        if !self.told.session.is_empty() {
            self.grow();
            self.said.finish();
            self.tell(false);
        }
        // Under a note, where another went before it (`host::opening`).
        self.events.push(Event::Session(session.clone()));
        self.served.push(session.clone());
        self.said = Said::new(folder);
        self.grow = Grow::at(file, 0);
        self.known.clear();
        self.extension.state = J::Null;
        self.stopped = None;
        self.told.session = session;
    }

    /// Reads what the file has that was not read, and all of it anew where
    /// the conversation went to another point of it.
    fn grow(&mut self) {
        if self.grow.path.is_none() {
            self.grow.path = file_there(self.told.pid, &self.told.session, &self.told.folder);
        }
        let folder = self.told.folder.clone();
        let mut anew = self.grow.grow(&mut self.said, &folder);
        // Gone back in with Pi's own /tree, the file has nothing of it yet.
        if let Some(end) = self.extension.end(self.grow.rows()) {
            anew |= self.grow.ends(end.as_deref(), &mut self.said, &folder);
        }
        // Back at a message, its turn is over, also where Undo brings that
        // back; a new message begins one here.
        let over = |turn: String| self.said.answered() || self.said.moved.is_some() || self.known.contains_key(&turn);
        if anew && !self.works() && self.said.turn().is_some_and(over) {
            self.rests();
        }
        self.tell(anew);
    }

    /// What the file told goes on to the clients: a message sent from here
    /// keeps its item. Read `anew`, the file says all of the conversation
    /// again: only what is not as it was told is told, and what is no longer
    /// in it is gone.
    fn tell(&mut self, anew: bool) {
        let mut items = self.said.take();
        if anew {
            items = once(items);
        }
        for item in items.iter_mut().filter(|item| item.str("kind") == Some("user")) {
            self.ours(item);
        }
        if anew {
            let there: HashSet<&str> = items.iter().filter_map(|item| item.str("id")).collect();
            let gone: Vec<String> = self.known.keys().filter(|id| !there.contains(id.as_str())).cloned().collect();
            self.known.retain(|id, _| there.contains(id.as_str()));
            if !gone.is_empty() {
                self.events.push(Event::Gone(gone));
            }
        }
        for item in items {
            let word = |key: &str| item.str(key).map(str::to_owned);
            let far = (word("state"), word("end"));
            let was = self.known.insert(word("id").unwrap_or_default(), far.clone());
            if !anew || was != Some(far) {
                self.events.push(Event::Set(item));
            }
        }
    }

    /// Whether the file's message `item` was sent from here: it is the one
    /// the chat has then.
    fn ours(&mut self, item: &mut J) {
        let named = item.str("id").unwrap_or_default().to_owned();
        if !self.sent.contains_key(&named) {
            // One told before is none that is on its way.
            if self.known.contains_key(&named) {
                return;
            }
            let Some(sent) = self.expected.iter().position(|sent| sent.is(item)).and_then(|at| self.expected.remove(at)) else { return };
            // Sent, wherever it was on its way.
            if self.out.front().is_some_and(|out| out.id == sent.id) {
                self.next_out(Instant::now());
            }
            self.sent.insert(named.clone(), sent);
        }
        if let Some(sent) = self.sent.get(&named) {
            sent.name(item);
        }
    }

    /// The open card ends: answered in the Terminal, or gone with the turn
    /// Stop's Esc ended.
    fn asked_there(&mut self) {
        if let Some(card) = self.card.take() {
            let ended = if self.stopped.is_some() { card.with("state", "gone") } else { card.with("state", "answered").with("answer", J::obj().with("by", "Terminal")) };
            self.events.push(Event::Set(ended));
        }
    }

    /// The card of what Pi asks in the Terminal, in its Status's words:
    /// answered there.
    fn ask_card(&mut self) {
        self.asked += 1;
        self.asking = Some(self.told.reports);
        let said = self.told.message.trim();
        let title = if said.is_empty() { "Pi asks something in the Terminal." } else { said };
        let mut card = J::obj()
            .with("id", format!("ask-{}-{}", self.told.reports, self.asked))
            .with("kind", "ask")
            .with("of", "allow")
            .with("state", "open")
            .with("title", title)
            .with("choices", J::Arr(Vec::new()))
            .with("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        if let Some(turn) = self.said.turn() {
            card.set("turn", turn);
        }
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
    }

    fn tell_state(&mut self) {
        let mut can: Vec<J> = ["queue", "steer", "shell", open::BACK, "midturn", "fork", "side", "clear", "compact"].map(J::from).to_vec();
        // How full the conversation is, and not what fills it.
        if self.extension.counts(Instant::now()) {
            can.push(J::from("room"));
        }
        if self.takes_pictures() {
            can.insert(0, J::from("images"));
        }
        if self.works() {
            can.push(J::from("stop"));
        }
        let phase = match self.told.status.as_str() {
            "working" if self.sums_up() => "compacting",
            "working" => "working",
            "blocked" => "asking",
            // Its file has the next message a moment before its Status does.
            _ if self.said.running() => "working",
            _ => "quiet",
        };
        let mut state = J::obj().with("follows", true).with("form", "chat").with("phase", phase).with("can", J::Arr(can));
        let options = self.options();
        if !options.is_empty() {
            state.set("options", J::Arr(options));
        }
        // For a copy of it: the chat shows none of this.
        let file = self.grow.path.as_ref().map(|path| {
            let file = J::obj().with("session", self.told.session.as_str()).with("path", path.display().to_string());
            self.grow.end().map_or(file.clone(), |end| file.with("end", end))
        });
        for (what, told) in [("context", super::room(&self.extension.state)), ("usage", super::took(&self.extension.state)), (open::BACK, self.no_way_back(Instant::now())), ("file", file)] {
            state.set(what, told.unwrap_or(J::Null));
        }
        state.set("cut", self.watch.cut_off());
        if state.text() != self.state.text() {
            self.state = state.clone();
            self.events.push(Event::State(state));
        }
    }

    /// Whether Pi sums up its conversation now.
    fn sums_up(&self) -> bool {
        self.told.status == "working" && self.told.message.trim() == COMPACTING
    }

    /// Why it did not, where its Status says that.
    fn failed_to_sum_up(&self) -> Option<String> {
        let why = self.told.message.trim();
        (self.told.status == "error" && !why.is_empty()).then(|| uncompacted(why))
    }

    /// The Terminal's screen as it is now.
    fn screen(&self) -> Result<vt::Screen, String> {
        crate::screen_of(&self.watch.terminal.to_string())
    }

    /// Writes into the Terminal while it shows this conversation still.
    /// The Core writes only while Pi has the Terminal in front.
    fn write(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        let pid = self.told.pid;
        self.watch.write(bytes, |told| told.pid == pid).result()
    }

    /// What is being typed waits, as it stands, for Pi to have the Terminal
    /// in front again: a message's client is told why once. A line run with
    /// `!` waits no longer than [`LINE_MOST`] from its asking, and says so
    /// only if it does not run.
    fn behind(&mut self, words: String, now: Instant) {
        self.watch.let_go();
        let Some(out) = self.out.front_mut() else { return };
        // Nothing of it was typed: the prompt is looked at anew then.
        if out.step == Step::Looks {
            out.step = Step::Waits;
        }
        out.at = now + BEHIND;
        out.until = out.until.max(now + SHOWS);
        if out.behind.as_ref().is_some_and(|(told, _)| *told == words) {
            return;
        }
        let since = out.behind.as_ref().map_or(now, |(_, since)| *since);
        out.behind = Some((words.clone(), since));
        if !out.id.is_empty() {
            let item = J::obj().with("id", out.id.as_str()).with("kind", "user").with("text", out.text.as_str()).with("files", J::Arr(out.files.clone())).with("key", out.key.as_str()).with("state", "sending").with("why", words.as_str());
            self.events.push(Event::Set(item));
        }
    }

    /// The one being typed ends here if it waited too long: a line run with
    /// `!` five seconds from its asking, while it is not typed yet or Pi is
    /// not in front; a message that waits for Pi to be in front again once
    /// nobody has had the chat open for a minute, or after ten minutes.
    fn too_late(&mut self, now: Instant) -> bool {
        let Some(out) = self.out.front() else { return false };
        let pasted = out.step == Step::Pastes;
        let why = if out.id.is_empty() && now >= out.since + LINE_MOST && (matches!(out.step, Step::Waits | Step::Looks) || out.behind.is_some()) {
            match (out.behind.is_some(), pasted) {
                (true, true) => "Pi was not in front, and it stands unsent in Pi's prompt.",
                (true, false) => "Pi was not in front.",
                (false, _) => "It could not be typed within five seconds.",
            }
            .to_owned()
        } else if let Some(since) = out.behind.as_ref().filter(|_| !out.id.is_empty()).map(|(_, since)| *since) {
            let alone = self.watch.unseen(now);
            if !alone && now < since + HELD_MOST {
                return false;
            }
            not_sent("Pi", alone, pasted)
        } else {
            return false;
        };
        if let Some(out) = self.out.pop_front() {
            self.failed(out, &why);
        }
        self.next_at(now);
        true
    }

    /// When the one being typed is looked at again after waiting for the
    /// Core, at `at`: a line run with `!` no later than its five seconds.
    fn again(&self, at: Instant, now: Instant) -> Instant {
        // Never a time gone by: past its five seconds a line that is typed
        // already goes on at its own pace.
        let bound = self.out.front().filter(|out| out.id.is_empty()).map(|out| out.since + LINE_MOST).filter(|bound| *bound > now);
        bound.map_or(at, |bound| at.min(bound))
    }

    fn hear(&mut self, now: Instant) {
        match self.watch.hear(now) {
            Some(Ok(told)) if told.pid != self.told.pid => self.end(ELSEWHERE),
            Some(Ok(told)) => {
                self.extension.unknown = None;
                self.heard(told, AHEAD);
            }
            Some(Err(why)) if Watch::closed(&why) => self.end(CLOSED),
            Some(Err(_)) if self.shows_more(now) => {}
            Some(Err(_)) => {
                self.began_there();
                self.end(ELSEWHERE);
            }
            // Only a Core out of reach for longer than an update takes ends
            // it: never one read that failed.
            None if self.watch.lost(now) => self.end(OUT_OF_REACH),
            None => {}
        }
    }

    /// The Terminal, its conversation or its program is gone: what was not
    /// typed yet never is, and its messages say `why`.
    fn end(&mut self, why: &str) {
        while let Some(wish) = self.wishes.pop_front() {
            self.done(wish, Err(why.into()));
        }
        while let Some(out) = self.out.pop_front() {
            match out.step {
                Step::Lands | Step::Given(_) => self.told_of(out.id, Event::Unsure),
                Step::Begins => {}
                _ => self.failed(out, why),
            }
        }
        // What Pi had taken and not read yet went with it: its file has none
        // of it, nor a command of Pi's own, which is no message.
        if why == CLOSED || crate::sys::process(self.told.pid).is_none() {
            self.grow();
            for sent in std::mem::take(&mut self.expected).into_iter().filter(|sent| !sent.words.starts_with('/')) {
                self.events.push(Event::NotSent(sent.id));
            }
        }
        self.watch.let_go();
        self.over = true;
    }

    /// What became of what was typed, told of its message: a line run with
    /// `!` has none.
    fn told_of(&mut self, id: String, event: fn(String) -> Event) {
        if !id.is_empty() {
            self.events.push(event(id));
        }
    }

    /// Pi has it: while Pi works it reads it later, and its file tells once
    /// it has. A command of Pi's own is none that is read.
    fn taken(&mut self, id: String) {
        let waits = self.works() && self.expected.iter().any(|sent| sent.id == id && !sent.words.starts_with('/'));
        self.told_of(id.clone(), Event::Sent);
        if waits {
            self.told_of(id, |id| Event::Waits(id, true));
        }
    }

    fn failed(&mut self, out: Out, why: &str) {
        // A line run with `!` did not go: a note says so, and why.
        if out.id.is_empty() {
            self.notes += 1;
            let note = J::obj()
                .with("id", format!("note-shell-{}-{}", std::process::id(), self.notes))
                .with("kind", "note")
                .with("tone", "bad")
                .with("text", format!("{} did not run: {why}", out.text));
            self.events.push(Event::Set(note));
            return;
        }
        self.expected.retain(|sent| sent.id != out.id);
        let item = J::obj().with("id", out.id.as_str()).with("kind", "user").with("text", out.text.as_str()).with("files", J::Arr(out.files)).with("key", out.key.as_str()).with("state", "failed").with("why", why);
        self.events.push(Event::Set(item));
    }

    fn next_out(&mut self, now: Instant) {
        self.out.pop_front();
        self.next_at(now);
    }

    /// The message being typed, a step on. What the person types meanwhile
    /// waits behind the Terminal's gate, and goes on once the prompt has let
    /// the message go: among its words it would be sent with them.
    fn typing(&mut self, now: Instant) {
        let Some(out) = self.out.front() else { return };
        if now < out.at {
            return;
        }
        let began = Instant::now();
        let (step, until) = (out.step, out.until);
        // What a client asked of Pi goes in alone, before it.
        if step == Step::Waits && !self.wishes.is_empty() || self.too_late(now) {
            return;
        }
        // Held while it asks: the answer is the person's. Looked at again
        // once the Core has told more.
        if step == Step::Waits && self.told.status == "blocked" {
            self.out[0].at = self.again(self.watch.after(now), now);
            return;
        }
        if step == Step::Waits && self.goes_whole(&self.out[0].files) {
            return self.give(now);
        }
        // Its pictures were to go the other way, and by their paths it would
        // run as a command.
        if step == Step::Waits && !self.out[0].id.is_empty() && super::runs(&self.out[0].words).is_some() {
            if let Some(out) = self.out.pop_front() {
                self.failed(out, RUNS);
            }
            return self.next_at(now);
        }
        if step == Step::Begins {
            if self.works() || now >= until {
                return self.next_out(now);
            }
            self.out[0].at = now + STEP;
            return;
        }
        // It would have said so by itself.
        if matches!(step, Step::Given(_)) {
            return self.given(Err("late".to_owned()), now);
        }
        // Stopped with Ctrl-Z, or behind another program, Pi leaves another
        // screen in view: whether it has the Terminal in front is asked as
        // the gate is shut, before the screen is judged, and what is not
        // typed yet waits for it as what is refused as it is typed does.
        if step == Step::Waits {
            let pid = self.told.pid;
            match self.watch.shut(|told| told.pid == pid) {
                Wrote::Yes | Wrote::Older => {
                    let out = &mut self.out[0];
                    (out.step, out.until, out.at) = (Step::Looks, now + SHOWS, worked(now, began) + SEEN);
                }
                Wrote::Behind(_) => self.behind(crate::wire::held("Pi", self.watch.terminal), worked(now, began)),
                Wrote::Elsewhere => {
                    let out = self.out.pop_front();
                    if let Some(out) = out {
                        self.failed(out, ELSEWHERE);
                    }
                    self.next_at(now);
                }
                // The Core is out of reach for a moment, or something else
                // is typed there now: asked again.
                Wrote::Not => {
                    let now = worked(now, began);
                    self.out[0].at = self.again(self.watch.soon(now), now);
                }
            }
            return;
        }
        let Ok(screen) = self.screen() else {
            let now = worked(now, began);
            self.out[0].at = self.again(self.watch.after(now), now);
            return;
        };
        // In the middle of a frame the screen shows neither what was there
        // nor what comes: looked at again until the frame is whole, for as
        // long as this step has.
        if screen.modes().synchronized && now < until {
            self.out[0].at = worked(now, began) + STEP;
            return;
        }
        let draft = editor(&screen);
        match step {
            Step::Begins | Step::Given(_) => {}
            Step::Lands => {
                // Taken once the prompt lets it go.
                let id = self.out[0].id.clone();
                if draft.as_deref().is_some_and(|d| d.trim().is_empty()) {
                    // A command of Pi's begins no turn, nor does a line run.
                    let begins = !id.is_empty() && !self.out[0].words.starts_with('/') && self.extension.line.here() && !self.works();
                    self.taken(id);
                    if !begins {
                        return self.next_out(now);
                    }
                    self.watch.let_go();
                    let out = &mut self.out[0];
                    (out.step, out.until, out.at) = (Step::Begins, now + HOLDS, now + STEP);
                } else if now >= until {
                    self.told_of(id, Event::Unsure);
                    self.next_out(now);
                } else {
                    self.out[0].at = worked(now, began) + STEP;
                }
            }
            Step::Waits | Step::Looks => {
                let modes = screen.modes();
                let Some(draft) = draft.filter(|_| modes.bracketed_paste) else {
                    // Brought back to the front, it draws its prompt and sets
                    // its modes again: a moment for that.
                    if self.out[0].behind.is_some() && now < self.out[0].until {
                        self.out[0].at = worked(now, began) + STEP;
                        return;
                    }
                    let out = self.out.pop_front();
                    if let Some(out) = out {
                        self.failed(out, ELSEWHERE);
                    }
                    self.shown_there();
                    return self.next_at(now);
                };
                if !draft.trim().is_empty() {
                    // Being typed, they may go in a moment: the keys go on
                    // to them, and this looks again.
                    if now < *self.out[0].unsent.get_or_insert(now) + alone::TRIES {
                        self.watch.let_go();
                        let out = &mut self.out[0];
                        (out.step, out.at) = (Step::Waits, worked(now, began) + alone::AGAIN);
                        return;
                    }
                    let out = self.out.pop_front();
                    if let Some(out) = out {
                        self.failed(out, "There is unsent text in the Terminal's own prompt.");
                    }
                    return self.next_at(now);
                }
                let words = self.out[0].words.clone();
                match self.write(&modes.paste(&closed(&words))) {
                    Ok(()) => {
                        let out = &mut self.out[0];
                        (out.step, out.until, out.at, out.behind) = (Step::Pastes, now + SHOWS, worked(now, began) + STEP, None);
                    }
                    Err(Fault::Behind(_)) => self.behind(crate::wire::held("Pi", self.watch.terminal), worked(now, began)),
                    Err(Fault::Failed(why)) => {
                        let out = self.out.pop_front();
                        if let Some(out) = out {
                            self.failed(out, &why);
                        }
                        self.next_at(now);
                    }
                }
            }
            Step::Pastes => {
                let words = self.out[0].words.as_str();
                if draft.as_deref().is_some_and(|draft| !draft.trim().is_empty() && !behind(draft, words)) {
                    // Return as a write of its own, once the paste is in.
                    match self.write(b"\r") {
                        Ok(()) => {
                            let out = &mut self.out[0];
                            (out.step, out.until, out.at, out.behind) = (Step::Lands, now + LANDS, worked(now, began) + STEP, None);
                        }
                        Err(Fault::Behind(_)) => self.behind(crate::wire::held("Pi", self.watch.terminal), worked(now, began)),
                        Err(Fault::Failed(why)) => {
                            let out = self.out.pop_front();
                            if let Some(out) = out {
                                self.failed(out, &why);
                            }
                            self.next_at(now);
                        }
                    }
                } else if now >= until {
                    let out = self.out.pop_front();
                    if let Some(out) = out {
                        let empty = draft.is_none_or(|draft| draft.trim().is_empty());
                        self.failed(out, if empty { "The Terminal did not take the message." } else { "There is unsent text in the Terminal's own prompt." });
                    }
                    self.next_at(now);
                } else {
                    self.out[0].at = worked(now, began) + STEP;
                }
            }
        }
    }

    /// Whether a message with `files` goes to Pi through the extension, which
    /// gives it its pictures whole: Pi's prompt takes words alone.
    fn goes_whole(&self, files: &[J]) -> bool {
        self.takes_pictures() && files.iter().any(whole)
    }

    /// Gives the extension the message at the head, unless Pi is stopped in
    /// its shell or behind another program: then it waits as one typed does.
    fn give(&mut self, now: Instant) {
        let (began, pid) = (Instant::now(), self.told.pid);
        match self.watch.front(|told| told.pid == pid) {
            Wrote::Yes | Wrote::Older => {}
            Wrote::Behind(_) => return self.behind(crate::wire::held(NAME, self.watch.terminal), worked(now, began)),
            Wrote::Elsewhere => {
                if let Some(out) = self.out.pop_front() {
                    self.failed(out, ELSEWHERE);
                }
                return self.next_at(now);
            }
            Wrote::Not => {
                let now = worked(now, began);
                self.out[0].at = self.watch.soon(now);
                return;
            }
        }
        let out = &mut self.out[0];
        let (pictures, others): (Vec<&J>, Vec<&J>) = out.files.iter().partition(|file| whole(file));
        let words = typed(&out.text, others);
        let of = |file: &J, key: &str| file.str(key).unwrap_or_default().to_owned();
        let given = pictures.iter().map(|file| J::obj().with("path", of(file, "path")).with("type", of(file, "type"))).collect();
        let named = pictures.iter().map(|file| Some(of(file, "name")).filter(|name| !name.is_empty()).unwrap_or_else(|| "Picture".into())).collect();
        if let Some(n) = self.extension.line.ask(J::obj().with("do", "send").with("text", words.as_str()).with("pictures", J::Arr(given)), GIVEN) {
            let until = worked(now, began) + GIVEN + STEP;
            (out.step, out.until, out.at, out.behind) = (Step::Given(n), until, until, None);
            if let Some(sent) = self.expected.iter_mut().find(|sent| sent.id == out.id) {
                (sent.words, sent.pictures) = (words, named);
            }
        }
    }

    /// What the extension said of the message at the head.
    fn given(&mut self, result: Result<J, String>, now: Instant) {
        let why = match result {
            Ok(_) => {
                let id = self.out[0].id.clone();
                self.taken(id);
                return self.next_out(now);
            }
            Err(why) if why == "compacting" => {
                (self.out[0].step, self.out[0].at) = (Step::Waits, now + SUMS_UP);
                return;
            }
            Err(why) if why == "late" => "The Terminal did not take the message.".to_owned(),
            Err(why) => format!("Pi did not take it: {why}"),
        };
        if let Some(out) = self.out.pop_front() {
            self.failed(out, &why);
        }
        self.next_at(now);
    }

    /// The one being typed is over: what the person typed meanwhile goes on,
    /// and the next is typed.
    fn next_at(&mut self, now: Instant) {
        self.watch.let_go();
        if let Some(next) = self.out.front_mut() {
            next.at = now;
        }
    }

    /// Pi shows something of its own in the Terminal, as a picker: the chat
    /// says so, and leads there.
    fn shown_there(&mut self) {
        self.notes += 1;
        let note = J::obj()
            .with("id", format!("note-there-{}-{}", std::process::id(), self.notes))
            .with("kind", "note")
            .with("tone", "plain")
            .with("text", "Pi shows this in the Terminal.")
            .with("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        self.events.push(Event::Set(note));
    }
}

/// Why a summary did not come to be.
fn uncompacted(why: &str) -> String {
    format!("It could not compact the conversation: {why}")
}

/// Of items as a whole conversation tells them, a step as it began and as it
/// ended, each once, as it is in the end.
fn once(items: Vec<J>) -> Vec<J> {
    let (mut all, mut at): (Vec<J>, HashMap<String, usize>) = (Vec::with_capacity(items.len()), HashMap::new());
    for item in items {
        match at.get(item.str("id").unwrap_or_default()) {
            Some(&at) => all[at] = item,
            None => {
                at.insert(item.str("id").unwrap_or_default().to_owned(), all.len());
                all.push(item);
            }
        }
    }
    all
}

/// A message as it is typed into Pi's prompt: its words, and the paths of
/// `files`, one a line.
fn typed<'a>(text: &str, files: impl IntoIterator<Item = &'a J>) -> String {
    let mut words: String = text.trim_end().replace("\r\n", "\n").replace('\r', "\n").chars().filter(|&c| matches!(c, '\t' | '\n') || !c.is_control()).collect();
    for path in files.into_iter().filter_map(|file| file.str("path")) {
        if !words.is_empty() {
            words.push('\n');
        }
        words.push_str(path);
    }
    words
}

/// Words as they compare, whatever their spaces and line ends.
fn squash(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `words` went into the prompt behind what a person typed right
/// before, which a busy computer showed only then: together they would be
/// one message. `draft` begins with other letters than they do. A long paste
/// has a mark there in its place, and of many rows Pi may show the last ones
/// alone.
fn behind(draft: &str, words: &str) -> bool {
    let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (there, words) = (letters(draft), letters(words));
    let begins: String = words.chars().take(12).collect();
    !there.starts_with(&begins) && !words.contains(&there) && !draft.trim_start().starts_with("[paste #")
}

/// What Pi's prompt holds, as its screen shows it: the rows between the
/// last two rules drawn across the screen. None where no prompt is there.
pub fn editor(screen: &vt::Screen) -> Option<String> {
    Some(drawn(&rows(screen))?.join("\n"))
}

/// The first row of the prompt: the rule over it.
pub fn field_begins(screen: &vt::Screen) -> Option<usize> {
    Some(ruled(&rows(screen))?.0)
}

fn rows(screen: &vt::Screen) -> Vec<String> {
    let row = |at: usize| -> String { screen.line(at).iter().map(|cell| Some(screen.text(cell)).filter(|t| !t.is_empty()).unwrap_or(" ")).collect() };
    (0..screen.size().1 as usize).map(row).collect()
}

/// Whether something is typed in Pi's prompt and not sent. What Pi asks, or
/// lets choose from, stands between the same rules, and begins with an empty
/// row.
pub fn unsent(screen: &vt::Screen) -> bool {
    field_typed(screen).unwrap_or(false)
}

/// The same, and none where the prompt is not there, or what stands in its
/// place may be a list of Pi's as well as a person's words.
pub fn field_typed(screen: &vt::Screen) -> Option<bool> {
    let draft = editor(screen)?;
    let mut rows = draft.lines().map(|row| !row.trim().is_empty());
    let first = rows.next().unwrap_or(false);
    (first || !rows.any(|row| row)).then_some(first)
}

/// Of rows as a screen shows them, those between its last two rules.
fn drawn(rows: &[String]) -> Option<Vec<String>> {
    let (top, bottom) = ruled(rows)?;
    Some(rows.get(top + 1..bottom)?.iter().map(|r| r.trim_end().to_owned()).collect())
}

/// Where those two rules stand.
fn ruled(rows: &[String]) -> Option<(usize, usize)> {
    // A rule: begins with a line, and is little else.
    let rule = |row: &str| {
        let row = row.trim_end();
        let lines = row.chars().filter(|c| *c == '─').count();
        row.starts_with('─') && lines * 2 >= row.chars().count() && lines >= 8
    };
    let ruled: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| rule(r)).map(|(at, _)| at).collect();
    let (&bottom, rest) = ruled.split_last()?;
    let &top = rest.last()?;
    (bottom > top + 1 && bottom - top <= 40).then_some((top, bottom))
}

impl Driver for Follow {
    /// The program ends, also to give way: what is on its way and not
    /// typed is not, and says so; one typed may have gone.
    fn end(&mut self) {
        Follow::end(self, crate::chat::unsent::NOT_TYPED);
    }

    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn follows(&self) -> bool {
        true
    }

    fn given(&self) -> crate::chat::holds::servers::Given {
        crate::chat::holds::servers::Given { pid: Some(self.told.pid), ..Default::default() }
    }

    fn conversation(&self) -> Option<String> {
        Some(self.told.session.clone()).filter(|s| !s.is_empty())
    }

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

    fn minds(&mut self, at_work: bool) {
        self.watch.minds(at_work);
    }

    fn clients(&mut self, count: usize) {
        self.seen = count > 0;
        self.watch.clients(count);
    }

    /// What Pi wrote down last is read, and what is on its way to it is
    /// over: a message not sent yet goes back, one sent may have come. The
    /// line goes, too: the next Pi comes to one of its own.
    fn slept(&mut self) -> Option<(Watch, Told)> {
        let slept = self.watch.slept()?;
        self.grow();
        // It ended its last turn, though nobody heard so before it slept.
        self.said.finish();
        self.tell(false);
        while let Some(wish) = self.wishes.pop_front() {
            self.done(wish, Err(FELL_ASLEEP.into()));
        }
        for out in std::mem::take(&mut self.out).into_iter().rev() {
            match out.step {
                Step::Lands | Step::Given(_) => self.told_of(out.id, Event::Unsure),
                Step::Begins => {}
                _ if out.id.is_empty() => self.failed(out, FELL_ASLEEP),
                _ => {
                    self.expected.retain(|sent| sent.id != out.id);
                    self.events.push(Event::Unread(out.id));
                }
            }
        }
        if let Some(card) = self.card.take() {
            self.events.push(Event::Set(card.with("state", "gone")));
        }
        self.extension = Extension::new(Line::new(self.watch.terminal, 0));
        Some(slept)
    }

    fn woke(&mut self, watch: &mut Watch, told: &Told) -> Result<(), String> {
        std::mem::swap(&mut self.watch, watch);
        self.extension = Extension::new(Line::new(self.watch.terminal, told.pid));
        self.told.pid = told.pid;
        self.heard(told.clone(), AHEAD);
        Ok(())
    }

    fn fds(&self) -> Vec<RawFd> {
        self.extension.line.fds()
    }

    fn ready(&mut self, fd: RawFd) {
        for heard in self.extension.line.ready(fd) {
            self.hears(heard, Instant::now());
        }
    }

    fn wake(&self) -> Option<Instant> {
        if self.over {
            return Some(Instant::now());
        }
        let typing = self.out.front().filter(|out| out.step != Step::Waits || self.wishes.is_empty()).map(|o| o.at);
        [Some(self.watch.wake()), typing, self.extension.line.wake(), self.wish_wake()].into_iter().flatten().min()
    }

    fn tick(&mut self, now: Instant) {
        let busy = |this: &Self| !this.out.is_empty() || !this.wishes.is_empty();
        if self.watch.left(now) && !busy(self) {
            self.over = true;
            return;
        }
        self.extension.line.tick(now);
        self.listed(now);
        self.wish(now);
        self.typing(now);
        if self.watch.due(now, busy(self)) {
            self.hear(now);
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Typed into the Terminal, one message at a time; the files as their
    /// paths. The turn is the file's.
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        let words = typed(message.text, message.files);
        // Pi's prompt runs all of what begins with `!`, and nothing typed
        // keeps that words there; a message is words, so Pi would run what
        // the person never asked to (a paste, a draft taken up, words handed
        // over, a message from the queue): refused. A command goes as one
        // typed after a `!` into the chat's empty field (`asks`).
        if super::runs(&words).is_some() && !self.goes_whole(message.files) {
            return Err(RUNS.into());
        }
        let now = Instant::now();
        self.expected.push_back(Sent { id: message.id.to_owned(), key: message.key.to_owned(), words: words.clone(), pictures: Vec::new() });
        self.out.push_back(Out { id: message.id.to_owned(), key: message.key.to_owned(), text: message.text.to_owned(), files: message.files.to_vec(), words, step: Step::Waits, at: now, until: now, since: now, unsent: None, behind: None });
        Ok(false)
    }

    /// A line typed after a `!` into the chat's empty field (`shell`):
    /// typed into Pi's prompt with its `!`, as a person runs one there, once
    /// Pi is quiet; `!!` keeps its output from the model. Else what goes in
    /// alone ([`asks`]).
    fn asks(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        if matches!(what, "option" | "compact" | "set-up") {
            return self.asked_for(key, what, request);
        }
        if what != "shell" || request.flag("stop") {
            return Err(crate::chat::asked::NOT_HERE.into());
        }
        let (hidden, command) = super::shell_line(request.str("command").unwrap_or_default()).ok_or("Write the command after the !, on one line.")?;
        if matches!(self.told.status.as_str(), "working" | "blocked") {
            return Err("Pi runs a command once it is quiet. Run it again then.".into());
        }
        let words: String = format!("{}{command}", if hidden { "!!" } else { "!" }).chars().filter(|c| *c == '\t' || !c.is_control()).collect();
        let now = Instant::now();
        self.out.push_back(Out { id: String::new(), key: String::new(), text: words.clone(), files: Vec::new(), words, step: Step::Waits, at: now, until: now, since: now, unsent: None, behind: None });
        Ok(Some(J::obj()))
    }

    fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
        Err("Answer it in the Terminal.".into())
    }

    /// A message not typed yet at all goes back: none of its words was
    /// written.
    fn withdraw(&mut self, id: &str) -> Withdrawn {
        let Some(at) = self.out.iter().position(|out| !out.id.is_empty() && out.id == id && matches!(out.step, Step::Waits | Step::Looks)) else {
            let has = self.expected.iter().any(|sent| sent.id == id);
            return if has { Withdrawn::Not("Take it back in the Terminal: press Alt+↑ there.") } else { Withdrawn::No };
        };
        self.out.remove(at);
        self.expected.retain(|sent| sent.id != id);
        if at == 0 {
            self.next_at(Instant::now());
        }
        Withdrawn::Done
    }

    fn goes_into_turns(&self) -> bool {
        true
    }

    /// One Esc into the Terminal, as a person stops Pi there; never a second
    /// in the same turn.
    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if hard {
            return Err("Pi in a Terminal is stopped with Esc only.".into());
        }
        if !matches!(self.told.status.as_str(), "working" | "blocked") {
            return Ok(());
        }
        let turn = self.said.turn().unwrap_or_default();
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

    fn home(&self) -> Option<PathBuf> {
        home_of(self.told.pid)
    }

    fn opens(&self) -> bool {
        true
    }

    fn may_open(&mut self, what: &Open) -> Result<(), Refusal> {
        self.may_wish(what)
    }

    /// Goes back within Pi's own file, whose tree keeps both ways, so that
    /// the conversation stays the one it is; a new one is another.
    fn open(&mut self, what: Open) -> Result<(), Refusal> {
        self.wish_open(&what)
    }

    fn went_back(&self) -> Option<bool> {
        Some(matches!(self.said.moved, Some(Moved::Back(_))))
    }

    fn takes_a_moment(&self, what: &str) -> bool {
        matches!(what, "option" | "compact")
    }
}

#[cfg(test)]
mod tests {
    use super::{drawn, unsent};

    #[test]
    fn what_is_typed_in_pis_prompt_is_told_from_what_pi_lets_choose() {
        let rule = "─".repeat(60);
        let shows = |middle: &str| {
            let mut screen = vt::Screen::new(60, 16);
            screen.feed(format!("Pi said something.\r\n{rule}\r\n{middle}\r\n{rule}\r\n~/orbit (main)").as_bytes());
            unsent(&screen)
        };
        assert!(shows("fix the list\x1b[7m \x1b[0m") && shows("fix the list\r\n\r\nand the tests"));
        assert!(!shows("\x1b[7m \x1b[0m"));
        // What it asks, and a list of its own, begin with an empty row.
        assert!(!shows("\r\n Allow bash?\r\n\r\n→ Yes\r\n  No\r\n"));
        assert!(!unsent(&vt::Screen::new(60, 16)));
    }

    #[test]
    fn pis_prompt_is_what_stands_between_its_last_two_rules() {
        let rule = "─".repeat(60);
        let rows = |middle: &[&str]| -> Vec<String> {
            let mut rows = vec!["Pi said something.".to_owned(), rule.clone()];
            rows.extend(middle.iter().map(|r| (*r).to_owned()));
            rows.extend([rule.clone(), "~/orbit (main)".to_owned(), "claude-sonnet-4 · 12%".to_owned()]);
            rows
        };
        assert_eq!(drawn(&rows(&["  "])).map(|d| d.join("\n").trim().to_owned()), Some(String::new()));
        assert_eq!(drawn(&rows(&["fix the list", "and the tests"])).map(|d| d.join("\n")), Some("fix the list\nand the tests".to_owned()));
        // Scrolled: its rule tells how many more.
        let mut scrolled = rows(&["line 9"]);
        scrolled[1] = format!("─── ↑ 8 more {}", "─".repeat(50));
        assert_eq!(drawn(&scrolled).map(|d| d.join("\n")), Some("line 9".to_owned()));
        // No prompt: one rule, or none.
        assert_eq!(drawn(&["a".to_owned(), rule.clone(), "b".to_owned()]), None);
        assert_eq!(drawn(&[]), None);
        // A line of text that has a few lines in it is no rule.
        assert_eq!(drawn(&["── a heading of words that goes on and on ──".to_owned(), rule.clone(), "x".to_owned(), rule.clone()]).map(|d| d.join("")), Some("x".to_owned()));
    }
}

/// A line run with `!` whose Pi is not in front, on a clock of the test's
/// own and a stand-in Core.
#[cfg(test)]
mod line {
    use super::super::super::{Driver, Event};
    use super::super::super::watch::{Told, Watch};
    use super::{Follow, J, Line, Out, Step, behind};
    use crate::wire::{Reply, Request};
    use std::os::unix::net::UnixStream;
    use std::time::{Duration, Instant};

    fn told() -> Told {
        Told { agent: "pi".into(), pid: 4242, session: String::new(), folder: "/nowhere".into(), status: "blocked".into(), kind: "auth".into(), message: String::new(), reports: 1, keys: 0, cut: false }
    }

    /// A follower whose Core tells `told`, begun at `start`.
    fn follower(told: Told, start: Instant) -> Follow {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let tells = told.clone();
        std::thread::spawn(move || {
            while let Ok(frame) = crate::wire::receive(&mut theirs, crate::wire::MAX_FRAME) {
                let reply = match Request::decode(&frame) {
                    Some(Request::Talk { .. }) => {
                        let t = tells.clone();
                        Reply::Talk { session: t.session, folder: t.folder, pid: t.pid, status: t.status, kind: t.kind, message: t.message, reports: t.reports, agent: t.agent, keys: t.keys, cut: t.cut }
                    }
                    _ => Reply::Failed { reason: "Not in this test.".into() },
                };
                if crate::wire::send(&mut theirs, &reply.encode()).is_err() {
                    return;
                }
            }
        });
        let nowhere = crate::chat::unsent::state().unwrap().join("line/7.sock");
        Follow::with(Watch::stand_in(7, ours, start), told, Line::at(nowhere, 4242))
    }

    /// What goes in, `text` as message `id`, at `step`.
    fn out(id: &str, text: &str, step: Step, start: Instant) -> Out {
        Out { id: id.into(), key: String::new(), text: text.into(), files: Vec::new(), words: text.into(), step, at: start, until: start + Duration::from_secs(60), since: start, unsent: None, behind: None }
    }

    #[test]
    fn as_pi_falls_asleep_what_was_not_typed_goes_back_and_it_goes_on_with_the_next_one() {
        let start = Instant::now();
        let mut follow = follower(Told { pid: 0, status: crate::asleep::TALK_ASLEEP.into(), ..told() }, start);
        follow.clients(1);
        // The first is on its way; a line of the shell has no message.
        for (id, text, step) in [("m1", "one", Step::Lands), ("m2", "two", Step::Waits), ("", "!make", Step::Waits), ("m3", "three", Step::Waits)] {
            follow.out.push_back(out(id, text, step, start));
        }
        follow.tick(Instant::now());
        let (mut watch, slept) = follow.slept().unwrap();
        assert!(slept.sleeps() && !follow.over() && follow.out.is_empty());
        let said: Vec<String> = follow.events().iter().filter_map(|event| match event {
            Event::Set(item) => item.str("text").map(str::to_owned),
            Event::Unread(id) => Some(format!("{id} back")),
            Event::Unsure(id) => Some(format!("{id} unsure")),
            _ => None,
        }).collect();
        assert_eq!(said, ["m3 back", "!make did not run: It fell asleep before that was done.", "m2 back", "m1 unsure"]);
        follow.woke(&mut watch, &Told { pid: 4343, status: "idle".into(), ..told() }).unwrap();
        assert_eq!((follow.told.pid, follow.told.status.as_str()), (4343, "idle"));
        assert!(watch.hear(start + Duration::from_secs(1)).is_none());
    }

    /// A message goes out only where nothing of the person's stands before
    /// it. How Pi shows one is no reason to hold it: a mark for a long one,
    /// the last rows of many, other spaces, a sign it leaves out.
    #[test]
    fn a_message_behind_letters_that_showed_late_is_told_from_one_that_stands_alone() {
        let long = (1..40).map(|n| format!("line {n} of it")).collect::<Vec<_>>().join("\n");
        for (draft, words) in [
            ("fix the tests", "fix the tests"),
            ("  fix the\n  tests and the docs", "fix the tests\tand the docs"),
            ("[paste #1 +39 lines]", long.as_str()),
            ("[paste #12 1400 chars]", long.as_str()),
            ("line 37 of it\nline 38 of it\nline 39 of it", long.as_str()),
            ("🚀 ship it", "🚀\u{fe0f} ship it"),
            ("Şu dosyayı oku", "Şu dosyayı oku"),
            ("!?", "!?"),
        ] {
            assert!(!behind(draft, words), "{draft}");
        }
        for (draft, words) in [("hfix the tests", "fix the tests"), ("fix the fix the tests", "fix the tests"), ("half a thoughtls", "ls"), ("b1[paste #1 +39 lines]", long.as_str())] {
            assert!(behind(draft, words), "{draft}");
        }
    }

    /// Its file does not say that a turn ends, and it may fall asleep before
    /// anybody looks again how it is.
    #[test]
    fn a_turn_that_pis_file_leaves_open_has_ended_as_pi_falls_asleep() {
        let start = Instant::now();
        let mut follow = follower(Told { pid: 0, status: crate::asleep::TALK_ASLEEP.into(), ..told() }, start);
        follow.clients(1);
        follow.said.line(br#"{"type":"message","id":"e1","parentId":null,"timestamp":"2026-12-16T23:13:13.000Z","message":{"role":"user","content":"Draw"}}"#);
        follow.tick(Instant::now());
        follow.slept().unwrap();
        let ends: Vec<Option<String>> = follow.events().iter().filter_map(|event| match event {
            Event::Set(item) if item.str("kind") == Some("turn") => Some(item.str("end").map(str::to_owned)),
            _ => None,
        }).collect();
        assert_eq!(ends, [None, Some("done".to_owned())]);
    }

    /// As its computer restarted: the Pi that opens the conversation again waits
    /// for a message, and nothing in the file says how the turn before ended.
    #[test]
    fn a_turn_that_ran_in_the_pi_before_this_one_was_cut_off() {
        let row = |at: &str| format!(r#"{{"type":"message","id":"e1","parentId":null,"timestamp":"{at}","message":{{"role":"user","content":"Draw"}}}}"#);
        for (at, how) in [("2026-12-16T23:13:13.000Z", "unknown"), ("2199-12-16T23:13:13.000Z", "done")] {
            let start = Instant::now();
            let mut follow = follower(Told { pid: std::process::id() as i32, status: "idle".into(), kind: String::new(), cut: true, ..told() }, start);
            follow.said.line(row(at).as_bytes());
            follow.read();
            follow.clients(1);
            follow.tick(start + Duration::from_secs(1));
            let (mut ends, mut cut) = (Vec::new(), J::Null);
            for event in follow.events() {
                match event {
                    Event::Set(item) if item.str("kind") == Some("turn") => ends.extend(item.str("end").map(str::to_owned)),
                    Event::State(state) => cut = state.get("cut").cloned().unwrap_or_default(),
                    _ => {}
                }
            }
            assert_eq!((ends.as_slice(), cut), ([how.to_owned()].as_slice(), J::from(true)));
        }
    }

    /// Its file has the next message a moment before its Status does, on a
    /// busy computer a longer one: a turn ended for that left its answer to a
    /// second one.
    #[test]
    fn a_turn_that_pis_file_has_before_its_status_does_is_one_with_its_answer() {
        let at = |status: &str| Told { status: status.into(), kind: String::new(), ..told() };
        let ahead = Duration::from_secs(60);
        let file = crate::chat::unsent::state().unwrap().join("ahead-of-its-status.jsonl");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let row = |id: &str, follows: &str, message: &str| {
            use std::io::Write;
            let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&file).unwrap();
            writeln!(out, r#"{{"type":"message","id":"{id}","parentId":{follows},"timestamp":"2026-12-25T16:11:49.000Z","message":{message}}}"#).unwrap();
        };
        let asked = r#"{"role":"user","content":"Draw"}"#;
        let answered = r#"{"role":"assistant","content":[{"type":"text","text":"Drawn"}],"stopReason":"stop"}"#;
        let turns = |follow: &mut Follow| -> Vec<(String, bool)> {
            follow.events().iter().filter_map(|event| match event {
                Event::Set(item) if item.str("kind") == Some("turn") => Some((item.str("id").unwrap().to_owned(), item.get("end").is_some())),
                _ => None,
            }).collect()
        };
        let turn = |id: &str, ended: bool| (format!("t-{id}"), ended);
        // One left open before the chat was: over. One that began just as the
        // chat did is none of those.
        row("e1", "null", asked);
        let mut follow = follower(at("idle"), Instant::now());
        follow.said.line(format!(r#"{{"type":"message","id":"e0","parentId":null,"timestamp":"{}","message":{asked}}}"#, crate::chat::drive::claude::iso(crate::chat::js::now_ms() - 500.0)).as_bytes());
        follow.read();
        assert_eq!(turns(&mut follow), [turn("e0", false)]);
        let start = Instant::now();
        let mut follow = follower(at("idle"), start);
        follow.grow = super::Grow::at(Some(file.clone()), 0);
        follow.read();
        assert_eq!(turns(&mut follow), [turn("e1", false), turn("e1", true)]);
        // The next has its Status late, and is over with it.
        row("e2", r#""e1""#, asked);
        follow.heard(at("idle"), ahead);
        follow.heard(at("idle"), ahead);
        assert_eq!(turns(&mut follow), [turn("e2", false)]);
        follow.heard(at("working"), ahead);
        row("e3", r#""e2""#, answered);
        follow.heard(at("working"), ahead);
        assert!(turns(&mut follow).is_empty());
        follow.heard(at("done"), ahead);
        assert_eq!(turns(&mut follow), [turn("e2", true)]);
        // One that was answered before anybody saw Pi at work, and one that
        // Pi was at work in and left: over at once.
        row("e4", r#""e3""#, asked);
        row("e5", r#""e4""#, answered);
        follow.heard(at("done"), ahead);
        assert_eq!(turns(&mut follow), [turn("e4", false), turn("e4", true)]);
        row("e6", r#""e5""#, asked);
        follow.heard(at("working"), ahead);
        follow.heard(at("idle"), ahead);
        assert_eq!(turns(&mut follow), [turn("e6", false), turn("e6", true)]);
        // One that Pi never was at work in: over after that while.
        row("e7", r#""e6""#, asked);
        follow.heard(at("idle"), ahead);
        assert_eq!(turns(&mut follow), [turn("e7", false)]);
        follow.left_open(start + 2 * ahead, ahead);
        assert_eq!(turns(&mut follow), [turn("e7", true)]);
        // A message sent after going back is a turn of its own from there,
        // late as its Status is.
        row("e8", r#""e3""#, asked);
        follow.heard(at("idle"), ahead);
        assert_eq!(turns(&mut follow), [turn("e8", false)]);
    }

    #[test]
    fn a_line_run_with_a_bang_runs_within_five_seconds_or_never() {
        let start = Instant::now();
        let mut follow = follower(told(), start);
        follow.clients(1);
        // Refused at its paste: Pi is stopped in its shell.
        let behind = Some((crate::wire::held("Pi", 7), start));
        follow.out.push_back(Out { until: start, behind, ..out("", "!make", Step::Waits, start) });
        let mut now = start;
        let ran = loop {
            follow.tick(now);
            let said: Vec<String> = follow.events().iter().filter_map(|e| match e {
                Event::Set(item) => item.str("text").map(str::to_owned),
                _ => None,
            }).collect();
            if !said.is_empty() {
                break (now, said);
            }
            assert!(now < start + Duration::from_secs(60), "it still waits");
            let wake = follow.wake().unwrap();
            assert!(wake > now);
            now = wake;
        };
        assert_eq!(ran.1, ["!make did not run: Pi was not in front."]);
        assert!(ran.0 >= start + Duration::from_secs(5) && ran.0 <= start + Duration::from_millis(5300), "{:?}", ran.0 - start);
        assert!(follow.out.is_empty());
    }
}
