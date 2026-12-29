//! A chat goes on in another folder (0.50), as the person turns it into a
//! project, and comes back from there. Its own program carries that through,
//! whether or not whoever asked still waits: the question of trust may stand
//! for days. First comes that question, where nobody said yes to the folder;
//! then the agent begins there, to see that it takes the conversation up; then
//! this computer's list has it in the project (`core::turn`); and then this
//! program begins itself anew in that folder, in place, as after an update.
//! Until that last step all is as it was, and with a no, or where any of it
//! fails, it stays so.
use super::*;
use crate::agents::Agent;
use crate::chat::drive::back::Fork;
use crate::chat::drive::{Event, Gate, claude, pi};
use crate::chat::talk::{LEFT, ON_ITS_WAY};
use crate::chat::{SetupPlan, trust};
use crate::conversations::moved::{self, Moved as Listed};
use crate::projects::turn::{Made, Moved, NO_WAY_BACK};
use crate::projects::turning::{self as worker, STARTING, ask, waits};
use std::ffi::CString;
use std::sync::mpsc::{Receiver, TryRecvError};

/// Of a plan: the folder of before is gone, and the person chose this one. No
/// list of this computer knows of it, and nothing leads back.
pub(super) const LOST: &str = "lost";
/// How long the agent may take to begin in the other folder.
const BEGINS: Duration = Duration::from_secs(40);
/// How often something under way is looked at.
const LOOK: Duration = Duration::from_millis(40);
/// Where this program could not begin itself anew: when it tries again.
const AGAIN: Duration = Duration::from_secs(1);

/// What a client may ask while the chat is on its way: what it reads, and what
/// it writes for later.
const MEANWHILE: [&str; 26] =
    ["send", "instead", "answer", "stop", "edit", "change", "drop", "move", "now", "draft", "page", "item", "agents", "find", "commands", "picture", "media", "paths", "visual", "file", "part", "look", "copy", "kin", "brief", "export"];

/// What the program knows of a going to another folder.
#[derive(Default)]
pub(super) struct Turning {
    going: Option<Going>,
    /// What the list of old conversations has of it.
    listed: Option<Listed>,
    /// The turns whose steps are looked at for a folder that they made.
    made: Vec<(String, Receiver<Result<J, String>>)>,
}

struct Going {
    /// The press it comes from, and who waits to hear what becomes of it.
    key: String,
    client: Option<RawFd>,
    step: Step,
    /// What this computer's Core is told of it, as whoever asked made it
    /// ready (`turn-moves`).
    plan: J,
    /// What of the head is another there.
    changes: J,
    /// The person was asked first: what comes of it is said in the chat.
    asked: bool,
    /// The agent's own program had the Terminal, and gets it there again.
    terminal: bool,
}

enum Step {
    /// The agent's own program ends, and what was said there is read. One that
    /// comes `back` while its agent still begins where it went waits for that,
    /// but no longer than `until`.
    Returns { back: bool, until: Instant },
    /// The person is asked whether the folder is trusted.
    Asks(Gate, String),
    /// The agent begins there.
    Begins(Box<dyn Driver>, Instant),
    /// The Core is told.
    Goes(Receiver<Result<J, String>>),
    Comes(Receiver<Result<J, String>>),
    /// It is there, or back: who asked hears `told`, and this program begins
    /// anew with the `ports` of its workspace there, once the agent here is
    /// gone.
    There { told: J, ports: Option<u16>, next: Instant },
}

impl Turning {
    pub(super) fn busy(&self) -> bool {
        self.going.is_some()
    }

    /// The client is gone: what it asked goes on all the same.
    pub(super) fn left(&mut self, fd: RawFd) {
        if let Some(going) = self.going.as_mut().filter(|going| going.client == Some(fd)) {
            going.client = None;
        }
    }

    pub(super) fn wake(&self) -> Option<Instant> {
        if !self.made.is_empty() {
            return Some(Instant::now() + LOOK);
        }
        match &self.going.as_ref()?.step {
            Step::Asks(..) => None,
            Step::There { next, .. } => Some((*next).max(Instant::now() + LOOK)),
            _ => Some(Instant::now() + LOOK),
        }
    }
}

pub(super) fn answer(key: &str, result: Result<J, String>) -> String {
    match result {
        Ok(told) => told.with("re", key).with("ok", true),
        Err(why) => J::obj().with("re", key).with("error", why),
    }
    .text()
}

