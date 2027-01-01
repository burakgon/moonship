//! The step before a start's own agent, for one in a chat and for one in a
//! Terminal alike (0.50): its repository is still being cloned, a file is on
//! its way to it, a person is asked whether they trust the folder, or what
//! stayed behind on another computer is brought. Nothing goes to an agent
//! from here: all that is written meanwhile waits in the conversation. Once
//! nothing is awaited any more, the program has the start given its place and
//! becomes what is to stand there (`host::begins`): the chat with the agent
//! itself, or the agent's own program in the same Terminal. What is known of
//! the start lies beside this computer's projects ([`place`]), so that a
//! program that begins in the middle of it goes on where the last one was.

use super::{Driver, Event, Gate, Message};
use crate::chat::js::J;
use crate::chat::talk::Talk;
use crate::chat::{journal, several, title, trust};
use crate::projects::begin::place::{self, How, Placed, Waiting};
use crate::projects::begin::private;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// So often it is looked how far the clone is, whether a file came, and
/// whether somebody said elsewhere that the folder is trusted.
const CLONE: Duration = Duration::from_millis(250);
const FILES: Duration = Duration::from_millis(500);
const ELSEWHERE: Duration = Duration::from_secs(2);
/// So often it is looked whether it has its place.
const PLACE: Duration = Duration::from_millis(50);
/// So long nothing of what stayed behind may come before it is given up.
const SILENCE: Duration = Duration::from_secs(60);
/// The Core closes the Terminal of a start whose clone did not end; where it
/// does not, the program goes by itself after this.
const CLOSES: Duration = Duration::from_secs(3);

/// Notes of its own, by these ids, and where the first stand: how the folder
/// came to be is over everything that is said in it.
const CLONED: (&str, f64) = ("cloned", 0.25);
const AMISS: (&str, f64) = ("cloned-amiss", 0.5);
const COPIED: (&str, f64) = ("copied", 0.75);
const NOT_COPIED: &str = "not-copied";
const NOT_STARTED: &str = "not-started";

/// What a person can choose under them.
const COPY_AGAIN: &str = "copy-again";
const COPY_WITHOUT: &str = "copy-without";
const AGAIN: &str = "start-again";
const HERE: &str = "start-here";

const YET: &str = "It has not started yet.";

#[derive(Debug)]
enum Stage {
    /// Its repository is on its way.
    Cloning,
    /// Somebody is asked about the folder, in this card.
    Asking(J),
    /// They do not trust it, as this note says: the next message asks again.
    Refused(J),
    /// What stayed behind comes, or is given up then.
    Bringing(Instant),
    /// Some of it did not come: the person chooses.
    Missing,
    /// It begins as soon as what was written for it is whole.
    Ready,
    /// It is given its place, on a thread.
    Placing(Receiver<Result<Placed, String>>),
    Placed(Box<Placed>),
    /// It got none, or could not take this one: the person chooses.
    Unplaced(Option<Box<Placed>>),
    /// Its clone did not come to its end.
    Over(Instant),
}

#[derive(Debug)]
pub struct Coming {
    waits: Waiting,
    /// What its agent is called.
    name: &'static str,
    stage: Stage,
    gate: Option<Gate>,
    events: Vec<Event>,
    /// The state of the chat as it was told last.
    told: String,
    /// How far the clone was then, and what is not as it was ordered.
    how: Option<How>,
    amiss: String,
    look: Instant,
    /// The files that came for what waits here, and how many of them the
    /// conversation has.
    came: Vec<(String, String)>,
    taken: usize,
    /// Of what stayed behind: what is still to come, what is here, and what
    /// is not, with why.
    wants: Vec<String>,
    brought: Vec<String>,
    missing: Vec<(String, String)>,
    /// It goes into the project's folder, whatever was ordered.
    here: bool,
    /// What was said of a no before this program began, where nobody asked
    /// again since.
    no: Option<J>,
}

/// `words` within a sentence: without the stop at their end.
fn within(words: &str) -> &str {
    let words = words.trim();
    words.strip_suffix('.').unwrap_or(words)
}

/// The one of `paths`, or how many they are.
fn counted<'a>(mut paths: impl ExactSizeIterator<Item = &'a String>) -> String {
    match paths.len() {
        1 => paths.next().cloned().unwrap_or_default(),
        many => format!("{many} files"),
    }
}

