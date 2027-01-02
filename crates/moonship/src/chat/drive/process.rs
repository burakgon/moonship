//! An agent's process: started without its interface, with pipes, in a
//! process group of its own and carrying the chat's mark in its
//! environment; read line by line without ever blocking the program,
//! written to by a thread of its own, and ended as a whole.
//!
//! Beside it runs a guard, `moonship chat --guard`, in a session of its
//! own, that holds one end of a socket the program holds the other end
//! of. When the program goes, however it goes (hung up, killed, crashed,
//! the Keeper's own end of a closed Terminal), the guard hears it: the
//! agent's group gets TERM, two seconds, KILL, and then whatever still
//! carries the chat's mark is killed. Nothing of a closed tab goes on.
//! Until the guard has begun, the program looks in its place at what
//! descends from the agent, and tells it: it may begin only once both are
//! gone.

use crate::sys;
use crate::sys::Waits as _;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The variable that marks everything an agent of chat runs, so that
/// what it leaves behind can be found: its value is the chat, a slash,
/// and the run of the agent's process.
pub const MARK: &str = "MOONSHIP_CHAT";
/// The longest line an agent may send: longer ones are dropped whole.
const LINE_MAX: usize = 64 << 20;
/// How much of what an agent says on its standard error is kept.
const ERR_KEPT: usize = 4096;
/// How long an agent has to leave once told to, before it is killed.
pub const GRACE: Duration = Duration::from_secs(2);
/// How often what descends from the agent is looked at while it works.
const LOOK: Duration = Duration::from_millis(500);
/// How long the program looks in the place of a guard that never says that it
/// has begun: one of a version before 0.42.4, as an update taken back brings
/// it.
const BEGINS: Duration = Duration::from_secs(60);
/// How much of an agent's output is read at one wake (a quarter of a
/// megabyte, a few milliseconds of work): then the clients and
/// the timers have their turn, and a full pipe holds the agent back.
const READ_MAX: usize = 256 << 10;

/// Processes by their numbers, with when each started, which tells it from
/// a later one given its number.
type Seen = HashMap<sys::Pid, u64>;

/// An agent told to go: TERM went at once, KILL goes at `until`. Kept here,
/// so that the program's loop never waits for one to leave.
struct Leaving {
    child: Child,
    pid: sys::Pid,
    until: Instant,
    killed: bool,
}

thread_local! {
    static LEAVING: std::cell::RefCell<Vec<Leaving>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Guards told what to leave, collected once they are done.
    static GUARDS: std::cell::RefCell<Vec<Child>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Guards that have not begun yet.
    static LATE: std::cell::RefCell<Vec<Late>> = const { std::cell::RefCell::new(Vec::new()) };
    /// What the program before this one in its process had started, and since
    /// when this one runs.
    static BEFORE: std::cell::RefCell<(Vec<sys::Pid>, Option<Instant>)> = const { std::cell::RefCell::new((Vec::new(), None)) };
}

/// How long after its start this program wakes for those.
const LEAVES: Duration = Duration::from_secs(30);

/// This program begins, maybe in the place of the one before an update
/// (`exec`), whose agent and guard are its children now: they leave with that
/// one, and nobody else collects them. Before it starts any of its own.
pub fn takes_over() {
    let children = sys::children(std::process::id() as sys::Pid);
    BEFORE.with(|before| *before.borrow_mut() = (children, Some(Instant::now())));
}

/// A guard that has not begun yet. After an update that takes a second and
/// more, as the system looks through its program file before that first runs,
/// and the agent can be gone by then: nothing leads to what it left any more.
/// So this program looks for the guard, and tells it what it sees.
struct Late {
    group: sys::Pid,
    /// When the agent started.
    leader: Option<u64>,
    /// The guard's output, which it reads from: a guard of a version before
    /// 0.42.4 knows of nothing there, and hears its word as ever.
    saw: UnixStream,
    seen: Seen,
    next: Instant,
    until: Instant,
}

