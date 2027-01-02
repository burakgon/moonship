//! Which conversation the Terminal form held, found as the chat comes back
//! (0.29, parity). The chat and its Terminal are one conversation: where the
//! person began another there by hand (`/clear`, `/new`) or took another up,
//! the chat goes on in that one, shown from its start after a note, and the
//! one before stays the agent's to resume. One that Claude Code's program left
//! to the background is the same conversation still, by another name: the chat
//! takes it back from there, where its program would go on beside it, and goes
//! on where it is by now (0.50). So does one opened again after its Terminal
//! was gone with it.
//!
//! What the agent's own program told of it is asked of the Core (`Held`, by
//! that program's number), which keeps it aside for the chat. The chat first
//! tells its own report again with a mark, after all its agent's program
//! wrote in the Terminal: once the Core heard the mark it heard all that, so
//! its answer is whole for what tells in the Terminal (Codex, Pi). Claude
//! Code tells through its hook, which gives up after a second: what it told
//! last may be one it left since. Its own record of that very process,
//! written anew within seconds of `/clear`, is read on a thread while it
//! runs; where it and the hook's report differ, the later by its own time
//! holds, and it is the same conversation only where the record says so.
//! A program that took back what it told says nothing of which it holds:
//! Codex does so for a conversation not written down yet, one it shows
//! read only, a sub-agent's and whatever its sandbox could rewrite, Pi
//! for one without a file and as the person quits it. Only Pi, ended by
//! the chat (which it does not take back for), holds a new one then.
//! Where nothing tells and nobody typed there, it held the one it was
//! started with: one that ends at once has told nothing yet. For how long
//! nobody did, the Core says. Else the chat says so once for that return,
//! and goes on at no reset; an answer that comes later still takes the
//! conversation up while nothing was sent since. Where the chat's agent
//! still works in the conversation before, it goes on in the other once it
//! is quiet, and what is sent meanwhile waits for that.

use super::*;
use crate::chat::drive::{Recorder, Said};
use crate::chat::talk::BEGAN;
use crate::sys::Waits as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

/// Whether this computer's Core keeps aside what the agent's own program
/// tells in a chat's Terminal, as it last answered: a Core of before takes
/// it for the Terminal's own agent, a second one of the chat's conversation.
static KEEPS: AtomicBool = AtomicBool::new(false);

/// What the Core told of the agent's own program.
#[derive(Debug)]
pub(super) enum Held {
    /// How it is resumed, as it told it, and when, by its own clock.
    Told(Vec<String>, u64),
    /// It took that back, when by its own clock: a new conversation where
    /// nothing was said yet, or none it can name.
    Cleared(u64),
    /// It told nothing.
    Nothing,
    /// The Core is of before 0.29: it cannot tell.
    Earlier,
    /// No Core answered, or it had not heard the chat's mark, in time.
    Unheard,
}

/// What the Core answered, and whether nobody typed in the Terminal since
/// the chat gave it to the agent's program.
type Answer = (Held, bool);

/// What the chat does with it.
#[derive(Debug, PartialEq)]
enum Holds {
    /// It held the conversation the chat knew.
    Same,
    /// Another, or "" for a new one where nothing was said yet.
    Another(String),
    /// It cannot be told.
    Untold,
    /// It cannot be told until Moonship restarts.
    Earlier,
}

/// A return whose answer is awaited, or whose conversation the chat goes
/// on in once it is quiet.
#[derive(Debug)]
pub(super) struct Holding {
    /// The Core's answer, while its thread still asks.
    heard: Option<mpsc::Receiver<Answer>>,
    /// The conversation the Terminal held, which the chat's agent was too
    /// busy to go on in yet.
    then: Option<String>,
    /// How the agent names itself where it tells.
    agent: &'static str,
    /// The agent's own record of what its program held, the last read.
    said: Option<Said>,
    /// The conversation the chat held as it came back.
    knew: String,
    /// When the chat told the agent's program to go, in seconds: none
    /// where it ended by itself.
    ended: Option<u64>,
    /// How many messages had gone to the agent as it came back.
    sent: u64,
    /// The chat said for this return that it cannot tell.
    untold: bool,
    /// The one it goes on in is the one it knew, which went on in the
    /// background: nothing of it is said twice.
    left: bool,
}