/// The agent that a start's word is for, and what that calls it: none for a
/// shell.
fn known(word: &str) -> (&str, Option<crate::agents::Agent>) {
    let named = word.strip_prefix("chat:").or_else(|| word.strip_prefix("agent:")).unwrap_or(word);
    let named = named.split_once('@').map_or(named, |(agent, _)| agent);
    (named, crate::agents::OFFERED.into_iter().find(|agent| agent.name() == named || agent.chat_name() == named))
}

fn note(id: &str, tone: &str, text: &str) -> J {
    J::obj().with("id", id).with("kind", "note").with("tone", tone).with("text", text)
}

/// `note` with what a person can choose under it. One of before knows the
/// first of `actions` alone.
fn asks(note: J, actions: &[(&str, &str)]) -> J {
    let actions: Vec<J> = actions.iter().map(|(id, name)| J::obj().with("id", *id).with("name", *name)).collect();
    note.with("action", actions.first().cloned().unwrap_or_default()).with("actions", J::Arr(actions))
}

impl Coming {
    /// The conversation of a start that waits, and what brings it on: a new
    /// one with the words it was ordered with.
    pub fn begin(waits: Waiting) -> Result<(Talk, Coming), String> {
        let (named, known) = known(&waits.start.agent);
        let agent = known.map_or(named, |known| known.chat_name());
        // Those whose conversations are named before they begin.
        let session = if matches!(agent, "claude" | "pi") { super::claude::uuid_of(&journal::new_id()?) } else { String::new() };
        let name = match (agent, known) {
            ("", _) => "Terminal",
            _ if super::acp::Acp::agent(agent).is_some() => super::acp::Acp::name(agent),
            (_, Some(known)) => known.title(),
            _ => "Agent",
        };
        let mut head = J::obj()
            .with("chat", waits.chat.as_str())
            .with("agent", agent)
            .with("name", name)
            .with("folder", waits.folder.as_str())
            .with("session", session)
            .with("version", version!())
            .with("created", crate::chat::js::now_ms())
            .with("begin", waits.key.as_str());
        // Opened again once its tab is gone, it goes on where it was: its
        // conversation is in the home of this profile.
        if let Some(through) = known.map(|known| crate::profiles::told(known).profile).filter(|through| !through.is_empty()) {
            head.set("through", through);
        }
        let talk = Talk::create(&waits.chat, head)?;
        Ok(Self::again(waits, talk))
    }

    /// The same, for a conversation `talk` that is there since a program
    /// before this one: that may have ended before it had those words.
    pub fn again(waits: Waiting, mut talk: Talk) -> (Talk, Coming) {
        if let Ok(None) = journal::unsent(&waits.chat) {
            if let Some(first) = waits.first.clone() {
                talk.put(first);
            }
            talk.begins_with(&super::claude::uuid_of(&waits.key), &waits.start);
        }
        talk.waits_on();
        place::takes(&waits.key);
        let agent = talk.head.str("agent").unwrap_or_default();
        // Without an agent it is the setup of its branch that is asked about.
        let name = if agent.is_empty() { "Its setup" } else { title(agent) };
        let owed = talk.head.arr("owed").iter().filter_map(J::as_str).map(str::to_owned).collect();
        let coming = Coming::new(waits, name, owed, talk.refused());
        (talk, coming)
    }

    /// The start `waits`, whose agent is called `name`. `owed` are the files
    /// it was to be given as the program before it ended, `no` what that said
    /// after a no that stands.
    fn new(waits: Waiting, name: &'static str, owed: Vec<String>, no: Option<J>) -> Coming {
        let missing = owed.into_iter().map(|path| (path, "Moonship started again before it came".to_owned())).collect();
        let mut coming = Coming {
            name,
            stage: Stage::Cloning,
            gate: None,
            events: Vec::new(),
            told: String::new(),
            how: None,
            amiss: String::new(),
            look: Instant::now(),
            came: Vec::new(),
            taken: 0,
            wants: Vec::new(),
            brought: Vec::new(),
            missing,
            here: false,
            no,
            waits,
        };
        if coming.waits.clone { coming.cloning() } else { coming.there() }
        coming
    }

    pub fn key(&self) -> &str {
        &self.waits.key
    }

