//! What the Core tells of a conversation that goes on in a Terminal, asked
//! again and again while a client is there: the part every follower has.

use crate::asleep::{TALK_ASLEEP, TALK_NOT_WOKEN, TALK_WAKING};
use crate::chat::js::J;
use crate::consult::{Call, Turn};
use crate::sys::Waits as _;
use crate::wire::{Reply, Request};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// How often the Core is asked while a client is there.
pub const EVERY: Duration = Duration::from_millis(250);
/// The longest pause between two asks, which grows to it from [`EVERY`]
/// while nobody is there and a message waits, or while the Core is out of
/// reach: a follower costs nothing then.
pub const SLOWEST: Duration = Duration::from_secs(1);
/// How long a follower waits for its first client, and how long words that
/// wait may still go with nobody there to see it.
const ALONE: Duration = Duration::from_secs(60);
/// How long it stays once its last client has gone: whoever comes back in
/// that time, from another Terminal or to a phone put away, has the chat as
/// it was left, with what was opened there and the place that was read.
/// Meanwhile it looks once in [`ALONE`] whether its Terminal is still there,
/// and holds what it read.
const LINGERS: Duration = Duration::from_secs(30 * 60);
/// How often it looks with nobody there while sub-agents are at work: the row
/// of its Terminal says how many.
const MINDS: Duration = Duration::from_secs(5);
/// Why a message was not typed: its Terminal was closed.
pub const CLOSED: &str = "The Terminal was closed.";
/// Why a message was not typed: the Core was out of reach for too long.
pub const OUT_OF_REACH: &str = "Moonship could not reach the Terminal for a minute.";
/// How long the Core may be out of reach before the Terminal is taken for
/// gone with it: longer than any update takes.
const AWAY: Duration = Duration::from_secs(60);

/// [`ALONE`], [`LINGERS`] and [`AWAY`], as this program takes them: in a
/// build for tests `MOONSHIP_FOLLOW_MINUTE_MS` gives all three, so that a
/// test need not wait a minute; a release build has nothing that reads it.
#[cfg(debug_assertions)]
fn minutes() -> [Duration; 3] {
    match std::env::var("MOONSHIP_FOLLOW_MINUTE_MS").ok().and_then(|ms| ms.parse().ok()) {
        Some(ms) => [Duration::from_millis(ms); 3],
        None => [ALONE, LINGERS, AWAY],
    }
}

#[cfg(not(debug_assertions))]
fn minutes() -> [Duration; 3] {
    [ALONE, LINGERS, AWAY]
}

/// What the Terminal's program does, as the Core tells it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Told {
    pub agent: String,
    /// The process the conversation goes on in, and its session.
    pub pid: i32,
    pub session: String,
    pub folder: String,
    pub status: String,
    pub kind: String,
    pub message: String,
    pub reports: u64,
    /// How often something was typed into the Terminal.
    pub keys: u64,
    /// It was at work as every program there ended, as at a restart, and has
    /// not gone on since.
    pub cut: bool,
}

impl Told {
    /// Whether its Status says that it works, or asks something meanwhile.
    pub fn works(&self) -> bool {
        matches!(self.status.as_str(), "working" | "blocked")
    }

    /// Whether the agent sleeps, is on its way awake or did not wake: the
    /// Terminal has no process of it then (`crate::asleep`).
    pub fn sleeps(&self) -> bool {
        self.pid == 0 && matches!(self.status.as_str(), TALK_ASLEEP | TALK_WAKING | TALK_NOT_WOKEN)
    }
}

/// How long after the gate was shut the agent's screen shows what was typed
/// right before.
pub const SEEN: Duration = Duration::from_millis(40);

/// How often words that wait for the agent to be in front again try: what
/// the Core read of the Terminal is read anew no sooner.
pub const BEHIND: Duration = Duration::from_secs(1);

/// How long words wait for the agent to be in front again at most, with
/// somebody there to see them go.
pub const HELD_MOST: Duration = Duration::from_secs(10 * 60);

/// Why words that waited for the agent to be in front were not sent: it did
/// not come back within [`HELD_MOST`], or nobody had the chat open for a
/// minute meanwhile. Either way they are not typed by themselves later;
/// `typed` where they were pasted already, and only Return was refused.
pub fn not_sent(agent: &str, alone: bool, typed: bool) -> String {
    let why = if alone { "It was not sent: nobody had this chat open for a minute while it waited.".to_owned() } else { format!("It was not sent: {agent} was not in front again within ten minutes.") };
    if typed { format!("{why} Its words stand unsent in {agent}'s prompt.") } else { why }
}