impl Host {
    /// A request about going to another folder, if `value` is one, or anything
    /// that has to wait until that is over: its answer now, or none where that
    /// comes later.
    pub(super) fn turning(&mut self, fd: RawFd, value: &J, who: &Who) -> Option<Option<String>> {
        let what = value.str("do")?;
        let ours = matches!(what, "turn" | "turn-back" | "turn-settled");
        if !ours && (!self.turning.busy() || MEANWHILE.contains(&what)) {
            return None;
        }
        let key = value.str("key").unwrap_or_default();
        let told = if !crate::chat::talk::valid_key(key) {
            Err("A request needs a key: 1 to 96 letters, digits, dots, dashes or underscores.".to_owned())
        } else if !ours {
            Err(ON_ITS_WAY.to_owned())
        } else if who.inside || self.driver.follows() {
            Err("The person turns a conversation into a project themselves.".into())
        } else if what == "turn-settled" {
            self.talk.settle_moved();
            // Who tells it knows it.
            self.talk.take_settled();
            Ok(true)
        } else {
            self.sets_out(fd, key, value, what == "turn-back").map(|()| false)
        };
        match told {
            Ok(true) => Some(Some(answer(key, Ok(J::obj())))),
            Ok(false) => Some(None),
            Err(why) => Some(Some(answer(key, Err(why)))),
        }
    }

    /// It sets out, or comes back, where nothing keeps it here.
    pub(super) fn sets_out(&mut self, fd: RawFd, key: &str, value: &J, back: bool) -> Result<(), String> {
        if let Some(going) = &mut self.turning.going {
            if going.key != key {
                return Err(ON_ITS_WAY.into());
            }
            going.client = Some(fd);
            return Ok(());
        }
        if back && self.talk.moved().is_none() {
            return Err(NO_WAY_BACK.into());
        }
        let why = waits(&self.talk.state(), self.talk.behind_words().is_some());
        if !why.is_empty() && !(back && why == STARTING) {
            return Err(format!("{why}."));
        }
        if self.busy() || self.switching.busy() || self.going.is_some() || self.leaving_front.is_some() || self.reading.is_some() || self.holding.is_some() {
            return Err("It changes now: a moment.".into());
        }
        if self.talk.on_its_way() {
            return Err(crate::chat::talk::KEEPING.into());
        }
        let plan = value.get("plan").cloned().unwrap_or_else(J::obj);
        if !back && plan.str("folder").is_none_or(|folder| !folder.starts_with('/')) {
            return Err(crate::projects::UNKNOWN.into());
        }
        // Where the agent stays where it is, its own program does, too.
        let stays = if back { self.talk.moved_nowhere() } else { plan.flag("stays") };
        let terminal = self.front.is_some() && !stays;
        self.talk.leave();
        self.turning.going = Some(Going { key: key.to_owned(), client: Some(fd), step: Step::Returns { back, until: Instant::now() + BEGINS }, plan, changes: J::obj(), asked: false, terminal });
        if terminal {
            self.come_back();
        }
        self.turns(Instant::now());
        Ok(())
    }

    /// The list of old conversations has this one where it goes on, by the name
    /// its agent gives it there, and none of what it was before.
    pub(super) fn is_listed(&mut self) {
        let now = self.talk.listed_as();
        if now == self.turning.listed {
            return;
        }
        match &now {
            Some(now) => moved::note(now),
            None => moved::forget_chat(&self.talk.chat),
        }
        self.turning.listed = now;
    }

    /// A turn that ended says which folder its agent made in it, where the
    /// conversation has no project: found out on a thread, for the disk and the
    /// list of this computer. What follows an agent's own program in a Terminal
    /// leaves that to the list.
    pub(super) fn finds_made(&mut self) {
        let ended = self.talk.take_ended();
        if let Some(terminal) = held::terminal().filter(|_| !self.driver.follows() || self.front.is_some()) {
            for (turn, items) in ended {
                let (of, folder) = (turn.clone(), self.talk.folder().to_owned());
                self.turning.made.push((turn, tell(move || worker::made_in(terminal, &items, &of, &folder))));
            }
        }
        for (turn, told) in std::mem::take(&mut self.turning.made) {
            match told.try_recv() {
                Err(TryRecvError::Empty) => self.turning.made.push((turn, told)),
                Ok(Ok(made)) => {
                    if let Some(made) = Made::read(&made) {
                        self.talk.made(&turn, &made);
                    }
                }
                _ => {}
            }
        }
    }