    /// The folder its Terminal is in, which is there.
    pub fn at(&self) -> &str {
        &self.waits.at
    }

    /// Whether it goes on as a chat, and not in the agent's own program.
    pub fn chats(&self) -> bool {
        self.waits.start.chats()
    }

    /// How its agent's own program is given `words` as it starts, where that
    /// was asked for without any.
    pub fn given(&self, words: &str) -> Vec<String> {
        let (named, known) = known(&self.waits.start.agent);
        crate::review::workspaces::first_words(known.map_or(named, |known| known.name()), words)
    }

    /// What is not as it was ordered, for a person to read.
    pub fn amiss(&self) -> &str {
        &self.amiss
    }

    /// Whether something goes on for it without a person: the computer stays
    /// awake for that as for an agent at work.
    pub fn works(&self) -> bool {
        matches!(self.stage, Stage::Cloning | Stage::Bringing(_) | Stage::Placing(_))
    }

    /// The files that came since this was asked last, by the names they were
    /// awaited by.
    pub fn came(&mut self) -> Vec<(String, String)> {
        let new = self.came[self.taken..].to_vec();
        self.taken = self.came.len();
        new
    }

    /// Whether nothing is awaited any more but what is written for it.
    pub fn may_begin(&self) -> bool {
        matches!(self.stage, Stage::Ready)
    }

    /// Has it given its place: `words` are the first of what is said to it.
    pub fn place(&mut self, words: String) {
        let (tx, rx) = mpsc::channel();
        let (key, here, brought) = (self.waits.key.clone(), self.here, self.brought.clone());
        let placed = std::thread::Builder::new().name("place".into()).spawn(move || drop(tx.send(place::place(&key, &words, here, &brought))));
        match placed {
            Ok(_) => self.stage = Stage::Placing(rx),
            Err(e) => self.unplaced(&e.to_string(), None),
        }
    }

    pub fn has_place(&self) -> bool {
        matches!(self.stage, Stage::Placed(_))
    }

    /// The place it was given, once.
    pub fn placed(&mut self) -> Option<Box<Placed>> {
        match std::mem::replace(&mut self.stage, Stage::Ready) {
            Stage::Placed(placed) => Some(placed),
            other => {
                self.stage = other;
                None
            }
        }
    }

    /// It got no place, or could not take the one it has: the person chooses.
    pub fn unplaced(&mut self, said: &str, placed: Option<Box<Placed>>) {
        let what = if self.waits.start.agent.is_empty() { "It" } else { self.name };
        let mut actions = vec![(AGAIN, "Try Again")];
        if self.waits.apart && !self.here && placed.is_none() {
            actions.push((HERE, "Start in the Project Folder"));
        }
        self.events.push(Event::Set(asks(note(NOT_STARTED, "bad", &format!("{what} was not started: {}.", within(said))), &actions)));
        self.stage = Stage::Unplaced(placed);
    }

    /// Looks how far its repository is, and goes on once that is there.
    fn cloning(&mut self) {
        // What cannot be read now is looked at again, and no end.
        let Some(how) = place::how(&self.waits.key) else { return };
        match &how {
            How::Goes { .. } => {}
            How::There(amiss) => {
                self.amiss.clone_from(amiss);
                self.cloned();
                self.there();
            }
            // What waits here is told with why it did not end.
            How::Over => self.stage = Stage::Over(Instant::now() + CLOSES),
        }
        self.how = Some(how);
    }

    /// Says over everything where the folder is from.
    fn cloned(&mut self) {
        let (address, folder) = (self.waits.address.as_str(), self.waits.folder.as_str());
        let whose = address.strip_prefix("github.com/").unwrap_or(address);
        let text = format!("Cloned {whose} to {}", crate::projects::tools::tilde(Path::new(folder)));
        let over = |note: J, at: f64| Event::Set(note.with("at", at).with("turn", J::Null));
        self.events.push(over(note(CLONED.0, "plain", &text).with("of", "clone").with("clone", J::obj().with("address", address).with("folder", folder)), CLONED.1));
        if !self.amiss.is_empty() {
            self.events.push(over(note(AMISS.0, "bad", &self.amiss), AMISS.1));
        }
    }