/// Why a write into the Terminal did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// The agent is stopped, or another program has the Terminal in
    /// front: what was not written waits for it, and the words say so.
    Behind(String),
    Failed(String),
}

impl From<Fault> for String {
    fn from(fault: Fault) -> String {
        match fault {
            Fault::Behind(words) | Fault::Failed(words) => words,
        }
    }
}

/// What came of a write into the Terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrote {
    Yes,
    /// The Terminal tells of another conversation now.
    Elsewhere,
    /// The agent is stopped, or another program has the Terminal in front:
    /// nothing was written, and the words say so. It may take them later.
    Behind(String),
    /// The Terminal could not be written to.
    Not,
    /// The agent has the Terminal in front, and the Core is of before the
    /// gate: it shut none ([`Watch::shut`]).
    Older,
}

impl Wrote {
    /// As a follower takes it: written, or why not.
    pub fn result(self) -> Result<(), Fault> {
        match self {
            Wrote::Yes => Ok(()),
            Wrote::Elsewhere => Err(Fault::Failed(super::ELSEWHERE.into())),
            Wrote::Behind(words) => Err(Fault::Behind(words)),
            Wrote::Not => Err(Fault::Failed("The Terminal could not be written to.".into())),
            Wrote::Older => Err(Fault::Failed(crate::who::OLDER.into())),
        }
    }
}

/// Why the Core did not do what the chat of a Helper asked of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmet {
    /// It said no, in these words.
    Refused(String),
    /// It could not be reached: nothing was asked.
    Away,
    /// It was asked and lost before it answered: it may have done it.
    Unanswered,
}

#[derive(Debug)]
pub struct Watch {
    pub terminal: u32,
    /// The folder of the account the Claude Code there runs under, once that
    /// is known: the keys its person chose lie in it.
    pub account: Option<std::path::PathBuf>,
    core: Option<UnixStream>,
    /// This connection has the Terminal's gate shut.
    shut: bool,
    /// Something else was typed there as it asked for that last.
    taken: bool,
    /// What the Core told of the agent as it was asleep: its follower hears
    /// none of it, and gives the watch away for it ([`Watch::slept`]).
    slept: Option<Told>,
    /// Whether it was cut off, as the Core told last (`Told::cut`).
    pub cut: bool,
    /// How the Core is reached anew once its connection broke.
    reach: fn() -> Option<UnixStream>,
    /// When the Core is asked next, and the pause after that ask.
    next: Instant,
    pause: Duration,
    clients: usize,
    /// Something is ordered there for later: it does not end for want of a
    /// client.
    stays: bool,
    /// Sub-agents are at work there: it looks on for its row, and does not end
    /// before they do.
    minds: bool,
    alone: Option<Instant>,
    /// A client was there.
    came: bool,
    /// Since when the Core could not be reached, every time it was asked.
    away: Option<Instant>,
    /// How long it waits for its first client, for one to come back, and
    /// for the Core.
    alone_for: Duration,
    lingers_for: Duration,
    away_for: Duration,
    /// The follower's last turn, and whether something of it waited on the
    /// Terminal then: it stays for that with nobody there.
    served: Instant,
    busy: bool,
}

/// The turn's `now`, moved on by what its work since `began` took: what
/// comes next is set from there, so that work that waited on the Core never
/// leaves it in the past.
pub fn worked(now: Instant, began: Instant) -> Instant {
    now + began.elapsed()
}

/// The ask of the Core, or why there is none.
fn ask(core: &mut UnixStream, terminal: u32) -> std::io::Result<Result<Told, String>> {
    match crate::cli::exchange(core, &Request::Talk { id: terminal })? {
        Reply::Talk { session, folder, pid, status, kind, message, reports, agent, keys, cut } => Ok(Ok(Told { agent, pid, session, folder, status, kind, message, reports, keys, cut })),
        Reply::Failed { reason } => Ok(Err(reason)),
        _ => Ok(Err("This Moonship cannot show a Terminal's conversation.".into())),
    }
}

/// Whether Terminal `terminal` has a chat of its own, or one that only begins:
/// it may not listen yet.
pub fn has_its_own(terminal: u32) -> bool {
    core().is_some_and(|mut core| matches!(ask(&mut core, terminal), Ok(Err(why)) if [crate::chat::HOLDS, crate::chat::BEGINS].contains(&why.as_str())))
}