    /// The next step, once the one before is over. Looked at from the loop.
    pub(super) fn turns(&mut self, now: Instant) {
        // What the list of this computer has of it is over, too.
        if self.talk.take_settled() && let Some(terminal) = held::terminal() {
            tell(move || ask(&["turn-settled", &terminal.to_string()]).map(J::from));
        }
        let Some(going) = &mut self.turning.going else { return };
        match &mut going.step {
            Step::Returns { back, until } => {
                let back = *back;
                if back && now < *until && waits(&self.talk.state(), false) == STARTING {
                    return;
                }
                if self.front.is_none() && self.leaving_front.is_none() && self.reading.is_none() && self.holding.is_none() || !going.terminal {
                    if back { self.comes() } else { self.asks_first() }
                }
            }
            Step::Asks(gate, card) => {
                let Some(yes) = self.talk.take_said() else { return };
                gate.answer(card, if yes { "trust" } else { "deny" });
                if yes {
                    self.begins_there();
                } else {
                    let name = going.plan.str("folder").and_then(|folder| folder.rsplit('/').next()).unwrap_or_default().to_owned();
                    self.stays_here(&format!("{name} is not trusted. Nothing was changed."));
                }
            }
            Step::Begins(driver, until) => {
                for fd in driver.fds() {
                    driver.ready(fd);
                }
                driver.tick(now);
                let up = driver.events().into_iter().find_map(|event| begun(&event));
                match up {
                    Some(Ok(())) => {
                        driver.rest();
                        self.goes();
                    }
                    Some(Err(why)) => {
                        driver.rest();
                        self.stays_here(&why);
                    }
                    None if now >= *until => {
                        driver.rest();
                        let name = self.talk.head.str("name").unwrap_or("The agent").to_owned();
                        self.stays_here(&format!("{name} did not begin there in {} seconds. Nothing was changed.", BEGINS.as_secs()));
                    }
                    None => {}
                }
            }
            Step::Goes(told) => match told.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(told)) => self.went(told),
                Ok(Err(why)) => self.stays_here(&why),
                Err(TryRecvError::Disconnected) => self.stays_here(crate::projects::UPDATE),
            },
            Step::Comes(told) => match told.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(told)) => self.came(told),
                Ok(Err(why)) => {
                    // The list knows of something that was begun beside it.
                    if why == NO_WAY_BACK {
                        self.talk.arrived();
                        self.talk.settle_moved();
                        self.talk.take_settled();
                    }
                    self.stays_here(&why);
                }
                Err(TryRecvError::Disconnected) => self.stays_here(crate::projects::UPDATE),
            },
            Step::There { next, .. } => {
                if now >= *next && !crate::chat::drive::process::leaving() {
                    *next = now + AGAIN;
                    self.begins_anew();
                }
            }
        }
    }

    /// The question of trust, where nobody said yes to the folder yet; it is
    /// asked in the chat, and whoever pressed hears that.
    fn asks_first(&mut self) {
        let Some(going) = &mut self.turning.going else { return };
        if going.plan.flag("stays") {
            return self.goes();
        }
        let folder = going.plan.str("folder").unwrap_or_default().to_owned();
        let gate = gate(self.talk.head.str("agent").unwrap_or_default(), &folder);
        let Some((gate, card)) = gate.and_then(|mut gate| gate.ask().map(|card| (gate, card))) else { return self.begins_there() };
        let card = if going.plan.flag("made") { card.with("made", true) } else { card }.with("folder", folder);
        going.step = Step::Asks(gate, card.str("id").unwrap_or_default().to_owned());
        going.asked = true;
        let (key, client) = (going.key.clone(), going.client.take());
        self.talk.asks_first(card);
        self.settle();
        self.answers(client, &answer(&key, Ok(J::obj().with("state", "trust"))));
    }

    /// The agent begins there, where it has something of the conversation that
    /// it is to take up: with none of that said to anybody.
    fn begins_there(&mut self) {
        let Some(going) = &mut self.turning.going else { return };
        let begins = changes(&self.talk, &going.plan).and_then(|changes| Ok((begins(&self.talk, &changes)?, changes)));
        match begins {
            Err(why) => self.stays_here(&why),
            Ok((driver, changes)) => {
                going.changes = changes;
                match driver {
                    Some(driver) => going.step = Step::Begins(driver, Instant::now() + BEGINS),
                    None => self.goes(),
                }
            }
        }
    }

    /// This computer's list is told, on a thread: nothing waits for it here.
    fn goes(&mut self) {
        let Some(going) = &mut self.turning.going else { return };
        if going.plan.flag(LOST) {
            self.has_another_place();
            self.went(J::obj());
            self.talk.settle_moved();
            self.talk.take_settled();
            return;
        }
        let Some(terminal) = held::terminal() else { return self.stays_here(crate::projects::UPDATE) };
        let (key, plan) = (going.key.clone(), going.plan.clone().with("chat", true));
        going.step = Step::Goes(tell(move || {
            let told = worker::carry(terminal, &key, &plan)?;
            let ports = told.str("id").and_then(|id| ask(&["ports-of", id]).ok()).and_then(|first| first.parse::<u16>().ok());
            Ok(ports.map_or(told.clone(), |first| told.with("ports", f64::from(first))))
        }));
    }

    /// The list has it there. What the head says is of there from now on, and
    /// this program begins anew, unless its agent was there all along.
    fn went(&mut self, told: J) {
        let Some(going) = &mut self.turning.going else { return };
        let word = |key: &str| going.plan.str(key).unwrap_or_default().to_owned();
        let moved = Moved { folder: word("folder"), from: word("from"), loose: going.plan.arr("loose").iter().filter_map(J::as_str).map(str::to_owned).collect() };
        // How much Pi's copy had as it was made: with more it is not taken
        // away again.
        let had = going.changes.str("session").and_then(|session| pi::copy::asked(session, &moved.folder));
        // The setup of a new branch is the next step there.
        going.changes = SetupPlan::later(told.arr("setups"), going.changes.clone());
        self.talk.goes_on_in(&moved, &going.changes, had);
        let answer = J::obj().with("state", "there").with("id", told.str("id").unwrap_or_default()).with("with", told.get("with").cloned().unwrap_or_default());
        self.ends(answer, told.num("ports"), self.talk.moved_nowhere());
    }

    /// The list has it where it was: so has the head, and the agent there has
    /// its conversation as it left it.
    fn comes(&mut self) {
        let Some(terminal) = held::terminal() else { return self.stays_here(crate::projects::UPDATE) };
        if let Some(going) = &mut self.turning.going {
            going.step = Step::Comes(tell(move || {
                let went = J::parse(&ask(&["turn-back", &terminal.to_string()])?).ok_or(crate::projects::CHECK)?;
                let row = went.arr("was").iter().find(|one| one.num("terminal") == Some(f64::from(terminal))).and_then(|one| one.str("row"));
                let ports = row.and_then(|id| ask(&["ports-of", id]).ok()).and_then(|first| first.parse::<u16>().ok());
                Ok(ports.map_or(went.clone(), |first| went.with("ports", f64::from(first))))
            }));
        }
    }

    fn came(&mut self, went: J) {
        let stays = self.talk.moved_nowhere();
        if self.talk.head.str("agent") == Some("pi") && !stays {
            let had = self.talk.moved().and_then(|moved| moved.num("had")).map(|had| had as usize);
            pi::copy::unmade(&self.talk.chat, self.talk.head.str("session").unwrap_or_default(), self.talk.folder(), had);
        }
        self.talk.comes_back();
        let ports = went.num("ports");
        self.ends(J::obj().with("went", went), ports, stays);
    }

    /// Whoever asked is answered: at once where the agent `stays`, else once it
    /// is gone from here and this program begins anew.
    fn ends(&mut self, told: J, ports: Option<f64>, stays: bool) {
        let Some(going) = &mut self.turning.going else { return };
        if stays {
            let line = answer(&going.key, Ok(told));
            let client = going.client;
            self.turning.going = None;
            self.settle();
            return self.answers(client, &line);
        }
        going.step = Step::There { told, ports: ports.map(|first| first as u16), next: Instant::now() };
        self.driver.rest();
        self.settle();
    }

    /// All is as it was, for `why`: said to whoever asked, and in the chat
    /// where nobody waits for it any more.
    fn stays_here(&mut self, why: &str) {
        let Some(going) = self.turning.going.take() else { return };
        self.talk.arrived();
        if going.asked || going.client.is_none() {
            let id = format!("turn-{}", &crate::chat::journal_id()[..8]);
            self.talk.apply(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", "warn").with("text", why)), self.driver.as_mut());
        }
        if let Some(session) = going.changes.str("session").filter(|_| self.talk.head.str("agent") == Some("pi")) {
            let folder = going.plan.str("folder").unwrap_or_default();
            pi::copy::unmade(&self.talk.chat, session, folder, pi::copy::asked(session, folder));
        }
        let plan = going.plan;
        tell(move || {
            worker::unmake(&plan);
            Ok(J::Null)
        });
        if going.terminal {
            let _ = self.go_to_terminal();
        }
        self.settle();
        self.answers(going.client, &answer(&going.key, Err(why.to_owned())));
    }

    pub(super) fn answers(&mut self, client: Option<RawFd>, line: &str) {
        let Some(fd) = client else { return };
        if let Some(client) = self.clients.get_mut(&fd) {
            client.outbox.extend_from_slice(line.as_bytes());
            client.outbox.push(b'\n');
        }
        self.flush(fd);
    }

    /// This program begins anew where the chat goes on, from its journal.
    fn begins_anew(&mut self) {
        let Some(Going { key, client, step: Step::There { told, ports, .. }, terminal, .. }) = &mut self.turning.going else { return };
        let (line, client, ports, terminal) = (answer(key, Ok(told.clone())), client.take(), *ports, *terminal);
        self.answers(client, &line);
        let folder = self.talk.folder().to_owned();
        let _ = std::env::set_current_dir(&folder);
        self.renewed(&environment(&folder, ports), Some(if terminal { "--terminal" } else { "--moved" }));
    }
}