    /// The folder is there: a person is asked about it before an agent reads
    /// it or a setup runs in it.
    fn there(&mut self) {
        if self.waits.asks {
            self.gate.get_or_insert_with(|| Gate::new(trust::Agent::Other, self.name, &self.waits.folder, None));
            match self.no.take() {
                Some(note) => self.stays_refused(note),
                None => self.ask(),
            }
        } else {
            self.trusted();
        }
    }

    fn ask(&mut self) {
        if let Stage::Refused(note) = &self.stage {
            // What it said stands, with nothing to choose any more.
            self.events.push(Event::Set(note.clone()));
        }
        let Some(mut card) = self.gate.as_mut().and_then(Gate::ask) else { return self.trusted() };
        card.set("folder", self.waits.folder.as_str());
        if !self.waits.address.is_empty() {
            card.set("address", self.waits.address.as_str());
        }
        let private = self.offered();
        if let Some(from) = self.waits.from.as_ref().filter(|_| !private.is_empty()) {
            card.set("private", J::Arr(private.into_iter().map(|(path, size)| J::obj().with("path", path).with("size", size)).collect()));
            card.set("from", from.computer.as_str());
            card.set("root", from.root.as_str());
        }
        self.events.push(Event::Set(card.clone()));
        self.stage = Stage::Asking(card);
    }

    /// The computer it stayed behind on, by its name.
    fn other(&self) -> &str {
        self.waits.from.as_ref().map_or("the other computer", |from| from.computer.as_str())
    }

    /// Of what stayed behind, what the clone has none of.
    fn offered(&self) -> Vec<(String, u64)> {
        let folder = Path::new(&self.waits.folder);
        self.waits.from.iter().flat_map(|from| &from.private).filter(|(path, _)| folder.join(path).symlink_metadata().is_err()).cloned().collect()
    }

    /// The folder is trusted: what is still owed to it is said, else it begins.
    fn trusted(&mut self) {
        self.stage = Stage::Ready;
        if !self.missing.is_empty() {
            self.not_copied();
        }
    }

    /// Somebody said yes to the folder elsewhere: it goes for what waits here
    /// as well.
    fn answered_elsewhere(&mut self) {
        if let Stage::Asking(card) = &self.stage
            && self.gate.as_mut().is_some_and(Gate::answered)
        {
            self.events.push(Event::Set(card.clone().with("state", "gone")));
            self.trusted();
        }
    }

    fn refuse(&mut self) {
        let Some(gate) = &self.gate else { return };
        let note = gate.refused(false);
        self.events.push(Event::NotStarted);
        self.events.push(Event::Set(asks(note.clone(), &[(AGAIN, "Try Again")])));
        self.stays_refused(note);
    }

    /// A no stands, as `note` says, until the person asks again.
    fn stays_refused(&mut self, note: J) {
        self.stage = Stage::Refused(note);
        // The project is one all the same.
        let key = self.waits.key.clone();
        let _ = std::thread::Builder::new().name("stands".into()).spawn(move || place::stands(&key));
    }

    /// The files `paths` are wanted from where they stayed: the client that
    /// said so brings each.
    fn bring(&mut self, paths: Vec<String>) {
        self.missing.clear();
        self.wants = paths;
        self.stage = Stage::Bringing(Instant::now() + SILENCE);
        self.owes();
    }

    /// Keeps what is still to come, for a program that goes on with this.
    fn owes(&mut self) {
        let owed = self.wants.iter().chain(self.missing.iter().map(|(path, _)| path)).map(|path| J::from(path.as_str())).collect();
        self.events.push(Event::Head(J::obj().with("owed", J::Arr(owed))));
    }

    /// One of them, as the client that has it brings it, or why it does not.
    fn brings(&mut self, request: &J) -> Result<(), String> {
        let path = request.str("path").unwrap_or_default();
        let at = self.wants.iter().position(|wanted| wanted == path).ok_or("Nothing waits for that file here.")?;
        let put = match request.str("failed") {
            Some(said) => Err(within(said).to_owned()),
            None => {
                let bytes = request.str("data").and_then(|data| crate::resume::base64(data.as_bytes())).ok_or("That is no file.")?;
                private::put(Path::new(&self.waits.folder), path, &bytes).map_err(str::to_owned)
            }
        };
        let path = self.wants.remove(at);
        match put {
            Ok(()) => self.brought.push(path),
            Err(why) => self.missing.push((path, why)),
        }
        self.stage = Stage::Bringing(Instant::now() + SILENCE);
        self.owes();
        if self.wants.is_empty() {
            self.all_brought();
        }
        Ok(())
    }