fn core() -> Option<UnixStream> {
    let core = crate::cli::connect_running().ok().flatten()?;
    let _ = core.reads_within(Some(Duration::from_secs(2)));
    Some(core)
}

impl Watch {
    /// The conversation in Terminal `terminal`, as the Core tells of it.
    pub fn open(terminal: u32) -> Result<(Watch, Told), String> {
        let mut reached = core().ok_or("Moonship is not running.")?;
        let told = ask(&mut reached, terminal).map_err(|e| e.to_string())??;
        let [alone_for, lingers_for, away_for] = minutes();
        Ok((Watch { alone_for, lingers_for, away_for, cut: told.cut, ..Watch::with(terminal, Some(reached), core, Instant::now()) }, told))
    }

    /// One that asks `core`, and reaches the Core anew by `reach`, with
    /// nobody there since `now`.
    fn with(terminal: u32, core: Option<UnixStream>, reach: fn() -> Option<UnixStream>, now: Instant) -> Watch {
        Watch { terminal, account: None, core, shut: false, taken: false, slept: None, cut: false, reach, next: now, pause: EVERY, clients: 0, alone: Some(now), came: false, away: None, alone_for: ALONE, lingers_for: LINGERS, away_for: AWAY, served: now, busy: false, stays: false, minds: false }
    }

    /// One whose Core is `core` alone, from `now`: none is reached anew.
    #[cfg(test)]
    pub fn stand_in(terminal: u32, core: UnixStream, now: Instant) -> Watch {
        Watch::with(terminal, Some(core), || None, now)
    }

    /// Asks the Core: what it tells, or why there is no conversation any
    /// more; nothing while the Core is away, as for an update: the next is
    /// asked. Nor once the agent sleeps, which is not its follower's to
    /// tell of.
    pub fn hear(&mut self, now: Instant) -> Option<Result<Told, String>> {
        match self.hear_all(now) {
            Some(Ok(told)) if told.sleeps() => {
                self.slept = Some(told);
                None
            }
            heard => heard,
        }
    }

    /// The same, also of an agent that sleeps.
    pub fn hear_all(&mut self, now: Instant) -> Option<Result<Told, String>> {
        let began = Instant::now();
        if self.core.is_none() {
            self.core = (self.reach)();
        }
        let heard = self.core.as_mut().and_then(|core| ask(core, self.terminal).ok());
        if let Some(heard) = &heard {
            self.away = None;
            self.cut = heard.as_ref().is_ok_and(|told| told.cut);
        } else {
            self.lose();
            self.away.get_or_insert(now);
        }
        // Asked again soon for a client the Core answers; else each time a
        // while later, up to a second: a pause after this ask began, and
        // half of one at least after it ended, however long it waited. Once
        // in a minute where nobody was there for that long, more often for
        // the number in its row.
        self.pause = match heard {
            Some(_) if self.clients > 0 => EVERY,
            Some(_) if self.minds && !self.busy => MINDS,
            _ if self.unseen(now) && !self.busy => self.alone_for,
            _ => (self.pause * 2).clamp(EVERY, SLOWEST),
        };
        self.next = (now + self.pause).max(worked(now, began) + self.pause / 2);
        heard
    }

    /// Once the agent sleeps: what the Core told of that, and the watch
    /// itself, for whoever shows the conversation until it wakes. One that
    /// asks nobody stays in its place.
    pub fn slept(&mut self) -> Option<(Watch, Told)> {
        let told = self.slept.take()?;
        self.let_go();
        let nobody = Watch::nobody(self.terminal);
        Some((std::mem::replace(self, nobody), told))
    }

    /// Whether it was cut off, for the chat's state, which offers to go on
    /// then: null takes back what was told before.
    pub fn cut_off(&self) -> J {
        if self.cut { J::from(true) } else { J::Null }
    }

    /// One that asks nobody.
    pub fn nobody(terminal: u32) -> Watch {
        Watch::with(terminal, None, || None, Instant::now())
    }

    /// The key that sends what stands in the prompt there.
    pub fn sends(&self) -> Vec<u8> {
        self.account.as_deref().map_or_else(|| b"\r".to_vec(), super::follow::sends::key)
    }

    /// A client has a minute to come from `now` on, as from the beginning.
    pub fn anew(&mut self, now: Instant) {
        self.alone = self.alone.map(|_| now);
    }