impl Late {
    /// Looks once, and tells what it had not seen before: as much as goes
    /// without waiting, some hundred processes.
    fn look(&mut self) {
        let before = self.seen.clone();
        note(self.group, self.leader, &mut self.seen);
        let new = self.seen.iter().filter(|&(pid, at)| before.get(pid) != Some(at));
        let lines: String = new.map(|(pid, at)| format!("{pid} {at}\n")).collect();
        let _ = self.saw.write_all(lines.as_bytes());
    }

    /// Looks if it is time to: false once the guard has begun, which it says
    /// by saying nothing more there, or is gone.
    fn goes_on(&mut self, now: Instant) -> bool {
        if !matches!(self.saw.read(&mut [0]), Err(e) if e.kind() == io::ErrorKind::WouldBlock) {
            return false;
        }
        if now >= self.next {
            self.look();
            self.next = now + LOOK;
        }
        now < self.until
    }
}

/// Whether an agent of this program is still on its way out: no other
/// starts until it is proven gone.
pub fn leaving() -> bool {
    LEAVING.with(|l| !l.borrow().is_empty())
}

/// Collects what left, kills what is past its grace, and looks for the
/// guards that have not begun.
pub fn reap(now: Instant) {
    LEAVING.with(|l| {
        l.borrow_mut().retain_mut(|leaving| {
            if let Ok(Some(_)) = leaving.child.try_wait() {
                return false;
            }
            if now >= leaving.until && !leaving.killed {
                let _ = sys::signal_group(leaving.pid, sys::SIGKILL);
                leaving.killed = true;
            }
            true
        });
    });
    GUARDS.with(|g| g.borrow_mut().retain_mut(|guard| !matches!(guard.try_wait(), Ok(Some(_)))));
    BEFORE.with(|before| before.borrow_mut().0.retain(|&pid| !sys::collected(pid)));
    LATE.with(|l| l.borrow_mut().retain_mut(|late| late.goes_on(now)));
}

/// When `reap` should look again: soon while something leaves.
pub fn wake() -> Option<Instant> {
    let now = Instant::now();
    let leaving = LEAVING.with(|l| l.borrow().iter().map(|l| if l.killed { now + Duration::from_millis(10) } else { l.until.min(now + Duration::from_millis(20)) }).min());
    let guards = GUARDS.with(|g| (!g.borrow().is_empty()).then(|| now + Duration::from_millis(200)));
    let late = LATE.with(|l| l.borrow().iter().map(|late| late.next).min());
    let before = BEFORE.with(|before| {
        let (left, since) = &*before.borrow();
        since.filter(|since| !left.is_empty() && since.elapsed() < LEAVES).map(|_| now + Duration::from_millis(200))
    });
    [leaving, guards, late, before].into_iter().flatten().min()
}

#[derive(Debug)]
pub struct Process {
    /// Until it is told to go: then it is the `LEAVING`'s.
    child: Option<Child>,
    pub pid: sys::Pid,
    out: Option<ChildStdout>,
    err: Option<ChildStderr>,
    writer: Option<mpsc::Sender<Vec<u8>>>,
    line: Vec<u8>,
    long: bool,
    /// The end of what it said on its standard error.
    pub said: Vec<u8>,
    /// Its wait status, once it is gone and collected.
    pub status: Option<i32>,
    /// When its standard output ended.
    closed: Option<Instant>,
    /// Where both sides' lines are kept, when `MOONSHIP_CHAT_RECORD` names
    /// a file: for trying a real agent.
    record: Option<std::fs::File>,
    began: Instant,
    guard: Option<Guard>,
}