    /// Nothing more comes of what is still wanted, for `why`.
    fn gives_up(&mut self, why: &str) {
        let wanted = std::mem::take(&mut self.wants);
        self.missing.extend(wanted.into_iter().map(|path| (path, why.to_owned())));
        self.owes();
        self.all_brought();
    }

    fn all_brought(&mut self) {
        if !self.brought.is_empty() {
            let text = format!("Copied {} from {}", several::named(self.brought.iter().map(String::as_str)), self.other());
            self.events.push(Event::Set(note(COPIED.0, "plain", &text).with("at", COPIED.1).with("turn", J::Null).with("of", "copied")));
        }
        self.trusted();
    }

    /// Names what is not there, and why, before anything goes.
    fn not_copied(&mut self) {
        self.stage = Stage::Missing;
        let without = if self.missing.len() > 1 { "Go On Without Them" } else { "Go On Without It" };
        self.events.push(Event::Set(asks(self.missing_note(), &[(COPY_AGAIN, "Try Again"), (COPY_WITHOUT, without)])));
    }

    fn missing_note(&self) -> J {
        note(NOT_COPIED, "bad", &self.missing.iter().map(|(path, why)| format!("{path} was not copied: {why}.")).collect::<Vec<_>>().join("\n"))
    }

    /// Whether files are still on their way to what waits here.
    fn expects(&self) -> bool {
        self.came.len() < self.waits.start.awaits.len() && !matches!(self.stage, Stage::Placing(_) | Stage::Placed(_) | Stage::Over(_))
    }

    /// How long until it is to be looked again for what nobody tells of here.
    fn looks(&self) -> Option<Duration> {
        let own = match self.stage {
            Stage::Cloning => Some(CLONE),
            Stage::Asking(_) => Some(ELSEWHERE),
            _ => None,
        };
        own.into_iter().chain(self.expects().then_some(FILES)).min()
    }

    /// The state of the chat as its stage has it.
    fn state(&self) -> J {
        let doing = |what: String| J::obj().with("doing", what);
        let failed = |what: String| J::obj().with("failed", what);
        let (phase, held, setup) = match &self.stage {
            Stage::Cloning => ("starting", "clone", J::Null),
            Stage::Asking(_) => ("", "trust", J::Null),
            Stage::Bringing(_) => ("starting", "", doing(format!("Copying {} from {}", counted(self.wants.iter()), self.other()))),
            Stage::Missing => ("", "", failed(format!("Could not copy {} from {}", counted(self.missing.iter().map(|(path, _)| path)), self.other()))),
            Stage::Placing(_) | Stage::Placed(_) => ("starting", "", J::Null),
            Stage::Unplaced(_) => ("", "", failed("It was not started".to_owned())),
            Stage::Refused(_) | Stage::Ready | Stage::Over(_) => ("", "", J::Null),
        };
        let clone = match (&self.stage, &self.how) {
            (Stage::Cloning, Some(How::Goes { percent, waits, stopping })) => {
                let mut clone = J::obj().with("address", self.waits.address.as_str()).with("folder", self.waits.folder.as_str()).with("percent", *percent);
                if !waits.is_empty() {
                    clone.set("waits", waits.as_str());
                }
                if *stopping {
                    clone.set("stopping", true);
                }
                clone
            }
            _ => J::Null,
        };
        let word = |word: &str| if word.is_empty() { J::Null } else { J::from(word) };
        let wants = if matches!(self.stage, Stage::Bringing(_)) { J::Arr(self.wants.iter().map(|path| J::obj().with("path", path.as_str())).collect()) } else { J::Null };
        // A client shows no field of its own where the agent's own program is
        // to have one: `then` says so.
        let then = word(if self.chats() { "" } else { "terminal" });
        J::obj().with("phase", word(phase)).with("held", word(held)).with("setup", setup).with("clone", clone).with("wants", wants).with("then", then)
    }
}

impl Driver for Coming {
    fn begins(&mut self) -> Option<&mut Coming> {
        Some(self)
    }

