//! A new workspace's setup in a chat: the first step of the conversation,
//! run by the chat itself before the agent's first process, after the
//! question of trust if there is one. The first words wait under it as
//! queued messages do. It never runs twice by itself: a chat opened again
//! in the middle of it says what is known and offers to run it again.
//!
//! Work in several repositories has a setup of each: a step of its own for
//! every one, run one after the other, each in its folder. One that fails
//! is run again alone, and those after it wait for the person's choice, as
//! the agent does.

use super::process::{Guarded, MARK};
use super::watch::{Told, Watch};
use super::{open, Driver, Event, Message};
use crate::chat::holds::servers::Given;
use crate::chat::js::J;
use crate::chat::talk::Talk;
use std::io::Read;
use std::os::fd::{AsRawFd, RawFd};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// What a setup runs and for whom: the command, the project's root, the
/// workspace's folder and its name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub command: String,
    pub root: String,
    pub path: String,
    pub name: String,
    /// The repository it is of, where the work has several: empty else.
    pub repository: String,
}

impl Plan {
    /// Takes `value` of `flag`, one of those the Core says the setups with
    /// (`moonship begin`, `moonship chat`): a command begins the next one of
    /// `all`. Whether it is one of them.
    pub fn take(all: &mut Vec<Plan>, flag: &str, value: &str) -> bool {
        if all.last().is_none_or(|last| flag == "--setup" && !last.command.is_empty()) {
            all.push(Plan::default());
        }
        let Some(plan) = all.last_mut() else { return false };
        let said = match flag {
            "--setup" => &mut plan.command,
            "--root" | "--setup-root" => &mut plan.root,
            "--path" | "--setup-path" => &mut plan.path,
            "--name" | "--setup-name" => &mut plan.name,
            _ => return false,
        };
        value.clone_into(said);
        true
    }

    /// Those of `all` that have something to run, each with the name of its
    /// repository where the work has several, as the project lists it.
    pub fn named(mut all: Vec<Plan>) -> Vec<Plan> {
        all.retain(|plan| !plan.command.trim().is_empty());
        let several = all.len() > 1;
        for plan in &mut all {
            let of = crate::projects::repositories::of(&plan.path);
            let known = of.repositories.iter().find(|one| of.several() && one.folder == plan.path).map(|one| one.name.clone());
            let folder = || std::path::Path::new(&plan.path).file_name().and_then(|name| name.to_str()).map(str::to_owned);
            plan.repository = known.or_else(|| folder().filter(|_| several)).unwrap_or_default();
        }
        all
    }

    /// As the chat's head keeps it.
    fn json(&self) -> J {
        let kept = J::obj().with("command", self.command.as_str()).with("root", self.root.as_str()).with("path", self.path.as_str()).with("name", self.name.as_str());
        if self.repository.is_empty() { kept } else { kept.with("repository", self.repository.as_str()) }
    }

    /// Those of a branch that a conversation went to, as the Core `told` them,
    /// in the `head` of its chat: they wait there for its next message, as the
    /// branch may go again until then.
    pub fn later(told: &[J], head: J) -> J {
        let all = Plan::named(told.iter().filter_map(Plan::of).collect());
        if all.is_empty() { head } else { Plan::keep(&all, head).with(LATER, "yes") }
    }

    fn of(j: &J) -> Option<Plan> {
        let text = |key: &str| j.str(key).unwrap_or_default().to_owned();
        Some(Plan { command: j.str("command")?.to_owned(), root: text("root"), path: text("path"), name: text("name"), repository: text("repository") })
    }

    /// `all` in the head of a new chat: the first, and every one where there
    /// are several, of which an earlier Moonship knows nothing.
    pub fn keep(all: &[Plan], head: J) -> J {
        match all {
            [] => head,
            [one] => head.with("setup", one.json()),
            [first, ..] => head.with("setup", first.json()).with("setups", J::Arr(all.iter().map(Plan::json).collect())),
        }
    }