impl Process {
    /// Starts `command` with pipes, in a group of its own, with `chat` as
    /// its mark.
    pub fn start(mut command: Command, chat: &str) -> io::Result<Process> {
        static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let run = format!("{}.{}", std::process::id(), RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        command
            .env(MARK, format!("{chat}/{run}"))
            .env_remove("OSC7577_TOKEN")
            .env_remove("PROGRAM_RESUME_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = command.spawn().map_err(|e| io::Error::new(e.kind(), super::unstarted::why(&e, command.get_program().as_ref(), command.get_current_dir())))?;
        let pid = child.id() as sys::Pid;
        let out = child.stdout.take();
        let err = child.stderr.take();
        for fd in out.as_ref().map(AsRawFd::as_raw_fd).into_iter().chain(err.as_ref().map(AsRawFd::as_raw_fd)) {
            sys::set_nonblocking(fd)?;
        }
        let mut stdin = child.stdin.take().ok_or_else(|| io::Error::other("no input"))?;
        let (send, lines) = mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new().name("agent-input".into()).spawn(move || {
            for bytes in lines {
                if stdin.write_all(&bytes).and_then(|()| stdin.flush()).is_err() {
                    break;
                }
            }
        })?;
        // A recorder of both sides, for debugging only: never in a release,
        // and only for its owner, as it holds what the agent was told.
        let record = if cfg!(debug_assertions) {
            use std::os::unix::fs::OpenOptionsExt;
            std::env::var_os("MOONSHIP_CHAT_RECORD").and_then(|path| std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(path).ok())
        } else {
            None
        };
        let guard = guard(pid, chat, &run).ok();
        Ok(Process { child: Some(child), pid, out, err, writer: Some(send), line: Vec::new(), long: false, said: Vec::new(), status: None, closed: None, record, began: Instant::now(), guard })
    }

    fn keep(&mut self, from: &str, line: &str) {
        if let Some(file) = self.record.as_mut() {
            let seconds = self.began.elapsed().as_secs_f64();
            let _ = writeln!(file, "{{\"t\":{seconds:.3},\"from\":\"{from}\",\"line\":{line}}}");
        }
    }

    pub fn fds(&self) -> Vec<RawFd> {
        self.out.iter().map(AsRawFd::as_raw_fd).chain(self.err.iter().map(AsRawFd::as_raw_fd)).collect()
    }

    /// Writes a line to the agent, in order, without waiting for it.
    pub fn say(&mut self, line: &str) -> bool {
        self.keep("host", line);
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        self.writer.as_ref().is_some_and(|w| w.send(bytes).is_ok())
    }

    /// Ends its input: an agent that reads to the end leaves.
    pub fn close_input(&mut self) {
        self.writer = None;
    }

    /// What `fd` has now: the whole lines of its standard output, as text
    /// where a byte is no UTF-8.
    pub fn read(&mut self, fd: RawFd) -> Vec<String> {
        let mut lines = Vec::new();
        let mut buffer = [0u8; 64 << 10];
        if self.err.as_ref().is_some_and(|e| e.as_raw_fd() == fd) {
            loop {
                match self.err.as_mut().map(|e| e.read(&mut buffer)) {
                    Some(Ok(0)) => {
                        self.err = None;
                        break;
                    }
                    Some(Ok(n)) => {
                        self.said.extend_from_slice(&buffer[..n]);
                        let excess = self.said.len().saturating_sub(ERR_KEPT);
                        self.said.drain(..excess);
                    }
                    Some(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Some(Err(e)) if e.kind() == io::ErrorKind::WouldBlock => break,
                    _ => {
                        self.err = None;
                        break;
                    }
                }
            }
            return lines;
        }
        let mut taken = 0;
        while let Some(out) = self.out.as_mut() {
            if taken >= READ_MAX {
                break;
            }
            match out.read(&mut buffer) {
                Ok(0) => {
                    self.out = None;
                    self.closed = Some(Instant::now());
                    break;
                }
                Ok(n) => {
                    taken += n;
                    for &byte in &buffer[..n] {
                        if byte == b'\n' {
                            if !std::mem::take(&mut self.long) {
                                let line = String::from_utf8_lossy(&self.line).into_owned();
                                if self.record.is_some() && line.starts_with('{') {
                                    self.keep("agent", &line);
                                }
                                lines.push(line);
                            }
                            self.line.clear();
                        } else if self.line.len() < LINE_MAX {
                            self.line.push(byte);
                        } else {
                            self.long = true;
                            self.line.clear();
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    self.out = None;
                    self.closed = Some(Instant::now());
                    break;
                }
            }
        }
        lines
    }

    /// Whether it is proven gone: its output ended and it was collected.
    pub fn gone(&mut self) -> bool {
        if self.status.is_some() {
            return true;
        }
        if self.out.is_none()
            && let Some(Ok(Some(status))) = self.child.as_mut().map(Child::try_wait)
        {
            use std::os::unix::process::ExitStatusExt;
            self.status = Some(status.into_raw());
            // Why it ended may be there still, not read yet.
            if let Some(err) = self.err.as_ref().map(AsRawFd::as_raw_fd) {
                self.read(err);
            }
            return true;
        }
        false
    }

    /// Since when its output has ended, if it has.
    pub fn closed(&self) -> Option<Instant> {
        self.closed
    }

    /// Tells the guard whether a turn runs: it notes what descends from the
    /// agent only then, and costs nothing while the chat is quiet.
    pub fn turn(&mut self, on: bool) {
        if let Some(guard) = self.guard.as_mut() {
            let _ = guard.socket.write_all(if on { b"W" } else { b"Q" });
        }
    }

    /// Ends it as `end` does, while the program goes on: the guard is told
    /// to leave what else carries the mark, a server the agent started.
    pub fn rest(&mut self) {
        self.tell_guard(b"rest");
        self.end();
    }

    /// Ends it and all of its group: TERM now, KILL after a grace, from the
    /// program's loop (`reap`), which never waits for it; `leaving` says
    /// when it is proven gone. The guard is told to end what it left.
    pub fn end(&mut self) {
        // A last look is while it is still there.
        self.tell_guard(b"end");
        self.close_input();
        let Some(mut child) = self.child.take() else { return };
        if let Ok(Some(status)) = child.try_wait() {
            use std::os::unix::process::ExitStatusExt;
            self.status = Some(status.into_raw());
            let _ = sys::signal_group(self.pid, sys::SIGKILL);
            return;
        }
        let _ = sys::signal_group(self.pid, sys::SIGTERM);
        LEAVING.with(|l| l.borrow_mut().push(Leaving { child, pid: self.pid, until: Instant::now() + GRACE, killed: false }));
    }

    /// Tells the guard the program goes on, and what to leave: "end" ends
    /// what this run of the agent left, "rest" leaves it. Its own TERM and
    /// KILL take the guard a while: it is collected later, not waited for.
    fn tell_guard(&mut self, word: &[u8]) {
        if let Some(guard) = self.guard.take() {
            guard.done(word);
        }
    }

    /// What its status says, in words.
    pub fn exit_words(&self) -> String {
        match self.status {
            Some(status) if status & 0x7f == 0 => format!("exit status {}", (status >> 8) & 0xff),
            Some(status) => format!("signal {}", status & 0x7f),
            None => "no status".into(),
        }
    }
}

/// The guard of a program of the chat that is not its agent, in a group of
/// its own (a new workspace's setup): it ends that group if this program
/// goes before the guard is let go, as it ends an agent's.
pub struct Guarded(Option<Guard>);

impl Guarded {
    /// Guards the group `group` of a program of `chat` started with
    /// `mark` as its `MARK`.
    pub fn start(group: sys::Pid, chat: &str, mark: &str) -> Guarded {
        Guarded(guard(group, chat, mark).ok())
    }

    /// The program ended, or is about to be ended: the guard is let go, and
    /// ends what it left (`end`) or leaves it (`rest`).
    pub fn done(&mut self, word: &[u8]) {
        if let Some(guard) = self.0.take() {
            guard.done(word);
        }
    }
}

/// The guard of the group `group`, and the program's end of its input: that
/// this ends without a word tells it that the program is gone.
#[derive(Debug)]
struct Guard {
    group: sys::Pid,
    socket: UnixStream,
    child: Child,
}

impl Guard {
    /// Lets it go with a word: "end" has it end what the agent left, "rest"
    /// leave that. For one that has not begun, this is the last look.
    fn done(mut self, word: &[u8]) {
        LATE.with(|l| {
            l.borrow_mut().retain_mut(|late| {
                if late.group == self.group && word == b"end" {
                    late.look();
                }
                late.group != self.group
            });
        });
        let _ = self.socket.write_all(word);
        GUARDS.with(|g| g.borrow_mut().push(self.child));
    }
}

/// Starts the guard of the agent whose group is `group`.
fn guard(group: sys::Pid, chat: &str, run: &str) -> io::Result<Guard> {
    let leader = sys::process(group).map(|p| p.started);
    let (socket, input) = UnixStream::pair()?;
    let (saw, output) = UnixStream::pair()?;
    saw.set_nonblocking(true)?;
    let mut command = Command::new(crate::beside::own()?);
    command.args(["chat", "--guard", &group.to_string(), &format!("{chat}/{run}")]);
    command.stdin(Stdio::from(OwnedFd::from(input))).stdout(Stdio::from(OwnedFd::from(output))).stderr(Stdio::null());
    let child = sys::detached(&mut command)?;
    let now = Instant::now();
    LATE.with(|l| l.borrow_mut().push(Late { group, leader, saw, seen: Seen::new(), next: now + LOOK, until: now + BEGINS }));
    Ok(Guard { group, socket, child })
}

/// Where the guard hears what the program saw in its place: its own output,
/// if that is a socket, as `guard` gives it one.
fn saw() -> Option<UnixStream> {
    use std::os::fd::AsFd;
    use std::os::unix::fs::FileTypeExt;
    let output = std::fs::File::from(io::stdout().as_fd().try_clone_to_owned().ok()?);
    output.metadata().is_ok_and(|output| output.file_type().is_socket()).then(|| UnixStream::from(OwnedFd::from(output)))
}

/// All that was told there.
fn told(mut saw: UnixStream) -> Seen {
    let mut lines = Vec::new();
    // The program's end of it is closed by now; if not, it is not waited for.
    let _ = saw.reads_within(Some(LOOK));
    let _ = saw.read_to_end(&mut lines);
    let one = |line: &str| line.split_once(' ').and_then(|(pid, at)| Some((pid.parse().ok()?, at.parse().ok()?)));
    String::from_utf8_lossy(&lines).lines().filter_map(one).collect()
}

/// `moonship chat --guard GROUP CHAT/RUN`: waits for the program to go or
/// to say how the agent ended, then ends what is left: the agent's group,
/// and what carries the chat's mark, of every run if the program is gone,
/// of this run if it ended the agent, of none if the agent only rests.
/// macOS hides the environment of its own programs (/bin/sh, /bin/sleep):
/// meanwhile, twice a second while a turn runs, what descends from the
/// agent is noted too, asking the kernel for the children of the processes
/// noted. While the chat is quiet the guard does not wake, and it lives only
/// as long as the agent's process: a chat at rest has none.
pub fn watch(group: &str, run: &str) -> Result<(), String> {
    use std::os::fd::AsFd;
    let group: sys::Pid = group.parse().map_err(|_| "not a process group")?;
    let (chat, _) = run.split_once('/').ok_or("not a run of a chat")?;
    let mut program = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().map_err(|e| e.to_string())?);
    let mut said = Vec::new();
    let mut seen = Seen::new();
    let mut buffer = [0u8; 64];
    // The agent as it is now: a later process given its number is not it.
    let leader = sys::process(group).map(|p| p.started);
    note(group, leader, &mut seen);
    // From here on it looks itself, and says so.
    let saw = saw();
    if let Some(saw) = &saw {
        let _ = saw.shutdown(std::net::Shutdown::Write);
    }
    loop {
        match program.read(&mut buffer) {
            Ok(0) => {
                note(group, leader, &mut seen);
                break;
            }
            Ok(n) => {
                // W: a turn runs, notes are taken twice a second; Q: quiet,
                // the guard waits without waking.
                for &byte in &buffer[..n] {
                    match byte {
                        b'W' => {
                            let _ = program.reads_within(Some(LOOK));
                        }
                        b'Q' => {
                            note(group, leader, &mut seen);
                            let _ = program.reads_within(None);
                        }
                        _ => said.push(byte),
                    }
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => note(group, leader, &mut seen),
            Err(_) => break,
        }
    }
    seen.extend(saw.map(told).unwrap_or_default());
    // When the program was gone, as process starts are told.
    let ended = sys::now();
    let started = |pid| sys::process(pid).map(|p| p.started);
    // The program is gone: what carries the chat's mark of any run is read
    // now, before a program of the chat started again may start an agent
    // of its own, which carries the mark too and is not left by this one;
    // one it started already began after the program was gone.
    let gone: Vec<(sys::Pid, u64)> = match said.as_slice() {
        b"rest" | b"end" => Vec::new(),
        _ => marked(&format!("{chat}/")).into_iter().filter_map(|(pid, _)| Some((pid, started(pid)?))).filter(|&(_, at)| at <= ended).collect(),
    };
    // A group is the agent's only while a process in it carries the mark
    // or was seen in it: its number may name another by now.
    let marked_group = marked(run).iter().any(|&(_, g)| g == group);
    let ours = |seen: &Seen| (marked_group && sys::process(group).is_some()) || still_ours(seen, started).contains(&group);
    if ours(&seen) {
        let _ = sys::signal_group(group, sys::SIGTERM);
        let until = Instant::now() + GRACE;
        while Instant::now() < until && ours(&seen) {
            std::thread::sleep(Duration::from_millis(50));
            // What it starts as it leaves descends from it.
            note(group, leader, &mut seen);
        }
        if ours(&seen) {
            let _ = sys::signal_group(group, sys::SIGKILL);
        }
    }
    // What carries this run's mark is the chat's by the mark itself, read
    // just now, also what started as the agent left; what was read when the
    // program was gone, and what was noted, only while it is the very
    // process read or noted.
    let mine = || marked(run).into_iter().map(|(pid, _)| pid);
    let left: Vec<sys::Pid> = match said.as_slice() {
        b"rest" => Vec::new(),
        b"end" => mine().chain(still_ours(&seen, started)).collect(),
        _ => gone.into_iter().filter(|&(pid, at)| started(pid) == Some(at)).map(|(pid, _)| pid).chain(mine()).chain(still_ours(&seen, started)).collect(),
    };
    for pid in left {
        let _ = sys::signal_process(pid, sys::SIGKILL);
    }
    Ok(())
}

/// Notes the agent and every process descending from it or from one noted,
/// with when it started, which tells it from a later one given its number:
/// the kernel is asked for the children of each, never for every process.
fn note(group: sys::Pid, leader: Option<u64>, seen: &mut Seen) {
    note_with((group, leader), seen, |pid| sys::process(pid).map(|p| p.started), sys::children);
}

/// As `note`, with how a process's start and children are found. A number
/// noted is walked on from only while it names the very process noted; one
/// that names another by now is forgotten, so that a stranger's children
/// are never taken for the agent's. The agent itself is known by the start
/// the guard saw when it began (`leader`), and by nothing else.
fn note_with(
    (group, leader): (sys::Pid, Option<u64>),
    seen: &mut Seen,
    started: impl Fn(sys::Pid) -> Option<u64>,
    children: impl Fn(sys::Pid) -> Vec<sys::Pid>,
) {
    seen.retain(|&pid, &mut at| started(pid) == Some(at));
    if let Some(at) = leader.filter(|&at| started(group) == Some(at)) {
        seen.insert(group, at);
    }
    let mut asked: Vec<sys::Pid> = seen.keys().copied().collect();
    asked.sort_unstable();
    let mut at = 0;
    while at < asked.len() && asked.len() < 4096 {
        let pid = asked[at];
        at += 1;
        for child in children(pid) {
            if asked.contains(&child) {
                continue;
            }
            if let Some(start) = started(child) {
                seen.insert(child, start);
                asked.push(child);
            }
        }
    }
}

/// Of the processes noted, those that are still the very ones noted: the
/// same number and the same start. A number given to a later process is
/// never killed.
fn still_ours(seen: &Seen, started: impl Fn(sys::Pid) -> Option<u64>) -> Vec<sys::Pid> {
    let mut ours: Vec<sys::Pid> = seen.iter().filter(|&(&pid, &at)| started(pid) == Some(at)).map(|(&pid, _)| pid).collect();
    ours.sort_unstable();
    ours
}

/// Every process of this user whose mark is `run`, or starts with it when
/// it ends in a slash, and its group.
pub fn marked(run: &str) -> Vec<(sys::Pid, sys::Pid)> {
    let mark = format!("{MARK}={run}");
    let matches = |word: &[u8]| if mark.ends_with('/') { word.starts_with(mark.as_bytes()) } else { word == mark.as_bytes() };
    let me = std::process::id() as sys::Pid;
    let mut found = Vec::new();
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = std::fs::read_dir("/proc") else { return found };
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<sys::Pid>().ok()) else { continue };
            let Ok(environ) = std::fs::read(entry.path().join("environ")) else { continue };
            if pid == me || !environ.split(|&b| b == 0).any(matches) {
                continue;
            }
            let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
            let group = stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(2)).and_then(|g| g.parse().ok()).unwrap_or(0);
            found.push((pid, group));
        }
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(out) = Command::new("/bin/ps").args(["-E", "-ww", "-ax", "-o", "pid=,pgid=,command="]).output() else { return found };
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let mut words = line.split_whitespace();
            let (Some(Ok(pid)), Some(Ok(group))) = (words.next().map(str::parse::<sys::Pid>), words.next().map(str::parse::<sys::Pid>)) else { continue };
            if pid != me && words.any(|word| matches(word.as_bytes())) {
                found.push((pid, group));
            }
        }
    }
    found
}

impl Drop for Process {
    fn drop(&mut self) {
        // The program lives on: the guard ends what this run left, and no
        // other run's (a socket closed without a word means the program
        // is gone).
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_an_agent_ended_is_known_once_it_is_gone() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "echo its reason >&2; exit 3"]);
        let mut process = Process::start(command, "test").unwrap();
        let output = process.fds()[0];
        // It is over before it is looked at, as on a busy computer, and its
        // output is looked at first.
        let until = crate::patience::patience();
        while !process.gone() && Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let _ = process.read(output);
        }
        assert_eq!((String::from_utf8_lossy(&process.said).as_ref(), process.exit_words().as_str()), ("its reason\n", "exit status 3"));
    }

    #[test]
    fn a_number_given_to_another_process_is_never_walked_on_from() {
        // The agent 10 had a tool 20; 20 ended, and its number now names a
        // shell of another Terminal, started later, whose child is 30.
        let mut seen: Seen = [(10, 1), (20, 2)].into();
        let started = |pid| match pid {
            10 => Some(1),
            20 => Some(9),
            30 => Some(10),
            _ => None,
        };
        let children = |pid| if pid == 20 { vec![30] } else { Vec::new() };
        note_with((10, Some(1)), &mut seen, started, children);
        assert_eq!(seen, [(10, 1)].into());
        // The agent itself ended, and its number names a stranger with a
        // child of its own: nothing is noted, not even after nothing was.
        let mut seen: Seen = [(10, 1)].into();
        let stranger = |pid| match pid {
            10 => Some(9),
            30 => Some(10),
            _ => None,
        };
        let theirs = |pid| if pid == 10 { vec![30] } else { Vec::new() };
        note_with((10, Some(1)), &mut seen, stranger, theirs);
        assert!(seen.is_empty(), "{seen:?}");
        note_with((10, Some(1)), &mut seen, stranger, theirs);
        assert!(seen.is_empty(), "{seen:?}");
        // A first look notes the agent and what it started.
        let mut first = Seen::new();
        note_with((40, Some(3)), &mut first, |pid| (pid == 40 || pid == 41).then_some(3), |pid| if pid == 40 { vec![41] } else { Vec::new() });
        assert_eq!(first, [(40, 3), (41, 3)].into());
    }

    #[test]
    fn a_number_given_to_another_process_since_it_was_noted_is_never_killed() {
        let seen: Seen = [(100, 5), (200, 7), (300, 9)].into();
        // 100 is the same process; 200 now names a later one; 300 is gone.
        let now = |pid| match pid {
            100 => Some(5),
            200 => Some(8),
            _ => None,
        };
        assert_eq!(still_ours(&seen, now), vec![100]);
    }
}