    /// Whether the Core has not been reached for longer than an update
    /// takes, however often it was asked: the Terminal is gone with it.
    pub fn lost(&self, now: Instant) -> bool {
        self.away.is_some_and(|since| now >= since + self.away_for)
    }

    /// Whether the Core says Terminal `terminal` is gone, by `reason`.
    pub fn closed(reason: &str) -> bool {
        reason.starts_with("no terminal ")
    }

    /// The connection to the Core broke: the gate it had shut is open.
    fn lose(&mut self) {
        (self.core, self.shut) = (None, false);
    }

    /// The process of the agent the Terminal tells of, where `there` holds of
    /// what the Core tells right now.
    fn agent(&mut self, there: impl Fn(&Told) -> bool) -> Result<i32, Wrote> {
        if self.core.is_none() {
            self.core = (self.reach)();
        }
        let core = self.core.as_mut().ok_or(Wrote::Not)?;
        match ask(core, self.terminal) {
            // What goes in waits for the one that wakes.
            Ok(Ok(told)) if told.sleeps() => {
                (self.away, self.slept) = (None, Some(told));
                Err(Wrote::Not)
            }
            Ok(Ok(told)) if there(&told) => Ok(told.pid),
            Ok(_) => {
                self.away = None;
                Err(Wrote::Elsewhere)
            }
            Err(_) => {
                self.lose();
                Err(Wrote::Not)
            }
        }
    }

    /// Asks the Core for `request`, which it refuses in the words of
    /// [`Wrote`]. None where it is of before such a request.
    fn told(&mut self, request: &Request) -> Option<Wrote> {
        let Some(core) = self.core.as_mut() else { return Some(Wrote::Not) };
        let answer = crate::cli::exchange(core, request);
        if answer.is_ok() {
            self.away = None;
        }
        Some(match answer {
            Ok(Reply::Failed { reason }) if reason == "malformed request" => return None,
            Ok(Reply::Failed { reason }) if reason.ends_with(crate::wire::BEHIND) => Wrote::Behind(reason),
            Ok(Reply::Failed { reason }) if reason == crate::wire::ELSEWHERE => Wrote::Elsewhere,
            Ok(Reply::Failed { reason }) => {
                // The Core opened the gate by itself.
                if reason == crate::wire::OPENED {
                    self.shut = false;
                }
                self.taken = reason == crate::wire::TAKEN;
                Wrote::Not
            }
            Ok(_) => Wrote::Yes,
            Err(_) => {
                self.lose();
                Wrote::Not
            }
        })
    }

    /// Writes into the Terminal, as keys typed there, if `there` holds of
    /// what the Core tells of it right before, and only while the agent it
    /// tells of has the Terminal in front: the Core refuses words for an
    /// agent stopped with Ctrl-Z, or behind another program, which would
    /// land on a shell's command line, and says so.
    pub fn write(&mut self, bytes: &[u8], there: impl Fn(&Told) -> bool) -> Wrote {
        let pid = match self.agent(there) {
            Ok(pid) => pid,
            Err(wrote) => return wrote,
        };
        let words = Request::WriteFor { id: self.terminal, pid, bytes: bytes.to_vec() };
        let had = self.shut;
        let wrote = self.told(&words);
        // The gate it had shut opened by itself meanwhile: this goes in all
        // the same, among what others type, as without a gate.
        if had && !self.shut && self.core.is_some() {
            let _ = self.told(&Request::Gate { id: self.terminal, pid, shut: false });
            return self.told(&words).unwrap_or(Wrote::Not);
        }
        // A Core of before 0.29 knows no such request: the follower, on the
        // same computer, reads the agent's own terminal, where it has one.
        wrote.unwrap_or_else(|| {
            self.away = None;
            let stopped = crate::sys::process(pid).is_some_and(|agent| agent.tty.is_some() && agent.foreground != agent.group);
            if stopped {
                return Wrote::Behind(crate::wire::behind("The agent", self.terminal));
            }
            if bytes.is_empty() {
                return Wrote::Yes;
            }
            self.told(&Request::Write { id: self.terminal, bytes: bytes.to_vec() }).unwrap_or(Wrote::Not)
        })
    }