    /// Those the chat of `head` began with.
    fn kept(head: &J) -> Vec<Plan> {
        match head.arr("setups") {
            [] => head.get("setup").and_then(Plan::of).into_iter().collect(),
            all => all.iter().filter_map(Plan::of).collect(),
        }
    }

    /// What it does, on the row: "Setting up: pnpm install", of several
    /// repositories "Setting up web: pnpm install".
    pub fn doing(&self) -> String {
        let short = crate::projects::setup::short(&self.command);
        if self.repository.is_empty() { format!("Setting up: {short}") } else { format!("Setting up {}: {short}", self.repository) }
    }

    /// "Setup", of several repositories "Setup of web".
    fn subject(&self) -> String {
        if self.repository.is_empty() { "Setup".to_owned() } else { format!("Setup of {}", self.repository) }
    }

    /// How it ended: with a code, or stopped.
    pub fn ended(&self, code: Option<i32>) -> String {
        match code {
            Some(code) => format!("{} ended with {code}.", self.subject()),
            None => format!("{} was stopped.", self.subject()),
        }
    }

    /// What the row says once it did.
    pub fn failed(&self) -> String {
        format!("{} failed", self.subject())
    }
}

/// Whether the setups in a chat's head wait for its next message.
const LATER: &str = "setupLater";

enum Phase {
    /// For something to be said.
    Later,
    /// For the folder's trust.
    Waiting,
    /// Its beginning told to the journal, which has it on the disk before
    /// the next tick: then it runs. So a chat that goes in the middle of it
    /// always knows it began.
    Starting,
    /// `stopping` since Stop asked it to end.
    Running { child: Child, out: std::io::PipeReader, began: Instant, stopping: Option<Instant>, guard: Guarded },
    /// It failed, was stopped or may have run: the person chooses.
    Failed,
    /// The agent may start.
    Done,
}

/// The setup's step and its note, by these ids in the conversation. Those of
/// the second repository's have a "-2" behind, and so on.
pub const STEP: &str = "setup";
const NOTE: &str = "setup-note";

/// `id` for the setup at place `at`.
fn at_place(id: &str, at: usize) -> String {
    if at == 0 { id.to_owned() } else { format!("{id}-{}", at + 1) }
}

/// Why what starts the agent is not done yet.
const FIRST: &str = "The agent has not started yet: the setup comes first.";

/// How much of what a setup says its step keeps: its last megabyte.
const OUT_KEPT: usize = 1 << 20;

/// How long a stopped setup has to end before it is made to.
const STOP_WAIT: Duration = Duration::from_secs(3);

pub struct Setup {
    inner: Box<dyn Driver>,
    /// The chat, whose mark its processes carry.
    chat: String,
    /// The setup of each repository that has one, and the place of the one
    /// it is at.
    plans: Vec<Plan>,
    at: usize,
    phase: Phase,
    events: Vec<Event>,
    /// Asked the inner driver for the folder's trust.
    asked: bool,
    /// How many times one of them began.
    runs: u32,
    /// What this run said, as its step shows it.
    out: String,
}

impl Setup {
    /// The setups of a new chat, still to run; its agent alone where there
    /// are none.
    pub fn before(inner: Box<dyn Driver>, chat: &str, plans: Vec<Plan>) -> Box<dyn Driver> {
        if plans.is_empty() { inner } else { Box::new(Setup::new(inner, chat, plans, 0, 0)) }
    }

    /// Those from place `at` on, still to run.
    fn new(inner: Box<dyn Driver>, chat: &str, plans: Vec<Plan>, at: usize, runs: u32) -> Setup {
        Setup { inner, chat: chat.to_owned(), plans, at, phase: Phase::Waiting, events: vec![], asked: false, runs, out: String::new() }
    }