    /// It is never quiet: it neither rests nor makes way for an update.
    fn busy(&self) -> bool {
        true
    }

    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err(YET.into())
    }

    /// No message goes from here.
    fn blocked(&self) -> bool {
        true
    }

    /// Nobody but `wake` says when it is looked at again.
    fn waits_for_person(&self) -> bool {
        true
    }

    /// Where a shell alone is to open nobody would read what is written.
    fn refuses(&self, _inside: bool, what: &str, _request: &J) -> Option<String> {
        (what == "send" && self.waits.start.agent.is_empty()).then(|| "A shell opens here once the folder is there. Nobody reads a message.".to_owned())
    }

    /// A message after a no asks again. In a chat what that kept back stands
    /// there, for the person to send again; an agent in its Terminal is given
    /// all there is, for nobody sees this conversation after it.
    fn waiting(&mut self) {
        if matches!(self.stage, Stage::Refused(_)) {
            if !self.chats() {
                self.events.push(Event::WaitsAgain);
            }
            self.ask();
        }
    }

    fn wake(&self) -> Option<Instant> {
        let own = match self.stage {
            Stage::Bringing(until) | Stage::Over(until) => Some(until),
            Stage::Placing(_) => Some(Instant::now() + PLACE),
            _ => None,
        };
        own.into_iter().chain(self.looks().map(|_| self.look)).min()
    }

    fn tick(&mut self, now: Instant) {
        if let Some(every) = self.looks().filter(|_| now >= self.look) {
            self.look = now + every;
            if self.expects() {
                self.came.extend(place::came(&self.waits.key).into_iter().skip(self.came.len()));
            }
            match self.stage {
                Stage::Cloning => self.cloning(),
                Stage::Asking(_) => self.answered_elsewhere(),
                _ => {}
            }
        }
        match &mut self.stage {
            Stage::Bringing(until) if now >= *until => {
                self.gives_up(&format!("{} did not send it", self.other()));
            }
            Stage::Placing(rx) => match rx.try_recv() {
                Ok(Ok(placed)) => self.stage = Stage::Placed(Box::new(placed)),
                Ok(Err(why)) => self.unplaced(&why, None),
                Err(TryRecvError::Disconnected) => self.unplaced(crate::projects::CHECK, None),
                Err(TryRecvError::Empty) => {}
            },
            _ => {}
        }
    }

    fn events(&mut self) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.events);
        let state = self.state();
        let text = state.text();
        if self.told != text {
            self.told = text;
            events.push(Event::State(state));
        }
        events
    }

    fn send(&mut self, _message: &Message) -> Result<bool, String> {
        Err(YET.into())
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let yes = self.gate.as_mut().and_then(|gate| gate.answer(ask.str("id").unwrap_or_default(), answer.str("choice").unwrap_or_default())).ok_or("It was withdrawn.")?;
        if !yes {
            self.refuse();
            return Ok(false);
        }
        let mut copy: Vec<String> = Vec::new();
        for path in answer.arr("copy").iter().filter_map(J::as_str) {
            if !copy.iter().any(|known| known == path) && ask.arr("private").iter().any(|one| one.str("path") == Some(path)) {
                copy.push(path.to_owned());
            }
        }
        if copy.is_empty() { self.trusted() } else { self.bring(copy) }
        Ok(false)
    }

    /// Stop ends the clone, and what waits here goes back to whoever ordered
    /// it; or what is being copied.
    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        match self.stage {
            Stage::Cloning => {
                place::stop(&self.waits.key);
                self.cloning();
            }
            Stage::Bringing(_) => self.gives_up("it was stopped"),
            _ => {}
        }
        Ok(())
    }

    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Err(YET.into())
    }

    fn act(&mut self, item: &J, action: &str) -> Result<(), String> {
        let id = item.str("id").unwrap_or_default();
        match (&mut self.stage, id, action) {
            (Stage::Missing, NOT_COPIED, COPY_AGAIN) => {
                let paths = self.missing.iter().map(|(path, _)| path.clone()).collect();
                self.bring(paths);
            }
            (Stage::Missing, NOT_COPIED, COPY_WITHOUT) => {
                // It stays said, with nothing to choose any more.
                self.events.push(Event::Set(self.missing_note()));
                self.missing.clear();
                self.owes();
                self.stage = Stage::Ready;
                return Ok(());
            }
            (Stage::Unplaced(placed), NOT_STARTED, AGAIN | HERE) => {
                self.here |= action == HERE;
                self.stage = placed.take().map_or(Stage::Ready, Stage::Placed);
            }
            (Stage::Refused(note), id, AGAIN) if note.str("id") == Some(id) => {
                self.events.push(Event::WaitsAgain);
                self.ask();
                return Ok(());
            }
            _ => return Err("That is over by now.".into()),
        }
        self.events.push(Event::Gone(vec![id.to_owned()]));
        Ok(())
    }

    fn control(&mut self, what: &str, request: &J) -> Result<(), String> {
        if what == "bring" { self.brings(request) } else { Err(YET.into()) }
    }

    fn over(&self) -> bool {
        matches!(self.stage, Stage::Over(at) if Instant::now() >= at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::begin::{Behind, Start};

    /// A start in a folder of its own that is there and trusted.
    fn waits(name: &str) -> (Waiting, std::path::PathBuf) {
        let folder = std::env::temp_dir().join(format!("ms-coming-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let at = folder.display().to_string();
        let from = Behind { computer: "This Mac".into(), root: "/w/gum".into(), private: vec![(".env".into(), 6)] };
        let start = Start { agent: "chat:claude".into(), ..Start::default() };
        (Waiting { key: "0".repeat(32), chat: String::new(), at: at.clone(), folder: at, address: String::new(), clone: false, asks: false, apart: false, start, from: Some(from), first: None }, folder)
    }

    /// The last of `id` in `events`, and the state of the chat.
    fn told(events: &[Event], id: &str) -> (Option<J>, J) {
        let of = events.iter().rev().find_map(|event| match event {
            Event::Set(item) if item.str("id") == Some(id) => Some(item.clone()),
            _ => None,
        });
        let state = events.iter().rev().find_map(|event| match event {
            Event::State(state) => Some(state.clone()),
            _ => None,
        });
        (of, state.unwrap_or_default())
    }

    #[test]
    fn a_file_that_nobody_sends_is_given_up_after_a_minute_and_named() {
        let (waits, folder) = waits("silent");
        let mut coming = Coming::new(waits, "Claude Code", Vec::new(), None);
        assert!(coming.may_begin());
        coming.bring(vec![".env".into()]);
        let (_, state) = told(&coming.events(), "");
        assert_eq!(state.get("wants").map(J::text), Some(r#"[{"path":".env"}]"#.to_owned()));
        assert_eq!(state.get("setup").and_then(|setup| setup.str("doing")), Some("Copying .env from This Mac"));
        // The clock of the program itself: a second before it gives up on the
        // file, and one after.
        coming.tick(Instant::now() + SILENCE - Duration::from_secs(1));
        assert!(!coming.may_begin() && coming.works());
        coming.tick(Instant::now() + SILENCE + Duration::from_secs(1));
        let (note, state) = told(&coming.events(), NOT_COPIED);
        assert_eq!(note.unwrap().str("text"), Some(".env was not copied: This Mac did not send it."));
        assert!(!coming.may_begin() && !coming.works() && matches!(state.get("wants"), Some(J::Null)));
        // It comes too late: nothing is written behind the person's back.
        let late = J::obj().with("path", ".env").with("data", "S0VZPTEK");
        assert!(coming.control("bring", &late).is_err() && !folder.join(".env").exists());
        coming.act(&J::obj().with("id", NOT_COPIED), COPY_WITHOUT).unwrap();
        assert!(coming.may_begin());
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A clone may take many minutes, and four times a second it is looked how
    /// far it is. One look that could not read that was taken for the end: the
    /// tab closed, with what was written there.
    #[test]
    fn a_look_that_cannot_be_read_ends_no_start_that_waits_for_its_clone() {
        use crate::projects::begin::reads_back::waits_for_a_clone;
        use crate::projects::reads_back::{apart, unread_for_a_moment};
        apart(module_path!(), "a_look_that_cannot_be_read_ends_no_start_that_waits_for_its_clone", |lab| {
            let (key, files) = waits_for_a_clone(lab);
            let (waits, folder) = waits("unread");
            let mut coming = Coming::new(Waiting { key, clone: true, from: None, ..waits }, "Claude Code", Vec::new(), None);
            let mut now = Instant::now();
            let mut waits_on = || {
                now += CLONE;
                coming.tick(now);
                matches!(coming.stage, Stage::Cloning)
            };
            assert!(waits_on(), "before anything went wrong");
            for file in &files {
                assert!(unread_for_a_moment(file, &mut waits_on) && waits_on(), "{file:?}");
            }
            // Where the clone is gone, so is what waited for it.
            std::fs::remove_file(&files[1]).unwrap();
            assert!(!waits_on());
            let _ = std::fs::remove_dir_all(&folder);
        });
    }

    /// What a start was ordered with is in its order alone until its
    /// conversation has it, and that begins in several steps.
    #[test]
    fn a_start_has_its_words_once_at_whichever_step_its_program_ends_or_the_disk_refuses() {
        // As its program does (`chat::program`).
        let begins = || {
            let start = Start { agent: "chat:claude".into(), words: "Fix the login".into(), ..Start::default() };
            let at = std::env::current_dir().unwrap().display().to_string();
            let first = Some(note("made", "plain", "Made it"));
            let waits = Waiting { key: "d".repeat(32), chat: "e".repeat(32), at: at.clone(), folder: at, address: String::new(), clone: false, asks: false, apart: false, start, from: None, first };
            if !journal::exists(&waits.chat) {
                return Coming::begin(waits);
            }
            Talk::open_then(&waits.chat, |_| ()).map(|talk| Coming::again(waits, talk))
        };
        crate::alone::at_every_step(
            |_| {},
            |_| drop(begins()),
            |_, how| {
                for _ in 0..2 {
                    let (mut talk, _) = begins().unwrap_or_else(|why| panic!("{how}: {why}"));
                    assert_eq!(talk.waiting_words(false), "Fix the login", "{how}");
                    talk.kept();
                }
            },
        );
    }

    #[test]
    fn what_was_owed_as_the_program_ended_is_named_by_the_next_one() {
        let (waits, folder) = waits("owed");
        assert!(crate::projects::tools::git_said(&folder, &["init", "--quiet"], Duration::from_secs(20)).ok);
        let mut coming = Coming::new(waits, "Claude Code", vec![".env".into()], None);
        let (note, _) = told(&coming.events(), NOT_COPIED);
        assert_eq!(note.unwrap().str("text"), Some(".env was not copied: Moonship started again before it came."));
        // Copied after all, nothing is owed any more.
        coming.act(&J::obj().with("id", NOT_COPIED), COPY_AGAIN).unwrap();
        coming.control("bring", &J::obj().with("path", ".env").with("data", "S0VZPTEK")).unwrap();
        let events = coming.events();
        assert!(events.contains(&Event::Head(J::obj().with("owed", Vec::new()))), "{events:?}");
        assert_eq!(told(&events, COPIED.0).0.unwrap().str("text"), Some("Copied .env from This Mac"));
        assert!(coming.may_begin() && std::fs::read(folder.join(".env")).unwrap() == b"KEY=1\n");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn stop_ends_the_copying_and_a_start_without_a_place_is_the_persons_to_try_again() {
        let (waits, folder) = waits("stopped");
        let mut coming = Coming::new(Waiting { apart: true, ..waits }, "Claude Code", Vec::new(), None);
        coming.bring(vec![".env".into()]);
        coming.stop(false).unwrap();
        assert_eq!(told(&coming.events(), NOT_COPIED).0.unwrap().str("text"), Some(".env was not copied: it was stopped."));
        coming.act(&J::obj().with("id", NOT_COPIED), COPY_WITHOUT).unwrap();
        coming.unplaced("Choose another name.", None);
        let (note, state) = told(&coming.events(), NOT_STARTED);
        let note = note.unwrap();
        assert_eq!((note.str("text"), note.arr("actions").len()), (Some("Claude Code was not started: Choose another name."), 2));
        assert_eq!(state.get("setup").and_then(|setup| setup.str("failed")), Some("It was not started"));
        assert!(!coming.may_begin());
        coming.act(&J::obj().with("id", NOT_STARTED), HERE).unwrap();
        assert!(coming.may_begin() && coming.here && coming.events().contains(&Event::Gone(vec![NOT_STARTED.into()])));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