    /// Shuts the Terminal's gate, if `there` holds as for [`Watch::write`]:
    /// from now on what anyone else types there is kept in its order, and
    /// passed on once the gate is open (`core::gate`). What was typed right
    /// before stands on the agent's screen [`SEEN`] later. The Core opens it
    /// by itself a second and a half after what was written last through it.
    pub fn shut(&mut self, there: impl Fn(&Told) -> bool) -> Wrote {
        let pid = match self.agent(&there) {
            Ok(pid) => pid,
            Err(wrote) => return wrote,
        };
        self.taken = false;
        let wrote = self.told(&Request::Gate { id: self.terminal, pid, shut: true });
        self.shut = wrote == Some(Wrote::Yes);
        wrote.unwrap_or_else(|| match self.front(there) {
            Wrote::Yes => Wrote::Older,
            other => other,
        })
    }

    /// Whether the gate could not be shut last since something else is typed
    /// there.
    pub fn taken(&self) -> bool {
        self.taken
    }

    /// Opens the gate again: what was kept goes on, in its order. Nothing to
    /// do where it is open.
    pub fn let_go(&mut self) {
        if std::mem::take(&mut self.shut) {
            let _ = self.told(&Request::Gate { id: self.terminal, pid: 0, shut: false });
        }
    }

    /// Writes while the gate is shut, as `write` does, and not at all once
    /// it is not: the Core opened it, or its connection was lost, and what
    /// goes in now lands among what others type.
    pub fn write_alone(&mut self, bytes: &[u8], there: impl Fn(&Told) -> bool) -> Wrote {
        if !self.shut {
            return Wrote::Not;
        }
        let pid = match self.agent(there) {
            Ok(pid) => pid,
            Err(wrote) => return wrote,
        };
        let wrote = self.told(&Request::WriteFor { id: self.terminal, pid, bytes: bytes.to_vec() }).unwrap_or(Wrote::Older);
        if !self.shut {
            let _ = self.told(&Request::Gate { id: self.terminal, pid, shut: false });
        }
        wrote
    }

    /// Whether the agent of the Terminal's conversation has it in front
    /// now, as a write would find it, with nothing written: a `WriteFor`
    /// of no bytes, which the Core answers after its checks and never hands
    /// on. A Core of 0.28 knows no `WriteFor`: the agent's own terminal is
    /// read here then.
    pub fn front(&mut self, there: impl Fn(&Told) -> bool) -> Wrote {
        self.write(&[], there)
    }

    /// Tells the Core that the program in process `pid` shows `session` now,
    /// which works in `folder`: it hears that from the program late, or not
    /// at all. One of before goes by what it finds itself.
    pub fn shows(&mut self, pid: i32, session: &str, folder: &str) {
        let _ = self.told(&Request::Shows { id: self.terminal, pid, session: session.into(), folder: folder.into() });
    }

    /// What the conversation of the Terminal goes by for its clients, as the
    /// Core tells them.
    pub fn known_as(&mut self) -> Option<String> {
        match crate::cli::exchange(self.core.as_mut()?, &Request::Layout) {
            Ok(Reply::Sidebar(told)) => told.talks.into_iter().find(|(id, _)| *id == self.terminal).map(|(_, session)| session),
            Ok(_) => None,
            Err(_) => {
                self.lose();
                None
            }
        }
    }

    /// Asks the Core for the turns of a Helper, or for what the person does
    /// with it: the turns it tells of then.
    pub fn consult(&mut self, call: Call) -> Result<Vec<Turn>, Unmet> {
        if self.core.is_none() {
            self.core = (self.reach)();
        }
        let core = self.core.as_mut().ok_or(Unmet::Away)?;
        match crate::cli::exchange(core, &Request::Consult(call)) {
            Ok(Reply::Turns(turns)) => Ok(turns),
            Ok(Reply::Failed { reason }) => Err(Unmet::Refused(reason)),
            Ok(_) => Err(Unmet::Refused("This Moonship cannot show a Helper's conversation.".into())),
            Err(_) => {
                self.lose();
                Err(Unmet::Unanswered)
            }
        }
    }

    /// How many clients there are now.
    pub fn clients(&mut self, count: usize) {
        if count == self.clients {
            return;
        }
        if count > 0 && self.clients == 0 {
            (self.next, self.pause) = (Instant::now(), EVERY);
        }
        self.clients = count;
        self.came |= count > 0;
        self.alone = (count == 0).then(Instant::now);
    }

    /// Whether the Core is to be asked now: for a client, for what is `busy`
    /// without one, or, now and then, whether the Terminal is still there
    /// for one to come back to. Each turn of the follower tells it, after
    /// what the turn did.
    pub fn due(&mut self, now: Instant, busy: bool) -> bool {
        // What began just now does not wait for the next look.
        if busy && !self.busy && self.clients == 0 {
            (self.next, self.pause) = (self.next.min(now), EVERY);
        }
        (self.served, self.busy) = (now, busy);
        (self.clients > 0 || busy || self.minds || self.unseen(now)) && now >= self.next
    }