    /// Those of a chat opened again: what is not known to have ended is not
    /// run again by itself, and what had not begun runs as the first time.
    /// Its agent alone where nothing is left of them.
    pub fn again(inner: Box<dyn Driver>, talk: &Talk) -> Box<dyn Driver> {
        let plans = Plan::kept(&talk.head);
        if plans.is_empty() {
            return inner;
        }
        // How many times one began and ended, as the journal has it: what
        // began and did not end may have run.
        let count = |key: &str| talk.head.num(key).filter(|n| *n >= 0. && *n <= f64::from(u32::MAX)).map_or(0, |n| n as u32);
        let (began, ended) = (count("setupBegan"), count("setupEnded"));
        let at = (count("setupAt") as usize).min(plans.len() - 1);
        if began > ended {
            return Box::new(Setup::interrupted(inner, &talk.chat, plans, at, began));
        }
        let state = talk.item(&at_place(STEP, at)).and_then(|step| step.str("state").map(str::to_owned));
        let asks = || talk.item(&at_place(NOTE, at)).is_some_and(|note| note.str("kind") == Some("note"));
        match state.as_deref() {
            // None had begun, as while the question of trust waited: they
            // run once that is answered, as the first time.
            None if began == 0 => {
                let phase = if talk.head.str(LATER) == Some("yes") { Phase::Later } else { Phase::Waiting };
                Box::new(Setup { phase, ..Setup::new(inner, &talk.chat, plans, at, 0) })
            }
            Some("failed") if asks() => Box::new(Setup::undecided(inner, &talk.chat, plans, at, began)),
            _ if at + 1 < plans.len() => Box::new(Setup::new(inner, &talk.chat, plans, at + 1, began)),
            _ => inner,
        }
    }

    /// A chat opened again whose setup at place `at` began, as the last of
    /// `runs`, and did not end where it was seen: it may have run; the
    /// person chooses.
    fn interrupted(inner: Box<dyn Driver>, chat: &str, plans: Vec<Plan>, at: usize, runs: u32) -> Setup {
        let mut setup = Setup { phase: Phase::Failed, asked: true, out: "It may have run: the chat ended in the middle of it.".to_owned(), ..Setup::new(inner, chat, plans, at, runs) };
        setup.step("failed", None);
        let said = if setup.plan().repository.is_empty() { "It may have run.".to_owned() } else { format!("{} may have run.", setup.plan().subject()) };
        setup.note(&said);
        setup.ended();
        setup.state(None, Some(setup.plan().failed()));
        setup
    }

    /// A chat opened again whose setup at place `at` failed before, the
    /// person's choice not yet made: it is still theirs, as the step and the
    /// note say.
    fn undecided(inner: Box<dyn Driver>, chat: &str, plans: Vec<Plan>, at: usize, runs: u32) -> Setup {
        let mut setup = Setup { phase: Phase::Failed, asked: true, ..Setup::new(inner, chat, plans, at, runs) };
        setup.state(None, Some(setup.plan().failed()));
        setup
    }

    /// The one it is at.
    fn plan(&self) -> &Plan {
        &self.plans[self.at]
    }

    /// Whether others wait for the one it is at.
    fn more(&self) -> bool {
        self.at + 1 < self.plans.len()
    }

    /// The step as it is now, in no turn: it is before the first.
    fn step(&mut self, state: &str, ms: Option<f64>) {
        let title = match (self.plan().repository.as_str(), state) {
            ("", "doing") => "Running".to_owned(),
            ("", _) => "Ran".to_owned(),
            (repository, "doing") => format!("Setting up {repository}"),
            (repository, _) => format!("Set up {repository}"),
        };
        let mut item = J::obj()
            .with("id", at_place(STEP, self.at))
            .with("kind", "step")
            .with("turn", J::Null)
            .with("verb", "run")
            .with("title", title)
            .with("what", self.plan().command.as_str())
            .with("state", state);
        if let Some(ms) = ms {
            item.set("ms", ms);
        }
        item.set("out", self.out.as_str());
        self.events.push(Event::Set(item));
    }