/// Does `work` on a thread, and tells here what came of it.
fn tell(work: impl FnOnce() -> Result<J, String> + Send + 'static) -> Receiver<Result<J, String>> {
    let (tell, told) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("chat-turns".into()).spawn(move || tell.send(work()));
    told
}

/// The question whether `agent` may work in `folder`, if it asks one at all.
fn gate(agent: &str, folder: &str) -> Option<Gate> {
    Some(match agent {
        "claude" => Gate::new(trust::Agent::Claude, "Claude Code", folder, claude::config_file()),
        "codex" => Gate::new(trust::Agent::Codex, "Codex", folder, trust::codex_config()),
        agent => crate::chat::drive::acp::gate(crate::chat::drive::acp::Acp::agent(agent)?, folder),
    })
}

/// What of the head of `talk` is another as it goes on where `plan` says: the
/// folder, and by what its agent takes the conversation up there. One it was to
/// begin as a copy of another it begins there as well; one in which nothing was
/// said yet begins there.
fn changes(talk: &Talk, plan: &J) -> Result<J, String> {
    let word = |key: &str| talk.head.str(key).unwrap_or_default();
    let (folder, session) = (plan.str("folder").unwrap_or_default(), word("session"));
    let changes = J::obj().with("folder", folder);
    let new = || claude::uuid_of(&crate::chat::journal_id());
    let left = |more: &str| {
        let before = talk.head.arr(LEFT).iter().filter_map(J::as_str).filter(|id| *id != more);
        J::Arr(before.chain(Some(more).filter(|id| !id.is_empty())).map(J::from).collect())
    };
    Ok(match word("agent") {
        // Begun again there by a copy of all of it, under an id of its own.
        "claude" if word("begun") == "yes" || claude::transcript(session).is_some() => {
            changes.with("session", new()).with("begun", "no").with("fork", Fork::of_all(session).json()).with(LEFT, left(session))
        }
        "pi" if pi::copy::waiting(&talk.chat).is_none() && pi::file::file_of(session, talk.folder()).is_some() => {
            let fork = pi::copy::whole(&talk.head)?;
            changes.with("session", new()).with("fork", fork.json()).with(LEFT, left(session))
        }
        // Its server takes the conversation there with the next turn.
        "codex" if !session.is_empty() => changes.with("placed", "yes").with(LEFT, left("")),
        "claude" | "codex" | "pi" => changes,
        // The others stay in the folder they began a conversation in: they
        // begin another, with what was said here in short.
        _ => {
            let items = talk.recent(usize::MAX);
            let said = items.iter().any(|item| item.str("kind") == Some("user") && item.str("state") != Some("waiting"));
            if !said {
                return Ok(changes);
            }
            changes.with("session", "").with(LEFT, left(session)).with(crate::chat::talk::CARRY, crate::chat::brief::moved(word("name"), talk.folder(), folder, &items))
        }
    })
}