    /// Asks the Core again at `at`.
    pub fn again(&mut self, at: Instant) {
        self.next = at;
    }

    /// Whether something is ordered there for later.
    pub fn stays(&mut self, ordered: bool) {
        self.stays = ordered;
    }

    /// Whether sub-agents are at work there.
    pub fn minds(&mut self, at_work: bool) {
        if at_work && !self.minds && self.clients == 0 {
            self.next = self.next.min(Instant::now() + MINDS);
        }
        self.minds = at_work;
    }

    /// Whether nobody has been there for a minute, with nothing ordered for
    /// later: what waits for the Terminal goes no more.
    pub fn unseen(&self, now: Instant) -> bool {
        !self.stays && self.alone.is_some_and(|since| now >= since + self.alone_for)
    }

    /// How long it stays with nobody there.
    fn stays_for(&self) -> Duration {
        if self.came { self.lingers_for } else { self.alone_for }
    }

    /// Whether the last client has been gone for long enough, with nothing
    /// ordered for later and no sub-agent at work.
    pub fn left(&self, now: Instant) -> bool {
        !self.stays && !self.minds && self.alone.is_some_and(|since| now >= since + self.stays_for())
    }

    /// When the follower looks again, always after its last turn: at the
    /// next ask while a client is there, something waits or sub-agents work;
    /// else at the next look whether its Terminal is still there, or when the
    /// last client has been gone for long enough. Once that is past and it
    /// stays for something of its own, a while later.
    pub fn wake(&self) -> Instant {
        let Some(since) = self.alone.filter(|_| !self.busy && !self.minds) else { return self.next };
        let looks = self.next.max(since + self.alone_for).min(since + self.stays_for());
        if looks > self.served { looks } else { self.served + SLOWEST }
    }

    /// When what the Core did not do now is asked for again: in a moment
    /// where it answers, as while the gate is another's still, else as
    /// [`Watch::after`].
    pub fn soon(&self, now: Instant) -> Instant {
        if self.core.is_some() { now + SEEN } else { self.after(now) }
    }

    /// When a step that waits for what the Core tells looks again: at the
    /// next ask, or a pause on if that ask is now.
    pub fn after(&self, now: Instant) -> Instant {
        if self.next > now { self.next } else { now + self.pause }
    }
}

/// A follower that meets a Core of 0.28, as for the minutes of an update.
#[cfg(test)]
mod older_core {
    use super::{Watch, Wrote};
    use crate::wire::{Reply, Request};
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;
    use std::time::Instant;

    /// A Core of 0.28 knows no `WriteFor`: it answers it as a request it
    /// cannot read and keeps the connection, as its loop does. The
    /// follower then writes as 0.28 wrote, at once, and goes on with the
    /// same connection. The conversation's process is pid 1, which is never
    /// stopped in a terminal of its own.
    #[test]
    fn words_for_a_core_of_0_28_go_as_0_28_wrote_them_at_once_on_the_same_connection() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let (written, writes) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(frame) = crate::wire::receive(&mut theirs, crate::wire::MAX_FRAME) {
                let reply = match Request::decode(&frame) {
                    Some(Request::Talk { .. }) => Reply::Talk { session: "s".into(), folder: "/nowhere".into(), pid: 1, status: "idle".into(), kind: String::new(), message: String::new(), reports: 1, agent: "claude".into(), keys: 0, cut: false },
                    Some(Request::Write { id, bytes }) => {
                        let _ = written.send((id, bytes));
                        Reply::Done
                    }
                    Some(Request::WriteFor { .. }) | None => Reply::Failed { reason: "malformed request".into() },
                    Some(_) => Reply::Failed { reason: "Not in this test.".into() },
                };
                if crate::wire::send(&mut theirs, &reply.encode()).is_err() {
                    return;
                }
            }
        });
        let mut watch = Watch::stand_in(7, ours, Instant::now());
        for words in ["\x1b[200~first\x1b[201~", "\r"] {
            assert_eq!(watch.write(words.as_bytes(), |told| told.pid == 1), Wrote::Yes);
            assert_eq!(writes.recv_timeout(crate::patience::PATIENCE), Ok((7, words.as_bytes().to_vec())));
        }
        assert!(watch.core.is_some() && watch.away.is_none());
    }
}