    /// Asks what to do about it: where others wait, going on is with them.
    fn note(&mut self, text: &str) {
        let start = J::obj().with("id", "start").with("name", if self.more() { "Go On" } else { "Start Anyway" });
        let again = J::obj().with("id", "again").with("name", "Run Again");
        self.events.push(Event::Set(
            J::obj().with("id", at_place(NOTE, self.at)).with("kind", "note").with("tone", "bad").with("text", text).with("action", start.clone()).with("actions", J::Arr(vec![start, again])),
        ));
    }

    /// What the row says: the setup under way, or that it failed.
    fn state(&mut self, doing: Option<String>, failed: Option<String>) {
        let phase = if doing.is_some() { J::from("starting") } else { J::Null };
        let setup = match (doing, failed) {
            (Some(doing), _) => J::obj().with("doing", doing),
            (_, Some(failed)) => J::obj().with("failed", failed),
            _ => J::Null,
        };
        self.events.push(Event::State(J::obj().with("setup", setup).with("phase", phase)));
    }

    /// Tells the journal it begins, and which; it runs at the next tick.
    fn begin(&mut self) {
        self.runs += 1;
        let began = J::obj().with("setupBegan", f64::from(self.runs));
        self.events.push(Event::Head(if self.at == 0 { began } else { began.with("setupAt", self.at as f64) }));
        self.phase = Phase::Starting;
    }

    /// Tells the journal this run ended, with its step's last state.
    fn ended(&mut self) {
        self.events.push(Event::Head(J::obj().with("setupEnded", f64::from(self.runs))));
    }

    /// Why it could not begin at all.
    fn not_run(&self, why: &std::io::Error) -> String {
        match self.plan().repository.as_str() {
            "" => format!("Moonship could not run the setup: {why}"),
            repository => format!("Moonship could not run the setup of {repository}: {why}"),
        }
    }

    fn run(&mut self) {
        let (reader, writer) = match std::io::pipe() {
            Ok(pair) => pair,
            Err(e) => return self.failed(None, &self.not_run(&e)),
        };
        let plan = self.plan();
        let mut command = crate::projects::setup::runner(&plan.command, &plan.root, &plan.path, &plan.name);
        if let Ok(copy) = writer.try_clone() {
            command.stdout(copy);
        }
        command.stderr(writer);
        // A session of its own: an interactive shell in a group behind the
        // chat's would be stopped for wanting its Terminal; Stop ends the
        // whole group, the shell and all it started.
        crate::sys::own_session(&mut command);
        // Marked as the chat's agents are, and guarded as they are: a chat
        // that goes, even killed, leaves no setup behind.
        let mark = format!("{}/setup.{}.{}", self.chat, std::process::id(), self.runs);
        command.env(MARK, &mark);
        match command.spawn() {
            Ok(child) => {
                drop(command);
                let guard = Guarded::start(child.id() as crate::sys::Pid, &self.chat, &mark);
                let _ = crate::sys::set_nonblocking(reader.as_raw_fd());
                self.events.push(Event::Gone(vec![at_place(NOTE, self.at)]));
                self.out.clear();
                self.step("doing", None);
                self.state(Some(self.plan().doing()), None);
                self.phase = Phase::Running { child, out: reader, began: Instant::now(), stopping: None, guard };
            }
            Err(e) => self.failed(None, &self.not_run(&e)),
        }
    }

    fn failed(&mut self, ms: Option<f64>, said: &str) {
        self.phase = Phase::Failed;
        self.step("failed", ms);
        self.note(said);
        self.ended();
        self.state(None, Some(self.plan().failed()));
    }