impl Holding {
    /// Whether the Core is still asked.
    pub(super) fn asks(&self) -> bool {
        self.heard.is_some()
    }

    /// Whether a conversation to go on in waits for the chat to be quiet.
    pub(super) fn waits(&self) -> bool {
        self.then.is_some()
    }

    /// What the chat does with what the Core answered. The program that
    /// nobody typed a word to holds what it was started with, unless its own
    /// record says that it left that.
    fn holds(&self, (held, untouched): Answer) -> Holds {
        match decide(held, self.agent, self.ended, self.said.as_ref(), &self.knew) {
            Holds::Untold if untouched && !matches!(self.said, Some(Said::Away(_))) => Holds::Same,
            holds => holds,
        }
    }
}

/// What the agent's own record of its program in front says, read on a
/// thread while that program runs: the last good one is kept.
pub(super) struct Recording {
    heard: mpsc::Receiver<Said>,
    last: Option<Said>,
    stop: Arc<AtomicBool>,
    read: Box<dyn Fn() -> Option<Said> + Send>,
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Recording {
    /// Reads with `read` the record of program `pid`, begun at `begun`, or
    /// of the first program it started that has one, as a launcher does,
    /// each `RECORD`.
    fn start(read: Recorder, pid: u32, begun: std::time::SystemTime) -> Option<Self> {
        let pid = sys::Pid::try_from(pid).ok()?;
        let (tell, heard) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let read = move || read(pid, begun).or_else(|| sys::children(pid).into_iter().find_map(|child| read(child, begun)));
        let reads = move || {
            while !stopped.load(Ordering::Relaxed) {
                if let Some(said) = read()
                    && tell.send(said).is_err()
                {
                    return;
                }
                std::thread::sleep(RECORD);
            }
        };
        std::thread::Builder::new().name("chat-record".into()).spawn(reads).ok()?;
        Some(Self { heard, last: None, stop, read: Box::new(read) })
    }

    /// The last good one read.
    fn last(&mut self) -> Option<Said> {
        while let Ok(said) = self.heard.try_recv() {
            self.last = Some(said);
        }
        self.last.clone()
    }

    /// Reads it once more, while its program runs yet: what it holds may be
    /// another since the last look.
    fn look(&mut self) {
        self.last();
        if let Some(said) = (self.read)() {
            self.last = Some(said);
        }
    }
}

/// Where it cannot be told which the Terminal held.
pub const UNTOLD: &str = "This agent does not say which conversation its Terminal holds: the chat shows the one it knew.";
/// Where the Core is of before 0.29, as for the minute of an update.
pub const EARLIER: &str = "This computer's Moonship is still an earlier version: the chat cannot tell which conversation its Terminal holds until Moonship restarts.";
/// Where the chat could not go on in the one the Terminal held.
const NOT_TAKEN: &str = "The Terminal began another conversation, and the chat could not go on in it: it shows the one it knew.";

/// How long each question to the Core may take.
const ASKED: Duration = Duration::from_secs(2);
/// How long the chat waits for a whole answer before it comes back without.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long an answer is still taken after that.
const LATE: Duration = Duration::from_secs(60);
/// How often the agent's own record is read while its program runs.
const RECORD: Duration = Duration::from_secs(1);

/// The chat's Terminal.
pub(super) fn terminal() -> Option<u32> {
    std::env::var("MOONSHIP_TERMINAL").ok().and_then(|t| t.parse::<u32>().ok())
}

fn core() -> Option<std::os::unix::net::UnixStream> {
    let core = crate::cli::connect_running().ok().flatten()?;
    let _ = core.reads_within(Some(ASKED));
    let _ = core.writes_within(Some(ASKED));
    Some(core)
}

/// Asks the Core on a thread whether it keeps such reports, as the chat
/// starts and each time it goes to its Terminal form: the answer holds for
/// the next time, a Core of before taking it back.
pub(super) fn probe() {
    let Some(terminal) = terminal() else { return };
    let _ = std::thread::Builder::new().name("chat-keeps".into()).spawn(move || {
        let Some(mut core) = core() else { return };
        match crate::cli::exchange(&mut core, &crate::wire::Request::Held { id: terminal, pid: 0, mark: 0 }) {
            Ok(crate::wire::Reply::Text { .. }) => KEEPS.store(true, Ordering::Relaxed),
            Ok(crate::wire::Reply::Failed { .. }) => KEEPS.store(false, Ordering::Relaxed),
            _ => {}
        }
    });
}

/// The agent's own program tells the Terminal what it holds only where the
/// Core keeps that for the chat.
pub(super) fn told_to(command: &mut std::process::Command) {
    if !KEEPS.load(Ordering::Relaxed) {
        command.env_remove("OSC7577_TOKEN");
    }
    probe();
}

/// What the Core answers of program `pid` once it heard `mark`: none while
/// it did not, or did not answer.
fn ask(terminal: u32, pid: u32, mark: u64) -> Option<Held> {
    let mut core = core()?;
    let at = |line: Option<&str>| line.and_then(|time| time.parse().ok());
    match crate::cli::exchange(&mut core, &crate::wire::Request::Held { id: terminal, pid, mark }).ok()? {
        crate::wire::Reply::Text { text } if text == "waiting" => None,
        crate::wire::Reply::Text { text } if text.is_empty() => Some(Held::Nothing),
        crate::wire::Reply::Text { text } => {
            let mut lines = text.lines();
            match lines.next() {
                Some("clear") => Some(Held::Cleared(at(lines.next()).unwrap_or(0))),
                first => Some(at(first).map_or(Held::Nothing, |time| Held::Told(lines.map(str::to_owned).collect(), time))),
            }
        }
        crate::wire::Reply::Failed { .. } => {
            KEEPS.store(false, Ordering::Relaxed);
            Some(Held::Earlier)
        }
        _ => Some(Held::Unheard),
    }
}

/// Whether nobody typed in the Terminal since the chat gave it away at
/// `given`, as the Core knows it: one of before 0.42.2 does not say.
fn untouched(terminal: u32, given: Instant) -> bool {
    let Some(mut core) = core() else { return false };
    let told = crate::cli::exchange(&mut core, &crate::wire::Request::Held { id: terminal, pid: 0, mark: 0 });
    let Ok(crate::wire::Reply::Text { text }) = told else { return false };
    // Measured after its answer: what was typed first of all counts too.
    text.strip_prefix("still ").and_then(|still| still.parse().ok()).is_some_and(|still| Duration::from_millis(still) >= given.elapsed())
}

/// Asks until the Core answers whole: `Unheard` once it did not within
/// `PATIENCE`, then the answer if it still comes within `LATE`.
fn watch(terminal: u32, pid: u32, mark: u64, given: Option<Instant>, tell: &mpsc::Sender<Answer>) {
    let began = Instant::now();
    let mut unheard = false;
    loop {
        if let Some(held) = ask(terminal, pid, mark) {
            let _ = tell.send((held, given.is_some_and(|given| untouched(terminal, given))));
            return;
        }
        if !unheard && began.elapsed() >= PATIENCE {
            unheard = true;
            if tell.send((Held::Unheard, false)).is_err() {
                return;
            }
        }
        if began.elapsed() >= LATE {
            return;
        }
        std::thread::sleep(Duration::from_millis(if unheard { 500 } else { 50 }));
    }
}

/// The conversation `argv` resumes, where it is `agent`'s.
fn session_of(agent: &str, argv: &[String]) -> Option<String> {
    if agent == "pi" {
        return crate::chat::pi_session(argv).map(str::to_owned);
    }
    let argv = crate::resume::trusted(argv)?;
    match argv.as_slice() {
        [first, how, id] if first == agent && agent == "claude" && how == "--resume" => Some(id.clone()),
        [first, how, id, ..] if first == agent && agent == "codex" && how == "resume" => Some(id.clone()),
        _ => None,
    }
}

/// What the chat that knew `knew` does with what the Core told of `agent`'s
/// program, which the chat told to go at `ended` or not, and what the
/// agent's own record of that program `said`: where the two differ, the
/// later by its own time, and the told one where the record does not say
/// when. What Claude Code's hook told is the same conversation only where
/// the record says so too: a report of its `/clear` may have been lost.
fn decide(held: Held, agent: &str, ended: Option<u64>, said: Option<&Said>, knew: &str) -> Holds {
    let by = |session: &str| if session == knew { Holds::Same } else { Holds::Another(session.to_owned()) };
    let (record, since) = match said {
        // Left to a job in the background: it is what that has by now.
        Some(Said::Away(there)) => return there.as_deref().map_or(Holds::Untold, by),
        Some(Said::Holds(session, since)) => (Some(session.as_str()), *since),
        None => (None, None),
    };
    let recorded = || record.map_or(Holds::Untold, by);
    match held {
        Held::Told(argv, time) => match session_of(agent, &argv) {
            Some(told) if record.is_some_and(|record| record != told) && since.is_some_and(|since| since >= time) => recorded(),
            Some(told) if told == knew && agent == "claude" && record != Some(told.as_str()) => Holds::Untold,
            Some(told) => by(&told),
            None => recorded(),
        },
        // Pi takes back what it told for a conversation without a file, or
        // as the person quits it: not as it is told to go. One taken back
        // within a second of that may have been quitting.
        Held::Cleared(at) if agent == "pi" && ended.is_some_and(|ended| at + 1 < ended) => by(""),
        Held::Cleared(_) | Held::Nothing | Held::Unheard => recorded(),
        Held::Earlier => record.map_or(Holds::Earlier, by),
    }
}

/// A mark no other return of this chat has.
fn mark() -> u64 {
    let id = crate::chat::journal_id();
    id.get(..15).and_then(|hex| u64::from_str_radix(hex, 16).ok()).unwrap_or_else(|| u64::from(std::process::id())).max(1)
}

/// Now, in seconds since 1970.
fn seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

impl Host {
    /// The agent's own program `pid` started in front: its own record of
    /// what it holds is read on a thread meanwhile.
    pub(super) fn record_front(&mut self, pid: u32) {
        self.recording = self.driver.recorder().zip(self.front_begun).and_then(|(read, begun)| Recording::start(read, pid, begun));
    }

