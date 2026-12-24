//! A new workspace's setup in a chat: the first step of the conversation,
//! run by the chat itself before the agent's first process, after the
//! question of trust if there is one. The first words wait under it as
//! queued messages do. It never runs twice by itself: a chat opened again
//! in the middle of it says what is known and offers to run it again.

use super::process::{Guarded, MARK};
use super::watch::{Told, Watch};
use super::{open, Driver, Event, Message};
use crate::chat::holds::servers::Given;
use crate::chat::js::J;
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
}

impl Plan {
    /// As the chat's head keeps it.
    pub fn json(&self) -> J {
        J::obj().with("command", self.command.as_str()).with("root", self.root.as_str()).with("path", self.path.as_str()).with("name", self.name.as_str())
    }

    pub fn of(j: &J) -> Option<Plan> {
        Some(Plan { command: j.str("command")?.to_owned(), root: j.str("root").unwrap_or_default().to_owned(), path: j.str("path").unwrap_or_default().to_owned(), name: j.str("name").unwrap_or_default().to_owned() })
    }
}

enum Phase {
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

/// The setup's step and its note, by these ids in the conversation.
pub const STEP: &str = "setup";
pub const NOTE: &str = "setup-note";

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
    plan: Plan,
    phase: Phase,
    events: Vec<Event>,
    /// Asked the inner driver for the folder's trust.
    asked: bool,
    runs: u32,
    /// What this run said, as its step shows it.
    out: String,
}

impl Setup {
    /// A chat whose setup is still to run.
    pub fn new(inner: Box<dyn Driver>, chat: &str, plan: Plan) -> Setup {
        Setup { inner, chat: chat.to_owned(), plan, phase: Phase::Waiting, events: vec![], asked: false, runs: 0, out: String::new() }
    }

    /// A chat opened again whose setup began (`runs` times) and did not
    /// end where it was seen: it may have run; the person chooses.
    pub fn interrupted(inner: Box<dyn Driver>, chat: &str, plan: Plan, runs: u32) -> Setup {
        let out = "It may have run: the chat ended in the middle of it.".to_owned();
        let mut setup = Setup { inner, chat: chat.to_owned(), plan, phase: Phase::Failed, events: vec![], asked: true, runs, out };
        setup.step("failed", None);
        setup.note("It may have run.");
        setup.ended();
        setup.state(None, Some("Setup failed"));
        setup
    }

    /// A chat opened again whose setup failed before, the person's choice
    /// not yet made: it is still theirs, as the step and the note say.
    pub fn undecided(inner: Box<dyn Driver>, chat: &str, plan: Plan, runs: u32) -> Setup {
        let mut setup = Setup { inner, chat: chat.to_owned(), plan, phase: Phase::Failed, events: vec![], asked: true, runs, out: String::new() };
        setup.state(None, Some("Setup failed"));
        setup
    }

    /// The step as it is now, in no turn: it is before the first.
    fn step(&mut self, state: &str, ms: Option<f64>) {
        let title = if state == "doing" { "Running" } else { "Ran" };
        let mut item = J::obj()
            .with("id", STEP)
            .with("kind", "step")
            .with("turn", J::Null)
            .with("verb", "run")
            .with("title", title)
            .with("what", self.plan.command.as_str())
            .with("state", state);
        if let Some(ms) = ms {
            item.set("ms", ms);
        }
        item.set("out", self.out.as_str());
        self.events.push(Event::Set(item));
    }

    fn note(&mut self, text: &str) {
        let start = J::obj().with("id", "start").with("name", "Start Anyway");
        let again = J::obj().with("id", "again").with("name", "Run Again");
        self.events.push(Event::Set(
            J::obj().with("id", NOTE).with("kind", "note").with("tone", "bad").with("text", text).with("action", start.clone()).with("actions", J::Arr(vec![start, again])),
        ));
    }

    /// What the row says: the setup under way, or that it failed.
    fn state(&mut self, doing: Option<&str>, failed: Option<&str>) {
        let setup = match (doing, failed) {
            (Some(doing), _) => J::obj().with("doing", doing),
            (_, Some(failed)) => J::obj().with("failed", failed),
            _ => J::Null,
        };
        let phase = if doing.is_some() { J::from("starting") } else { J::Null };
        self.events.push(Event::State(J::obj().with("setup", setup).with("phase", phase)));
    }