    fn read(&mut self) {
        let Phase::Running { out, .. } = &mut self.phase else { return };
        let mut buffer = [0u8; 8192];
        let mut text = Vec::new();
        while let Ok(n @ 1..) = out.read(&mut buffer) {
            text.extend_from_slice(&buffer[..n]);
            if text.len() > 1 << 20 {
                break;
            }
        }
        if !text.is_empty() {
            let text = String::from_utf8_lossy(&text).into_owned();
            self.out.push_str(&text);
            // Its last megabyte, as the conversation keeps it.
            if self.out.len() > OUT_KEPT {
                let mut cut = self.out.len() - OUT_KEPT;
                while !self.out.is_char_boundary(cut) {
                    cut += 1;
                }
                self.out.drain(..cut);
            }
            self.events.push(Event::Grow { id: at_place(STEP, self.at), field: "out", text });
        }
    }

    fn check(&mut self) {
        self.read();
        let Phase::Running { child, began, stopping, guard, .. } = &mut self.phase else { return };
        let Ok(Some(status)) = child.try_wait() else {
            // What does not end for Control-C within a while is made to.
            if stopping.is_some_and(|since| since.elapsed() > STOP_WAIT) {
                let _ = crate::sys::signal_group(child.id() as i32, 9);
            }
            return;
        };
        // One that did its work may leave a server it started, as in a
        // Terminal; of one that failed or was stopped, nothing stays.
        if status.success() {
            guard.done(b"rest");
        } else {
            let _ = crate::sys::signal_group(child.id() as i32, 9);
            guard.done(b"end");
        }
        let ms = began.elapsed().as_secs_f64() * 1000.;
        let stopped = stopping.is_some() || crate::projects::setup::stopped(status);
        match status.code() {
            Some(0) => {
                self.phase = Phase::Done;
                self.step("done", Some(ms));
                self.ended();
                // The next one's turn, else the agent's.
                if self.more() {
                    self.at += 1;
                    self.begin();
                } else {
                    self.state(None, None);
                }
            }
            code => self.failed(Some(ms), &self.plan().ended(code.filter(|_| !stopped))),
        }
    }
}

impl Driver for Setup {
    fn tells_servers(&self) -> bool {
        self.inner.tells_servers()
    }
    fn profile(&self) -> Option<String> {
        self.inner.profile()
    }

    fn goes_on_elsewhere(&mut self) {
        self.inner.goes_on_elsewhere();
    }

    fn goes_by(&mut self, name: &str) {
        self.inner.goes_by(name);
    }

    fn comes_back(&self) -> bool {
        self.inner.comes_back()
    }

    fn busy(&self) -> bool {
        matches!(self.phase, Phase::Starting | Phase::Running { .. }) || self.inner.busy()
    }

    fn rest(&mut self) -> bool {
        self.inner.rest()
    }

    /// Its own program is the agent, too: one stopped or failed lets it.
    fn terminal(&mut self) -> Result<Command, String> {
        if !matches!(self.phase, Phase::Failed | Phase::Done) {
            return Err(FIRST.into());
        }
        self.inner.terminal()
    }

    /// A setup does not go on through a change of form: it is stopped first.
    fn keeps(&self) -> bool {
        matches!(self.phase, Phase::Done) && self.inner.keeps()
    }

    fn steers_anew(&self) -> bool {
        self.inner.steers_anew()
    }

    fn reader(&mut self, after: Option<&str>) -> Box<dyn FnOnce() -> Vec<J> + Send> {
        self.inner.reader(after)
    }