    /// Before the agent's own program `pid` is told to go: whether it
    /// ended by itself already (not yet collected, it reads as gone), when it
    /// is told, and what it holds by its own record now.
    pub(super) fn heed(&mut self, pid: u32) {
        let runs = sys::Pid::try_from(pid).ok().and_then(sys::process).is_some();
        self.ended_front = runs.then(seconds);
        if let Some(recording) = self.recording.as_mut().filter(|_| runs) {
            recording.look();
        }
    }

    /// The agent's own program `pid` is gone: the chat marks its own report
    /// after all it wrote, asks the Core on a thread what it held, then
    /// reads what was said there.
    pub(super) fn ask_held(&mut self, pid: u32) {
        let said = self.recording.take().and_then(|mut recording| recording.last());
        self.late = None;
        let knew = self.talk.head.str("session").unwrap_or_default().to_owned();
        let ended = self.ended_front.take();
        let there = if let Some(Said::Away(there)) = &said { there.clone() } else { None };
        let mut holding = Holding { heard: None, then: None, agent: "", said, knew, ended, sent: self.talk.sent(), untold: false, left: there.is_some() };
        let (Some(agent), Some(terminal)) = (self.driver.tells(), terminal()) else {
            self.held((Held::Unheard, false), holding);
            return;
        };
        holding.agent = agent;
        let folder = self.talk.head.str("folder").unwrap_or_default().to_owned();
        let mark = mark();
        let mark = if self.show.mark(&self.talk.chat, &folder, mark) { mark } else { 0 };
        let (tell, heard) = mpsc::channel();
        let given = self.given.take();
        let asks = move || {
            // Its program would go on there beside the chat.
            if let Some(there) = there {
                crate::claude::background::comes_back(&there, true);
            }
            watch(terminal, pid, mark, given, &tell);
        };
        match std::thread::Builder::new().name("chat-held".into()).spawn(asks) {
            Ok(_) => {
                holding.heard = Some(heard);
                self.holding = Some(holding);
            }
            Err(_) => self.held((Held::Unheard, false), holding),
        }
    }