/// The agent begun there, with the conversation it is to take up; none where
/// it has nothing to take up, and only has to be on this computer.
fn begins(talk: &Talk, changes: &J) -> Result<Option<Box<dyn Driver>>, String> {
    let head = changes.members().iter().fold(talk.head.clone(), |head, (key, value)| head.with(key, value.clone()));
    let word = |key: &str| head.str(key).filter(|word| !word.is_empty()).map(str::to_owned);
    let (agent, folder) = (head.str("agent").unwrap_or_default(), head.str("folder").unwrap_or_default());
    let known = Agent::offered(agent).or_else(|| crate::chat::drive::acp::Acp::agent(agent));
    if let Some(known) = known.filter(|known| crate::profiles::program(*known).is_none()) {
        return Err(format!("{} is not installed on this computer.", known.title()));
    }
    Ok(match agent {
        "claude" if changes.get("fork").is_some() => {
            // Under an id that nobody else will have: Claude Code keeps
            // nothing of a conversation before something is said in it.
            let mut claude = claude::Claude::new(&talk.chat, folder, &claude::uuid_of(&crate::chat::journal_id()), word("model"), word("effort"), None);
            claude.forked(Fork::of(head.get("fork")));
            claude.knows(&head);
            claude.start()?;
            Some(Box::new(claude))
        }
        "pi" if changes.get("fork").is_some() => {
            let mut pi = pi::Pi::new(&talk.chat, folder, head.str("session").unwrap_or_default(), word("model"), word("effort"));
            pi.forked(&head);
            pi.knows(&head);
            pi.start()?;
            Some(Box::new(pi))
        }
        _ => None,
    })
}