    fn tells(&self) -> Option<&'static str> {
        self.inner.tells()
    }

    fn recorder(&self) -> Option<super::Recorder> {
        self.inner.recorder()
    }

    fn take_up(&mut self, session: &str) -> Result<(), String> {
        self.inner.take_up(session)
    }

    /// A message waits for the setup as for the agent, and for its step
    /// to be told as it ended.
    fn blocked(&self) -> bool {
        !matches!(self.phase, Phase::Done) || !self.events.is_empty() || self.inner.blocked()
    }

    /// Also whether one that failed is run again, or whether anything is said
    /// at all.
    fn waits_for_person(&self) -> bool {
        self.events.is_empty() && (matches!(self.phase, Phase::Failed | Phase::Later) || self.inner.waits_for_person())
    }

    fn waiting(&mut self) {
        if matches!(self.phase, Phase::Later) {
            self.phase = Phase::Waiting;
        }
        self.inner.waiting();
    }

    fn holds(&mut self, held: bool) {
        self.inner.holds(held);
    }

    fn stays(&mut self, ordered: bool) {
        self.inner.stays(ordered);
    }

    fn minds(&mut self, at_work: bool) {
        self.inner.minds(at_work);
    }

    fn outdated(&mut self) -> bool {
        self.inner.outdated()
    }

    fn about(&mut self) {
        self.inner.about();
    }

    fn fds(&self) -> Vec<RawFd> {
        let mut fds = self.inner.fds();
        if let Phase::Running { out, .. } = &self.phase {
            fds.push(out.as_raw_fd());
        }
        fds
    }

    fn ready(&mut self, fd: RawFd) {
        if matches!(&self.phase, Phase::Running { out, .. } if out.as_raw_fd() == fd) {
            self.check();
        } else {
            self.inner.ready(fd);
        }
    }

    fn wake(&self) -> Option<Instant> {
        let ours = match self.phase {
            Phase::Starting => Some(Instant::now()),
            Phase::Running { .. } => Some(Instant::now() + Duration::from_millis(100)),
            Phase::Waiting if !self.asked || !self.inner.waits_for_person() => Some(Instant::now() + Duration::from_millis(250)),
            _ => None,
        };
        match (ours, self.inner.wake()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn tick(&mut self, now: Instant) {
        match self.phase {
            // The question of trust first, if there is one; then it runs.
            Phase::Waiting => {
                if !self.asked {
                    self.asked = true;
                    self.inner.waiting();
                }
                if !self.inner.blocked() {
                    self.begin();
                }
            }
            Phase::Starting => self.run(),
            Phase::Running { .. } => self.check(),
            _ => {}
        }
        self.inner.tick(now);
    }

    fn events(&mut self) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.events);
        events.extend(self.inner.events());
        events
    }

    fn send(&mut self, message: &Message) -> Result<bool, String> {
        self.inner.send(message)
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        self.inner.answer(ask, answer)
    }

    /// Stop ends a setup under way as Control-C does in a Terminal, and
    /// the person chooses; again, or after a while, at once.
    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if let Phase::Running { child, stopping, .. } = &mut self.phase {
            let hard = hard || stopping.is_some();
            let _ = crate::sys::signal_group(child.id() as i32, if hard { 9 } else { 2 });
            stopping.get_or_insert_with(Instant::now);
            return Ok(());
        }
        self.inner.stop(hard)
    }

    fn withdraw(&mut self, id: &str) -> super::Withdrawn {
        self.inner.withdraw(id)
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        self.inner.option(id, value)
    }

    fn act(&mut self, item: &J, action: &str) -> Result<(), String> {
        let note = at_place(NOTE, self.at);
        if item.str("id") != Some(note.as_str()) {
            return self.inner.act(item, action);
        }
        if !matches!(self.phase, Phase::Failed) {
            return Ok(());
        }
        match action {
            "start" if !self.more() => self.phase = Phase::Done,
            // This one alone, or the one that waited for it: past the
            // question of trust, as the first time.
            "again" | "start" => {
                self.at += usize::from(action == "start");
                self.asked = false;
                self.phase = Phase::Waiting;
            }
            _ => return Err("Start Anyway or Run Again.".into()),
        }
        self.events.push(Event::Gone(vec![note]));
        self.state(None, None);
        Ok(())
    }

    fn commands(&mut self) -> J {
        self.inner.commands()
    }

    /// What asks the agent itself starts it, which the setup comes before.
    fn asks(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        let known = what == "listed-agents" || what == "look" && request.str("at") == Some("status");
        if !known && !matches!(self.phase, Phase::Done) {
            return Err(FIRST.into());
        }
        self.inner.asks(key, what, request)
    }

    fn given(&self) -> Given {
        let waits = if matches!(self.phase, Phase::Done) { "" } else { FIRST };
        Given { waits, ..self.inner.given() }
    }

    fn control(&mut self, what: &str, request: &J) -> Result<(), String> {
        self.inner.control(what, request)
    }

    fn end(&mut self) {
        if let Phase::Running { child, guard, .. } = &mut self.phase {
            // A last look is while it is still there.
            guard.done(b"end");
            let _ = crate::sys::signal_group(child.id() as i32, 9);
        }
        self.inner.end();
    }

    fn closed(&mut self) {
        self.inner.closed();
    }

    fn follows(&self) -> bool {
        self.inner.follows()
    }

    fn types(&self) -> bool {
        self.inner.types()
    }

    fn conversation(&self) -> Option<String> {
        self.inner.conversation()
    }

    fn home(&self) -> Option<std::path::PathBuf> {
        self.inner.home()
    }

    fn serves(&mut self, session: &str) -> bool {
        self.inner.serves(session)
    }

    fn helper(&self) -> bool {
        self.inner.helper()
    }

    fn take_back(&mut self, id: &str) -> Result<(), String> {
        self.inner.take_back(id)
    }

    fn go_on(&mut self) -> Result<(), String> {
        self.inner.go_on()
    }

    fn refuses(&self, inside: bool, what: &str, request: &J) -> Option<String> {
        self.inner.refuses(inside, what, request)
    }

    fn over(&self) -> bool {
        self.inner.over()
    }

    fn clients(&mut self, count: usize) {
        self.inner.clients(count);
    }

    fn side(&mut self, step: &J, member: Option<&str>) -> super::side::Lies {
        self.inner.side(step, member)
    }

    fn runs_beside(&mut self, runs: Vec<super::live::Runs>) {
        self.inner.runs_beside(runs);
    }

    fn sub_agents(&mut self) -> Option<super::nested::All> {
        self.inner.sub_agents()
    }

    fn can_go_back(&self) -> bool {
        self.inner.can_go_back()
    }

    fn knows_typed(&self) -> bool {
        self.inner.knows_typed()
    }

    fn goes_into_turns(&self) -> bool {
        self.inner.goes_into_turns()
    }

    fn only_behind(&self) -> bool {
        self.inner.only_behind()
    }

    fn go_back(&mut self, back: &super::Back) -> Result<J, String> {
        self.inner.go_back(back)
    }

    fn undo_back(&mut self, was: &J) -> Result<(), String> {
        self.inner.undo_back(was)
    }

    fn opens(&self) -> bool {
        self.inner.opens()
    }

    fn may_open(&mut self, what: &open::Open) -> Result<(), open::Refusal> {
        self.inner.may_open(what)
    }

    fn open(&mut self, what: open::Open) -> Result<(), open::Refusal> {
        self.inner.open(what)
    }

    fn went_back(&self) -> Option<bool> {
        self.inner.went_back()
    }

    fn takes_a_moment(&self, what: &str) -> bool {
        self.inner.takes_a_moment(what)
    }

    fn slept(&mut self) -> Option<(Watch, Told)> {
        self.inner.slept()
    }

    fn woke(&mut self, watch: &mut Watch, told: &Told) -> Result<(), String> {
        self.inner.woke(watch, told)
    }

    fn asleep(&self) -> bool {
        self.inner.asleep()
    }

    fn begins(&mut self) -> Option<&mut super::coming::Coming> {
        self.inner.begins()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taken(words: &[[&str; 2]]) -> Vec<Plan> {
        let mut all = Vec::new();
        for [flag, value] in words {
            assert!(Plan::take(&mut all, flag, value), "{flag}");
        }
        all
    }

    fn plan(command: &str, repository: &str) -> Plan {
        let path = if repository.is_empty() { "/work/fix-login".to_owned() } else { format!("/work/fix-login/{repository}") };
        Plan { command: command.into(), root: "/dev/web".into(), path, name: "Fix login".into(), repository: repository.into() }
    }

    #[test]
    fn a_command_begins_the_setup_of_the_next_repository() {
        for [root, path, name] in [["--setup-root", "--setup-path", "--setup-name"], ["--root", "--path", "--name"]] {
            let said = |command, folder| [["--setup", command], [root, "/dev/web"], [path, folder], [name, "Fix login"]];
            let one = Plan { path: "/work/fix-login".into(), ..plan("pnpm install", "") };
            let two = Plan { path: "/work/server".into(), ..plan("uv sync", "") };
            assert_eq!(taken(&said("pnpm install", "/work/fix-login")), std::slice::from_ref(&one));
            assert_eq!(taken(&[said("pnpm install", "/work/fix-login"), said("uv sync", "/work/server")].concat()), [one, two]);
        }
        // Whatever comes before its command is said of the first one.
        let [first] = &taken(&[["--root", "/dev/web"], ["--setup", "pnpm install"]])[..] else { panic!() };
        assert_eq!((first.root.as_str(), first.command.as_str()), ("/dev/web", "pnpm install"));
        assert!(!Plan::take(&mut Vec::new(), "--first", "Go"));
    }

    #[test]
    fn a_work_in_one_repository_keeps_and_says_what_it_always_did() {
        let one = plan("pnpm install --frozen-lockfile", "");
        let head = Plan::keep(std::slice::from_ref(&one), J::obj().with("chat", "c"));
        assert_eq!(head.text(), r#"{"chat":"c","setup":{"command":"pnpm install --frozen-lockfile","root":"/dev/web","path":"/work/fix-login","name":"Fix login"}}"#);
        assert_eq!(Plan::kept(&head), std::slice::from_ref(&one));
        assert_eq!([one.doing(), one.ended(Some(1)), one.ended(None), one.failed()], ["Setting up: pnpm install", "Setup ended with 1.", "Setup was stopped.", "Setup failed"]);
        let none = Plan::keep(&[], J::obj().with("chat", "c"));
        assert_eq!((none.text().as_str(), Plan::kept(&none)), (r#"{"chat":"c"}"#, vec![]));
    }

    #[test]
    fn of_several_repositories_each_is_named_and_an_earlier_moonship_finds_the_first() {
        let both = [plan("pnpm install --frozen-lockfile", "web"), plan("uv sync", "server")];
        let head = Plan::keep(&both, J::obj());
        assert_eq!(Plan::kept(&head), both);
        assert_eq!(head.get("setup").and_then(Plan::of), Some(both[0].clone()));
        assert_eq!([both[1].doing(), both[1].ended(Some(1)), both[1].ended(None), both[1].failed()], ["Setting up server: uv sync", "Setup of server ended with 1.", "Setup of server was stopped.", "Setup of server failed"]);
        assert_eq!([0, 1, 2].map(|at| at_place(STEP, at)), ["setup", "setup-2", "setup-3"]);
    }

    /// One that is not handed on answers as an agent that cannot do it: a
    /// chat begun with a setup could not go back, nor stop a Codex whose tab
    /// was closed (0.38).
    #[test]
    fn every_function_of_an_agent_is_handed_on() {
        let names = |source: &str, from: &str| -> Vec<String> {
            let (_, body) = source.split_once(from).expect(from);
            let (body, _) = body.split_once("\n}\n").expect("its end");
            body.lines().filter_map(|line| line.strip_prefix("    fn ")?.split('(').next().map(str::to_owned)).collect()
        };
        let agent = names(include_str!("mod.rs"), "\npub trait Driver {\n");
        assert!(agent.len() > 40, "{agent:?}");
        let left = [("Setup", include_str!("setup.rs")), ("Asleep", include_str!("asleep.rs"))].map(|(between, source)| {
            let own = names(source, &format!("\nimpl Driver for {between} {{\n"));
            (between, agent.iter().filter(|name| !own.contains(name)).collect::<Vec<_>>())
        });
        assert!(left.iter().all(|(_, left)| left.is_empty()), "not handed on: {left:?}");
    }
}