    /// Looked at from the loop: what the Core told, once it did; an answer
    /// that came late; and the conversation to go on in, once the chat is
    /// quiet.
    pub(super) fn held_heard(&mut self) {
        if let Some(heard) = self.holding.as_ref().and_then(|holding| holding.heard.as_ref()) {
            let held = match heard.try_recv() {
                Ok(held) => held,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => (Held::Unheard, false),
            };
            let Some(mut holding) = self.holding.take() else { return };
            // Its thread asks on only after Unheard.
            if !matches!(held.0, Held::Unheard) {
                holding.heard = None;
            }
            self.held(held, holding);
        } else {
            self.held_later();
        }
        // What is sent waits while the chat is to go on in another.
        self.talk.taking_up(self.late.as_ref().is_some_and(|late| late.then.is_some()));
    }

    /// An answer that came late, and the conversation to go on in once
    /// the chat is quiet: taken only while nothing was sent since it came
    /// back, for then the person went on in the one it knew.
    fn held_later(&mut self) {
        let Some(late) = self.late.as_mut() else { return };
        if let Some(heard) = &late.heard {
            match heard.try_recv() {
                Ok(held) => {
                    late.heard = None;
                    if let Holds::Another(session) = late.holds(held) {
                        late.then = Some(session);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                // Its thread gave up: nothing comes any more.
                Err(mpsc::TryRecvError::Disconnected) => late.heard = None,
            }
        }
        if late.then.is_none() {
            if late.heard.is_none() {
                self.late = None;
            }
            return;
        }
        let quiet = self.front.is_none() && self.going.is_none() && self.reading.is_none() && !self.talk.working() && !self.driver.busy();
        if !quiet {
            return;
        }
        let Some(mut late) = self.late.take() else { return };
        let Some(session) = late.then.take() else { return };
        // The chat went on in another meanwhile: that is the person's.
        if self.talk.head.str("session").unwrap_or_default() != late.knew {
            return;
        }
        if self.talk.sent() != late.sent {
            if !late.untold {
                self.untold(UNTOLD, None);
            }
            return;
        }
        if self.take_up(session, &mut late) {
            let after = if late.left { self.talk.last_key() } else { None };
            self.settle();
            self.read_back(after);
        }
    }

    /// The chat is opened again with a conversation that its Terminal form
    /// left to the background, where no chat took it back from: it goes on in
    /// what became of it there.
    pub fn left_behind(&mut self) {
        if self.driver.tells() != Some("claude") {
            return;
        }
        let knew = self.talk.head.str("session").unwrap_or_default().to_owned();
        let Some(there) = crate::claude::background::onward(crate::chat::claude_home().as_deref(), &knew) else { return };
        crate::claude::background::comes_back(&there, true);
        self.talk.taking_up(true);
        self.late = Some(Holding { heard: None, then: Some(there), agent: "claude", said: None, knew, ended: None, sent: self.talk.sent(), untold: false, left: true });
    }

    /// The Terminal held what the Core told as `held`: the chat goes on in
    /// that conversation, now or once its agent is quiet, or says that it
    /// cannot tell; then what was said there is read.
    fn held(&mut self, held: Answer, mut holding: Holding) {
        let holds = match holding.holds(held) {
            Holds::Another(there) if holding.left && !crate::claude::background::went_on(&there) => Holds::Same,
            holds => holds,
        };
        let mut after = self.talk.last_key();
        match holds {
            Holds::Same => {}
            // Nothing was the chat's yet: there is nothing to tell apart;
            // nor where Pi never wrote the one it knew, as before a first
            // answer (a message that failed leaves none), or a sign-in in its
            // Terminal.
            Holds::Untold | Holds::Earlier if holding.knew.is_empty() || (holding.agent == "pi" && crate::chat::drive::pi::file::file_of(&holding.knew, self.talk.head.str("folder").unwrap_or_default()).is_none()) => {}
            Holds::Untold => {
                holding.untold = true;
                self.untold(UNTOLD, None);
            }
            Holds::Earlier => {
                holding.untold = true;
                if !self.earlier_told {
                    self.earlier_told = true;
                    self.untold(EARLIER, Some("untold-earlier"));
                } else {
                    self.talk.going_untold();
                }
            }
            Holds::Another(session) => {
                if self.take_up(session, &mut holding) && !holding.left {
                    after = None;
                }
            }
        }
        self.settle();
        self.read_back(after);
        if holding.heard.is_some() || holding.then.is_some() {
            self.late = Some(holding);
        }
    }

    /// Goes on in `session`, which the Terminal held, under the note that
    /// says so: now, or, while the chat's agent still works in the one
    /// before, once it is quiet. Whether it did now.
    fn take_up(&mut self, session: String, holding: &mut Holding) -> bool {
        if self.talk.working() || self.driver.busy() {
            holding.then = Some(session);
            self.talk.taking_up(true);
            return false;
        }
        self.talk.taking_up(false);
        if self.driver.take_up(&session).is_err() {
            holding.untold = true;
            self.untold(NOT_TAKEN, None);
            return false;
        }
        // A conversation of the chat's own begun there is no other, nor is one
        // that went on in the background.
        if !holding.knew.is_empty() && !holding.left {
            let named = if session.is_empty() { crate::chat::journal_id() } else { session };
            let id = format!("note-{}", named.chars().take(8).collect::<String>());
            let note = J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", BEGAN);
            self.talk.apply(crate::chat::drive::Event::Set(note), self.driver.as_mut());
        }
        true
    }

    /// Which conversation the Terminal held cannot be told: said in one
    /// line, and the chat goes on at no reset, which must know it.
    fn untold(&mut self, words: &str, id: Option<&str>) {
        let id = id.map_or_else(|| format!("untold-{}", crate::chat::journal_id().chars().take(8).collect::<String>()), str::to_owned);
        let note = J::obj().with("id", id).with("kind", "note").with("tone", "warn").with("text", words);
        self.talk.apply(crate::chat::drive::Event::Set(note), self.driver.as_mut());
        self.talk.going_untold();
    }

    /// What was said in the Terminal since the message with key `after`, or
    /// from the start, read on a thread.
    fn read_back(&mut self, after: Option<String>) {
        let read = self.driver.reader(after.as_deref());
        let (tell, heard) = mpsc::channel();
        let _ = std::thread::Builder::new().name("chat-back".into()).spawn(move || {
            let _ = tell.send(read());
        });
        self.reading = Some(heard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNEW: &str = "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f5";
    const OTHER: &str = "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6";

    fn told(id: &str, at: u64) -> Held {
        Held::Told(vec!["claude".into(), "--resume".into(), id.into()], at)
    }

    fn said(id: &str, since: Option<u64>) -> Option<Said> {
        Some(Said::Holds(id.to_owned(), since))
    }

    /// Where the hook's report and Claude Code's own record of its process
    /// differ, the later by its own time holds, the told one where the
    /// record does not say when; the hook alone never says it is the same,
    /// nor does a record left to the background; a report taken back says
    /// nothing, but where Pi took it back well before the chat ended it;
    /// and where nothing tells, it cannot be told.
    #[test]
    fn the_later_of_what_the_agent_told_and_its_own_record_says_which_conversation_the_terminal_held() {
        let ended = Some(200);
        assert_eq!(decide(told(KNEW, 100), "claude", ended, said(KNEW, Some(50)).as_ref(), KNEW), Holds::Same);
        assert_eq!(decide(told(KNEW, 100), "claude", ended, said(OTHER, Some(100)).as_ref(), KNEW), Holds::Another(OTHER.into()));
        assert_eq!(decide(told(KNEW, 100), "claude", ended, said(OTHER, Some(50)).as_ref(), KNEW), Holds::Untold);
        assert_eq!(decide(told(KNEW, 100), "claude", ended, None, KNEW), Holds::Untold);
        assert_eq!(decide(told(KNEW, 100), "claude", ended, Some(&Said::Away(None)), KNEW), Holds::Untold);
        assert_eq!(decide(told(KNEW, 100), "claude", ended, Some(&Said::Away(Some(OTHER.into()))), KNEW), Holds::Another(OTHER.into()));
        assert_eq!(decide(told(OTHER, 100), "claude", ended, said(KNEW, None).as_ref(), KNEW), Holds::Another(OTHER.into()));
        assert_eq!(decide(told(OTHER, 100), "claude", ended, None, KNEW), Holds::Another(OTHER.into()));
        assert_eq!(decide(Held::Nothing, "claude", ended, said(KNEW, None).as_ref(), KNEW), Holds::Same);
        assert_eq!(decide(Held::Unheard, "claude", ended, said(OTHER, None).as_ref(), KNEW), Holds::Another(OTHER.into()));
        assert_eq!(decide(Held::Nothing, "claude", ended, None, KNEW), Holds::Untold);
        assert_eq!(decide(Held::Earlier, "claude", ended, said(KNEW, None).as_ref(), KNEW), Holds::Same);
        assert_eq!(decide(Held::Earlier, "claude", ended, None, KNEW), Holds::Earlier);
        // What tells in the Terminal itself is heard whole before the mark.
        let codex = |id: &str| Held::Told(vec!["/bin/codex".into(), "resume".into(), id.into(), "--no-daemon".into()], 100);
        assert_eq!(decide(codex(KNEW), "codex", ended, None, KNEW), Holds::Same);
        assert_eq!(decide(codex(OTHER), "codex", ended, None, KNEW), Holds::Another(OTHER.into()));
        assert_eq!(decide(Held::Cleared(100), "codex", ended, None, KNEW), Holds::Untold);
        assert_eq!(decide(Held::Cleared(100), "pi", ended, None, KNEW), Holds::Another(String::new()));
        assert_eq!(decide(Held::Cleared(199), "pi", ended, None, KNEW), Holds::Untold);
        assert_eq!(decide(Held::Cleared(100), "pi", None, None, KNEW), Holds::Untold);
        // Pi's own words around its session, as it writes them.
        let pi = Held::Told(["pi", "--agent-dir", "/a", "--session-dir", "/s", "--session", OTHER, "--tools", "read"].map(str::to_owned).to_vec(), 100);
        assert_eq!(decide(pi, "pi", ended, None, KNEW), Holds::Another(OTHER.into()));
        // Another agent's command is no word on this one's.
        assert_eq!(decide(Held::Told(vec!["codex".into(), "resume".into(), OTHER.into()], 100), "claude", ended, None, KNEW), Holds::Untold);
    }

    /// Where nobody typed there, what cannot be told is what the program was
    /// started with: not where it told of another, nor where its own record
    /// says that it left that one.
    #[test]
    fn a_program_that_nobody_typed_a_word_to_held_what_it_was_started_with() {
        let holds = |held, said, untouched| {
            let holding = Holding { heard: None, then: None, agent: "claude", said, knew: KNEW.into(), ended: None, sent: 0, untold: false, left: false };
            holding.holds((held, untouched))
        };
        for (untouched, same) in [(false, Holds::Untold), (true, Holds::Same)] {
            assert_eq!(holds(Held::Nothing, None, untouched), same);
            assert_eq!(holds(Held::Cleared(100), None, untouched), same);
            assert_eq!(holds(told(KNEW, 100), None, untouched), same);
            assert_eq!(holds(Held::Nothing, Some(Said::Away(None)), untouched), Holds::Untold);
            assert_eq!(holds(told(OTHER, 100), None, untouched), Holds::Another(OTHER.into()));
            assert_eq!(holds(Held::Earlier, None, untouched), Holds::Earlier);
        }
    }
}