/// Whether an agent that begins has the conversation by now, as `event` of it
/// says: it tells what can be done once it does, and in a note why it does not.
fn begun(event: &Event) -> Option<Result<(), String>> {
    match event {
        Event::State(state) if state.get("can").is_some() => Some(Ok(())),
        Event::Set(note) if note.str("kind") == Some("note") => {
            let said = note.str("text").unwrap_or_default();
            let failed = note.str("tone") == Some("bad") || said.contains("has no record of this conversation");
            failed.then(|| Err(format!("{} Nothing was changed.", said.lines().next().unwrap_or_default())))
        }
        _ => None,
    }
}

/// What this program and its agent find in their environment in `folder`: the
/// variables of the project there and the `ports` of its workspace, in place of
/// those they had; what a profile gives stays.
fn environment(folder: &str, ports: Option<u16>) -> Vec<CString> {
    use std::os::unix::ffi::OsStringExt;
    let (mut env, mut others) = (Vec::new(), Vec::new());
    for (name, value) in std::env::vars_os() {
        match (name.into_string(), value.into_string()) {
            (Ok(name), Ok(value)) => env.push((name, value)),
            (name, value) => {
                let bytes = |word: Result<String, std::ffi::OsString>| word.map_or_else(OsStringExt::into_vec, String::into_bytes);
                others.push([bytes(name), b"=".to_vec(), bytes(value)].concat());
            }
        }
    }
    let names: Vec<String> = env.iter().find(|(name, _)| name == crate::profiles::KEEP).map(|(_, names)| names.split(',').map(str::to_owned).collect()).unwrap_or_default();
    crate::projects::ports::take_out(&mut env);
    crate::projects::variables::take_out(&mut env);
    let profile: Vec<(String, String)> = env.iter().filter(|(name, _)| names.contains(name)).cloned().collect();
    crate::projects::variables::give(&mut env, folder, None, &profile);
    if let Some(first) = ports {
        crate::projects::ports::tell(&mut env, first);
    }
    env.retain(|(name, _)| name != "PWD");
    env.push(("PWD".into(), folder.into()));
    others.extend(env.into_iter().map(|(name, value)| format!("{name}={value}").into_bytes()));
    others.into_iter().filter_map(|pair| CString::new(pair).ok()).collect()
}