    /// Tells the journal it begins; it runs at the next tick.
    fn begin(&mut self) {
        self.runs += 1;
        self.events.push(Event::Head(J::obj().with("setupBegan", f64::from(self.runs))));
        self.phase = Phase::Starting;
    }

    /// Tells the journal this run ended, with its step's last state.
    fn ended(&mut self) {
        self.events.push(Event::Head(J::obj().with("setupEnded", f64::from(self.runs))));
    }

    fn run(&mut self) {
        let (reader, writer) = match std::io::pipe() {
            Ok(pair) => pair,
            Err(e) => return self.failed(None, &format!("Moonship could not run the setup: {e}")),
        };
        let plan = &self.plan;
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
        let short = crate::projects::setup::short(&self.plan.command);
        match command.spawn() {
            Ok(child) => {
                drop(command);
                let guard = Guarded::start(child.id() as crate::sys::Pid, &self.chat, &mark);
                let _ = crate::sys::set_nonblocking(reader.as_raw_fd());
                self.events.push(Event::Gone(vec![NOTE.into()]));
                self.out.clear();
                self.step("doing", None);
                self.state(Some(&format!("Setting up: {short}")), None);
                self.phase = Phase::Running { child, out: reader, began: Instant::now(), stopping: None, guard };
            }
            Err(e) => self.failed(None, &format!("Moonship could not run the setup: {e}")),
        }
    }

    fn failed(&mut self, ms: Option<f64>, said: &str) {
        self.phase = Phase::Failed;
        self.step("failed", ms);
        self.note(said);
        self.ended();
        self.state(None, Some("Setup failed"));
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
            self.events.push(Event::Grow { id: STEP.into(), field: "out", text });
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
                self.state(None, None);
            }
            _ if stopped => self.failed(Some(ms), "Setup was stopped."),
            Some(code) => self.failed(Some(ms), &format!("Setup ended with {code}.")),
            None => self.failed(Some(ms), "Setup was stopped."),
        }
    }
}

impl Driver for Setup {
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

    /// Also whether one that failed is run again.
    fn waits_for_person(&self) -> bool {
        self.events.is_empty() && (matches!(self.phase, Phase::Failed) || self.inner.waits_for_person())
    }

    fn waiting(&mut self) {
        self.inner.waiting();
    }

    fn holds(&mut self, held: bool) {
        self.inner.holds(held);
    }

    fn stays(&mut self, ordered: bool) {
        self.inner.stays(ordered);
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

    fn withdraw(&mut self, id: &str) -> bool {
        self.inner.withdraw(id)
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        self.inner.option(id, value)
    }

    fn act(&mut self, item: &J, action: &str) -> Result<(), String> {
        if item.str("id") != Some(NOTE) {
            return self.inner.act(item, action);
        }
        if !matches!(self.phase, Phase::Failed) {
            return Ok(());
        }
        match action {
            // Again past the question of trust, as the first time.
            "again" => {
                self.events.push(Event::Gone(vec![NOTE.into()]));
                self.state(None, None);
                self.asked = false;
                self.phase = Phase::Waiting;
            }
            "start" => {
                self.phase = Phase::Done;
                self.events.push(Event::Gone(vec![NOTE.into()]));
                self.state(None, None);
            }
            _ => return Err("Start Anyway or Run Again.".into()),
        }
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
            let _ = crate::sys::signal_group(child.id() as i32, 9);
            guard.done(b"end");
        }
        self.inner.end();
    }

    fn closed(&mut self) {
        self.inner.closed();
    }

    fn follows(&self) -> bool {
        self.inner.follows()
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

    fn can_go_back(&self) -> bool {
        self.inner.can_go_back()
    }

    fn knows_typed(&self) -> bool {
        self.inner.knows_typed()
    }

    fn go_back(&mut self, back: &super::Back) -> Result<(), String> {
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
}

#[cfg(test)]
mod tests {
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
