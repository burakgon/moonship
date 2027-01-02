//! The Keeper: holds every Terminal open so that programs keep running
//! whatever happens to the Core, and starts a new Core whenever one dies.
//! It parses nothing; it moves bytes and remembers them (ADR-0005).

mod place;
mod program;
mod rise;

use crate::handoff;
use crate::link::{self, Held, ToCore, ToKeeper};
use crate::runtime::{Made, Runtime};
use crate::sys::{self, Kevent, Kqueue, Pid};
use crate::wire::{Queue, Reader, Writer};
pub use rise::has_to_serve;
use rise::{Rise, Stage};
use std::collections::{BTreeMap, HashMap};
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How a Core finds its socket pair to the Keeper, and the listening socket.
pub const KEEPER_FD_VAR: &str = "MOONSHIP_KEEPER_FD";
pub const LISTENER_FD_VAR: &str = "MOONSHIP_LISTENER_FD";
/// The variable through which a Keeper finds the state its previous version
/// handed down.
const HANDOFF_VAR: &str = "MOONSHIP_KEEPER_HANDOFF";
/// The same for one that is only to show that it could go on with that, as a
/// process of its own beside the Keeper that asks (`tried`).
const TRIAL_VAR: &str = "MOONSHIP_KEEPER_TRIAL";

/// Past this much output owed to the Core, the Keeper stops reading every
/// PTY, so programs wait instead of the Keeper's memory growing.
const PAUSE_ABOVE: usize = 4 << 20;
const RESUME_BELOW: usize = 1 << 20;
/// Space for a lone writer or a pair of writers to share.
const ROUND: usize = 256 << 10;
const OUTPUT_BUFFER: usize = ROUND + 2 * link::OUTPUT_HEAD;
/// A round that has read this much found the terminal's queue full: its
/// program writes faster than it is read. On macOS a terminal gives at most
/// 1 KiB a read, and less once carriage returns are added to its lines: a
/// full queue reads as some 1021 bytes, so half of it marks one.
const SATURATED: usize = 512;
/// How many reads at once bridge the gap while such a program refills the
/// queue, which takes it microseconds, before the kqueue is asked again:
/// Ghostty's number (its `termio/Exec.zig`, which measured 8 to 16 to catch
/// over 90% of the gaps and nearly double what is drained).
const SPINS: usize = 16;
/// How many spin-loop hints between two such reads, some 100 ns: each read
/// of the empty queue takes the terminal's lock, which the program needs to
/// refill it, and reading again at once held it up. Measured through a
/// Terminal the App shows, `cat` of a large file, the median of 9: 350 MB/s
/// with 8, 342 with 4, 332 with 16, and 301 with none (333 with none and
/// twice the reads, 321 with four times).
const SPIN_PAUSE: usize = 8;
/// The kqueue timer that kills what outlived a hangup.
const KILL: usize = 2;
/// How long a closed Terminal's program has to leave once hung up, before
/// what is left of its process group is killed: as Rex lets it. Ghostty
/// only hangs up; Herdr kills the program's whole session after 750 ms.
const GRACE: Duration = Duration::from_secs(1);
/// How many files a new Terminal leaves this Keeper, which may have only so
/// many open, as an app on a Mac has 256. The next Core needs some to begin and
/// so does the next version: where Terminals had them all, neither ever came.
const ROOM: usize = 8;
/// How a program ended whose end somebody else collected: with 127, as a shell
/// says of one it does not know. It is not said to have gone well.
const UNSEEN: i32 = 127 << 8;

pub fn run() -> io::Result<()> {
    let runtime = Runtime::locate();
    if let Ok(fd) = std::env::var(TRIAL_VAR) {
        return tried(runtime, handoff::parse_fd(&fd)?);
    }
    let keeper = match std::env::var(HANDOFF_VAR) {
        Ok(fd) => {
            // An earlier version did not see to that.
            crate::apart::for_itself();
            Keeper::restore(runtime, handoff::parse_fd(&fd)?)?
        }
        Err(_) => {
            sys::close_inherited(&[])?;
            // A Keeper started anew goes on in a process of its own, whose
            // parent is launchd once the one started exits, as it does at
            // once: whatever started it, as the App does, never waits to
            // collect it, nor holds it among its processes. A Keeper handed
            // off to stays the process it was, its programs' parent.
            if !crate::apart::is_for_itself() {
                if !sys::fork_apart()? {
                    return Ok(());
                }
                crate::apart::for_itself();
            }
            match Keeper::start(runtime)? {
                Some(keeper) => keeper,
                None => return Ok(()), // another Keeper already holds this runtime directory
            }
        }
    };
    keeper.serve()
}

/// The Keeper before asks whether this version can go on with what it hands
/// over, which this process has beside it: all of that is adopted here, and
/// watched in a queue of its own. Nothing is read from a Terminal, told or
/// begun, and no lock let go, so that one loses nothing as this ends.
fn tried(runtime: Runtime, state: RawFd) -> io::Result<()> {
    let (mut keeper, core, lost) = Keeper::adopt(runtime, state, Kqueue::new)?;
    let cannot = |what: Option<u32>, e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", named(what)));
    if let Some((what, e)) = lost.into_iter().next() {
        return Err(cannot(what, e));
    }
    for (&id, t) in keeper.terminals.iter().filter(|(_, t)| !t.ended) {
        keeper.kq.change(t.master.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD | sys::EV_ONESHOT, 0).map_err(|e| cannot(Some(id), e))?;
    }
    core.map_or(Ok(()), |core| keeper.adopt_core(core))
}

/// What of a handoff's state could not be had, for whoever reads of it.
fn named(what: Option<u32>) -> String {
    what.map_or_else(|| "its lock or its socket".to_owned(), |id| format!("terminal {id}"))
}

/// A queue of events, asked for until the system has one: without it nothing
/// is heard, and to end for that would end every program.
fn queue() -> Kqueue {
    loop {
        match Kqueue::new() {
            Ok(queue) => return queue,
            Err(e) => eprintln!("moonship keeper: the system has no queue of events: {e}"),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The program of this process, by the path it was begun from: where the
/// system does not tell it, whoever began this said it.
fn own_program() -> PathBuf {
    let said = |_| PathBuf::from(std::env::args_os().next().unwrap_or_default());
    let exe = std::env::current_exe().unwrap_or_else(said);
    match std::env::current_dir() {
        Ok(at) if !exe.is_absolute() => at.join(exe),
        _ => exe,
    }
}

/// The screen a Checkpoint or Resize completes: the pieces sent before it,
/// if any, and its own.
fn completed(pending: &mut Vec<u8>, last: Vec<u8>) -> Vec<u8> {
    if pending.is_empty() {
        return last;
    }
    pending.extend_from_slice(&last);
    std::mem::take(pending)
}

/// `moonship keeper --check-handoff`
pub fn check() -> Result<(), String> {
    handoff::check_stdin(|bytes| State::decode(bytes).map(drop))
}

struct Terminal {
    pid: Pid,
    master: File,
    cols: u16,
    rows: u16,
    exit_status: Option<i32>,
    /// No process holds the terminal open any more.
    ended: bool,
    /// The Core asked to stop reading: its watchers have fallen behind.
    paused: bool,
    /// Whether the kqueue is watching the PTY for output right now.
    reading: bool,
    checkpoint: Vec<u8>,
    /// The output offset `checkpoint` covers, where `since` starts.
    upto: u64,
    since: Vec<u8>,
    /// Input the program has not taken yet.
    input: Queue,
    /// The size of a cell in pixels, once a window has told it: kept for
    /// the program's window size in pixels at the next resize from the
    /// command line, which does not know it.
    cell: Option<(u16, u16)>,
    /// The pieces of a screen the Core is sending, which its next
    /// Checkpoint or Resize completes.
    pending: Vec<u8>,
}

impl Terminal {
    /// Keeps `screen` as the checkpoint of the output up to offset `upto`,
    /// if it covers what this Terminal holds: the output before it is
    /// forgotten. The memory that held it is kept while output goes on
    /// coming, for what comes next, and given back once a checkpoint
    /// covers all of it or leaves less than the Core settles a quiet
    /// Terminal for: otherwise a burst that ends just past a checkpoint
    /// would leave its megabytes behind for good.
    fn checkpointed(&mut self, upto: u64, screen: Vec<u8>) -> bool {
        let Some(covered) = upto.checked_sub(self.upto).filter(|&n| n as usize <= self.since.len()) else { return false };
        self.since.drain(..covered as usize);
        if self.since.is_empty() {
            self.since = Vec::new();
        } else if self.since.len() < crate::core::SETTLE_OWED as usize && self.since.capacity() >= sys::BIG {
            self.since.shrink_to_fit();
        }
        self.upto = upto;
        self.checkpoint = screen;
        true
    }
}

struct CoreLink {
    pid: Pid,
    stream: UnixStream,
    inbox: Queue,
    outbox: Queue,
    /// How far it has come, and since when it serves, or was begun where it
    /// does not yet.
    stage: Stage,
    since: Instant,
    /// When it closed its end, as one does that is about to end.
    closed: Option<Instant>,
    /// Since when it is asked to listen anew, where it has not yet.
    asked: Option<Instant>,
    /// The Core sent what is no message: nothing more it sends is read,
    /// until it is gone.
    broken: bool,
}

impl CoreLink {
    fn new(pid: Pid, stream: UnixStream, stage: Stage) -> Self {
        CoreLink { pid, stream, inbox: Queue::default(), outbox: Queue::default(), stage, since: Instant::now(), closed: None, asked: None, broken: false }
    }
}

#[derive(Clone, Copy)]
enum Source {
    Core,
    Terminal(u32),
}

struct Keeper {
    runtime: Runtime,
    /// The program, where this Keeper was begun from, and which one it goes on
    /// from while none is there; and one that could not go on from here, and
    /// when it was asked.
    exe: PathBuf,
    moved: Option<PathBuf>,
    refused: Option<(handoff::Which, Instant)>,
    /// Held for as long as this Keeper lives, across every Handoff. None only
    /// until it has one again.
    lock: Option<File>,
    /// The same beside the layout, where it is to be had (`crate::lives`).
    lives: Option<File>,
    kq: Kqueue,
    /// Given to each Core that is begun. None until there is one, and where the
    /// Core has made one of its own since.
    listener: Option<UnixListener>,
    /// Which socket was made last, by this Keeper or by its Core.
    socket: Option<Made>,
    core: Option<CoreLink>,
    terminals: BTreeMap<u32, Terminal>,
    sources: HashMap<RawFd, Source>,
    by_pid: HashMap<Pid, u32>,
    next_id: u32,
    /// Reading stopped because the Core is owed too much output.
    throttled: bool,
    rise: Rise,
    stopping: bool,
    /// The layout the Core keeps here, so that it outlives the Core's
    /// crashes: bytes the Keeper never reads.
    layout: Vec<u8>,
    /// The process groups hung up, each with when to kill what is left
    /// of it.
    hung_up: Vec<(Pid, Instant)>,
    /// Two PTY reads, each with space for the header that carries its
    /// bytes to the Core without a second copy.
    buffer: Box<[u8]>,
}

/// The most one read of a Terminal asks for: more than a terminal gives,
/// which on macOS is at most 1 KiB a read.
const READ: usize = 16 << 10;

/// One nonblocking reader's progress through the current round.
#[derive(Clone, Copy, Default)]
struct Burst {
    len: usize,
    spins: usize,
    ended: bool,
    done: bool,
}

impl Burst {
    /// Whether one attempt found bytes. After a full queue give the
    /// program a few chances to refill it without rearming per KiB.
    #[inline]
    fn read(&mut self, mut master: &File, buf: &mut [u8]) -> bool {
        let end = (self.len + READ).min(buf.len());
        match master.read(&mut buf[self.len..end]) {
            Ok(n) if n > 0 => {
                self.len += n;
                self.spins = 0;
                self.done = self.len == buf.len();
                return true;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                self.done = self.len < SATURATED || self.spins == SPINS;
                self.spins += 1;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            // EOF or EIO: all processes closed the other end.
            _ => {
                self.ended = true;
                self.done = true;
            }
        }
        false
    }
}

impl Keeper {
    fn start(runtime: Runtime) -> io::Result<Option<Self>> {
        runtime.ensure_private()?;
        let lock = File::options().create(true).truncate(false).write(true).open(runtime.lock())?;
        if !sys::try_lock(&lock)? {
            return Ok(None);
        }
        #[cfg(target_os = "linux")]
        sys::keep_boot(|| None);
        let mut keeper = Keeper {
            runtime,
            exe: own_program(),
            moved: None,
            refused: None,
            lock: Some(lock),
            lives: None,
            kq: Kqueue::new()?,
            listener: None,
            socket: None,
            core: None,
            terminals: BTreeMap::new(),
            sources: HashMap::new(),
            by_pid: HashMap::new(),
            next_id: 1,
            throttled: false,
            rise: Rise::new(),
            stopping: false,
            layout: Vec::new(),
            hung_up: Vec::new(),
            buffer: vec![0; OUTPUT_BUFFER].into_boxed_slice(),
        };
        keeper.listen()?;
        // A full disk takes not even that. It is written once there is room
        // (`serve`), and a window says what it waits for.
        if let Err(e) = keeper.publish_identity() {
            if !sys::is_full(&e) {
                return Err(e);
            }
            eprintln!("moonship keeper: cannot publish keeper.pid: {e}");
        }
        keeper.start_core();
        Ok(Some(keeper))
    }

    fn serve(mut self) -> io::Result<()> {
        let mut events = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 64];
        let mut verify = Instant::now();
        let mut warned = false;
        while !self.stopping {
            if Instant::now() >= verify {
                self.look_after_core();
                match self.look_after_place() {
                    Err(e) if !warned => {
                        eprintln!("moonship keeper: it is not all there by which it is found: {e}");
                        warned = true;
                    }
                    Ok(()) => warned = false,
                    _ => {}
                }
                verify = Instant::now() + Duration::from_secs(1);
            }
            if self.rise.next.is_some_and(|next| Instant::now() >= next) {
                self.start_core();
            }
            let until = self.rise.next.map_or(verify, |next| next.min(verify));
            let n = match self.kq.wait(&mut events, Some(until.saturating_duration_since(Instant::now()))) {
                Ok(n) => n,
                // The programs go on, and what they say is heard in another.
                Err(e) => {
                    eprintln!("moonship keeper: the queue of events failed, and is made anew: {e}");
                    std::thread::sleep(Duration::from_millis(100));
                    self.kq = queue();
                    self.watch_all();
                    continue;
                }
            };
            // A lone writer can fill the buffer. With other work
            // pending, share it between two writers. For larger batches
            // aim for at most two buffers in all, down to a read each.
            let share = match n {
                0 => continue,
                1 => ROUND,
                2 => ROUND / 2,
                _ => (2 * ROUND / n).clamp(READ, ROUND / 4),
            };
            // Drain adjacent PTY events together. Finish their output
            // before handling a command that may pause, resize or hand
            // off a terminal, or a notification of its program's exit.
            let mut pending = None;
            for ev in &events[..n] {
                if let Some(id) = self.ready_terminal(ev) {
                    if let Some(first) = pending.take() {
                        self.read_terminals([first, id], share);
                    } else {
                        pending = Some(id);
                    }
                } else {
                    if let Some(id) = pending.take() {
                        self.read_terminals([id], share);
                    }
                    self.handle(ev);
                }
            }
            if let Some(id) = pending {
                self.read_terminals([id], share);
            }
        }
        self.stop();
        Ok(())
    }

    fn ready_terminal(&mut self, ev: &Kevent) -> Option<u32> {
        if ev.filter != sys::EVFILT_READ {
            return None;
        }
        let &Source::Terminal(id) = self.sources.get(&(ev.ident as RawFd))? else { return None };
        // EV_ONESHOT removed the watch. An earlier event in this
        // batch might already have paused the terminal.
        self.terminals.get_mut(&id)?.reading = false;
        self.should_read(id).then_some(id)
    }

    fn handle(&mut self, ev: &Kevent) {
        let fd = ev.ident as RawFd;
        match ev.filter {
            sys::EVFILT_PROC => {
                let pid = ev.ident as Pid;
                // Whoever collects a child handles its exit, exactly once.
                if let Some(status) = sys::collect(pid) {
                    self.exited(pid, status);
                }
            }
            sys::EVFILT_TIMER if ev.ident == KILL => self.kill_left(),
            sys::EVFILT_READ if matches!(self.sources.get(&fd), Some(Source::Core)) => self.read_core(),
            sys::EVFILT_WRITE => match self.sources.get(&fd).copied() {
                Some(Source::Core) => self.flush_core(),
                Some(Source::Terminal(id)) => self.flush_input(id),
                None => {}
            },
            _ => {}
        }
    }

    /// Starts a Core of `program`, and has it know how many `fell` before it
    /// where that is to be known.
    fn try_start_core(&mut self, program: &Path, fell: Option<u32>) -> io::Result<()> {
        // Where it cannot have one that is found, it has one that nobody comes
        // to: what the programs say needs a Core all the same.
        if let Err(e) = self.listen() {
            eprintln!("moonship keeper: the next Core is not to be found: {e}");
        }
        let Some(listener) = self.listener.as_ref().map(UnixListener::as_raw_fd) else { return Err(io::Error::new(io::ErrorKind::WouldBlock, "there is no socket for it yet")) };
        let (ours, theirs) = UnixStream::pair()?;
        for end in [&ours, &theirs] {
            let _ = sys::socket_buffers(end.as_raw_fd());
        }
        // All that can fail comes before there is a Core: one that runs and
        // that nobody hears would hold the socket and serve no one.
        ours.set_nonblocking(true)?;
        let fd = ours.as_raw_fd();
        self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        sys::set_cloexec(theirs.as_raw_fd(), false)?;
        sys::set_cloexec(listener, false)?;
        let spawned = Command::new(program)
            .arg("core")
            .env_remove(link::FALLS)
            .envs(fell.map(|fell| (link::FALLS, fell.to_string())))
            .env(KEEPER_FD_VAR, theirs.as_raw_fd().to_string())
            .env(LISTENER_FD_VAR, listener.to_string())
            .env(link::VERSION_VAR, link::VERSION.to_string())
            .env_remove(crate::core::HANDOFF_VAR)
            .env_remove(HANDOFF_VAR)
            .env_remove(crate::apart::ITSELF)
            .stdin(Stdio::null())
            .spawn();
        let _ = sys::set_cloexec(listener, true);
        drop(theirs);
        let pid = spawned?.id() as Pid;
        self.sources.insert(fd, Source::Core);
        self.core = Some(CoreLink::new(pid, ours, Stage::Begun));
        let layout = Some(self.layout.clone());
        self.send_core(&ToCore::Hello { next_id: self.next_id, terminals: self.terminals.len() as u32, layout });
        let ids: Vec<u32> = self.terminals.keys().copied().collect();
        for id in ids {
            self.send_held(id);
        }
        self.refresh_all();
        self.watch_exit(pid);
        Ok(())
    }

    /// Watches a child until it exits. One already on its way out cannot be
    /// watched (ESRCH) and often cannot be collected yet either (measured:
    /// every time, 36 of 36), so it is waited for: it is gone in microseconds.
    /// One that somebody else collected has ended all the same: a script that
    /// begins the next version does that, as its shell waits for whatever
    /// ends. A Core that nobody starts again would be the least of it.
    fn watch_exit(&mut self, pid: Pid) {
        match self.kq.change(pid as usize, sys::EVFILT_PROC, sys::EV_ADD, sys::NOTE_EXIT | sys::NOTE_EXITSTATUS) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(sys::ESRCH) => self.exited(pid, sys::collect(pid).unwrap_or(UNSEEN)),
            Err(e) => eprintln!("moonship keeper: cannot watch process {pid} for its exit: {e}"),
        }
    }

    /// Sends a starting Core all it needs to rebuild Terminal `id`. A
    /// checkpoint too large to go in one message with the output since goes
    /// in pieces before it, all but its last.
    fn send_held(&mut self, id: u32) {
        let t = &self.terminals[&id];
        // The rest of the message takes a few dozen bytes.
        let whole = t.checkpoint.len() + t.since.len() + 64 <= link::MAX_FRAME;
        let last = if whole { 0 } else { t.checkpoint.len().saturating_sub(1) / link::PIECE * link::PIECE };
        let mut frames: Vec<Vec<u8>> =
            t.checkpoint[..last].chunks(link::PIECE).map(|piece| ToCore::Piece { id, bytes: piece.to_vec() }.encode()).collect();
        frames.push(
            ToCore::Held(Held {
                id,
                pid: t.pid,
                cols: t.cols,
                rows: t.rows,
                exit_status: t.exit_status,
                ended: t.ended,
                checkpoint: t.checkpoint[last..].to_vec(),
                upto: t.upto,
                since: t.since.clone(),
            })
            .encode(),
        );
        if let Some(core) = self.core.as_mut() {
            frames.iter().for_each(|frame| core.outbox.push(frame));
            self.flush_core();
        }
    }

    fn send_core(&mut self, message: &ToCore) {
        if let Some(core) = self.core.as_mut() {
            core.outbox.push(&message.encode());
            self.flush_core();
        }
    }

    /// Write straight from the shared buffer when the outbox is empty.
    /// Queue only what the socket did not take.
    fn send_buffer(&mut self, start: usize, len: usize) {
        let Some(core) = self.core.as_mut() else { return };
        let message = &self.buffer[start..start + len];
        let sent = if core.outbox.is_empty() { core.stream.write(message).unwrap_or(0) } else { 0 };
        core.outbox.push(&message[sent..]);
        self.flush_core();
    }

    fn flush_core(&mut self) {
        let Some(core) = self.core.as_mut() else { return };
        while !core.outbox.is_empty() {
            match core.stream.write(core.outbox.as_slice()) {
                Ok(n) => core.outbox.take(n),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let fd = core.stream.as_raw_fd() as usize;
                    let _ = self.kq.change(fd, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                // The Core is going away; its exit is handled when it comes.
                Err(_) => break,
            }
        }
        let owed = core.outbox.len();
        if owed > PAUSE_ABOVE && !self.throttled || owed < RESUME_BELOW && self.throttled {
            self.throttled = !self.throttled;
            self.refresh_all();
        }
    }

    fn read_core(&mut self) {
        let Some(core) = self.core.as_mut() else { return };
        let mut buf = [0; 64 << 10];
        loop {
            match core.stream.read(&mut buf) {
                Ok(0) => {
                    // The Core closed its end and is about to exit.
                    core.closed.get_or_insert_with(Instant::now);
                    let fd = core.stream.as_raw_fd() as usize;
                    let _ = self.kq.change(fd, sys::EVFILT_READ, sys::EV_DELETE, 0);
                    break;
                }
                Ok(n) if !core.broken => core.inbox.push(&buf[..n]),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        self.obey_inbox();
    }

    /// Carries out every whole message the Core has sent.
    fn obey_inbox(&mut self) {
        loop {
            let Some(core) = self.core.as_mut() else { return };
            match core.inbox.peek_frame(link::MAX_FRAME) {
                Ok(Some(message)) => {
                    let decoded = ToKeeper::decode(message);
                    if let Some(ToKeeper::Together { count }) = decoded
                        && !core.inbox.holds(count as usize + 1, link::MAX_FRAME)
                    {
                        return;
                    }
                    core.inbox.consume_frame(message.len());
                    if let Some(message) = &decoded {
                        core.said(message);
                    }
                    match decoded {
                        Some(message) => self.obey(message),
                        None => eprintln!("moonship keeper: ignored a malformed message from the Core"),
                    }
                }
                Ok(None) => return,
                Err(()) => {
                    // Nothing it sends is that large: the link is broken, and
                    // what follows on it is no message. A new Core starts.
                    eprintln!("moonship keeper: the Core sent an oversized frame; it is restarted");
                    core.inbox = Queue::default();
                    core.broken = true;
                    let _ = sys::signal_process(core.pid, sys::SIGKILL);
                    return;
                }
            }
        }
    }

    fn obey(&mut self, message: ToKeeper) {
        match message {
            ToKeeper::Open { id, program, argv, env, cwd, cols, rows } => {
                match self.open(id, &program, &argv, &env, &cwd, cols, rows) {
                    Ok(pid) => {
                        self.send_core(&ToCore::Opened { id, pid });
                        self.watch_exit(pid);
                    }
                    Err(e) => self.send_core(&ToCore::OpenFailed { id, reason: e.to_string() }),
                }
            }
            ToKeeper::Input { id, bytes } => {
                if let Some(t) = self.terminals.get_mut(&id) {
                    t.input.push(&bytes);
                    self.flush_input(id);
                }
            }
            ToKeeper::Redraw { id } => {
                if let Some(t) = self.terminals.get_mut(&id)
                    && !t.ended && t.exit_status.is_none() && t.input.is_empty()
                    && sys::editing_line(t.master.as_raw_fd(), t.pid)
                {
                    // A redraw is optional. Never queue Ctrl-L for a later
                    // reader if the nonblocking PTY cannot take it now.
                    let _ = t.master.write(&[0x0c]);
                }
            }
            ToKeeper::Piece { id, bytes } => {
                if let Some(t) = self.terminals.get_mut(&id) {
                    t.pending.extend_from_slice(&bytes);
                }
            }
            ToKeeper::Checkpoint { id, upto, screen } => {
                if let Some(t) = self.terminals.get_mut(&id) {
                    let screen = completed(&mut t.pending, screen);
                    if t.checkpointed(upto, screen) {
                        self.refresh(id);
                    }
                }
            }
            ToKeeper::Resize { id, cols, rows, upto, screen, cell } => {
                if let Some(t) = self.terminals.get_mut(&id) {
                    let screen = completed(&mut t.pending, screen);
                    (t.cols, t.rows) = (cols, rows);
                    t.cell = cell.or(t.cell);
                    if !t.ended {
                        // The kernel tells the program's foreground process
                        // group; the window's size in pixels as its cells'
                        // make it, once a window has told them.
                        let (width, height) = t.cell.unwrap_or((0, 0));
                        let size = sys::Winsize { ws_row: rows, ws_col: cols, ws_xpixel: cols.saturating_mul(width), ws_ypixel: rows.saturating_mul(height) };
                        if let Err(e) = sys::set_size(t.master.as_raw_fd(), &size) {
                            eprintln!("moonship keeper: cannot resize terminal {id}: {e}");
                        }
                    }
                    if t.checkpointed(upto, screen) {
                        self.refresh(id);
                    }
                }
            }
            ToKeeper::Close { id } => self.close(id),
            ToKeeper::Layout { bytes } => self.layout = bytes,
            ToKeeper::Pause { id } => self.set_paused(id, true),
            ToKeeper::Resume { id } => self.set_paused(id, false),
            ToKeeper::Shutdown => self.stopping = true,
            ToKeeper::Serves => {} // noted as it came (`CoreLink::said`)
            ToKeeper::Together { .. } => {} // all of them are there (`obey_inbox`)
            ToKeeper::Listens { made } => self.core_listens(made),
            // A Core queues a screen's pieces and the message completing them
            // at once, so none is half sent when it asks for a Handoff: the
            // next version needs no pieces.
            ToKeeper::Handoff => {
                debug_assert!(self.terminals.values().all(|t| t.pending.is_empty()));
                let reason = self.hand_over();
                self.send_core(&ToCore::HandoffFailed { reason });
            }
        }
    }

    /// Hands everything to the program that is installed now, in this same
    /// process, so that every program stays its child and every exit is
    /// still collected. Returns only if that did not happen, with the reason.
    fn hand_over(&mut self) -> String {
        if let Err(e) = self.check_lock() {
            return e.to_string();
        }
        let Some(program) = self.own() else { return format!("the program of Moonship is not at {} any more", self.exe.display()) };
        // The Core follows to the same one.
        if let Err(e) = self.publish_program(Some(&program)) {
            return format!("cannot tell which program it goes on from: {e}");
        }
        let Some(lock) = self.lock.as_ref().map(AsRawFd::as_raw_fd) else { return "it has no lock".into() };
        // One that nobody finds is not worth to be handed on.
        let listener = self.listener.as_ref().filter(|_| self.socket_is_there()).map(AsRawFd::as_raw_fd);
        let state = self.state(lock, listener);
        let mut inherited = vec![lock];
        inherited.extend(listener);
        inherited.extend(self.core.as_ref().map(|c| c.stream.as_raw_fd()));
        inherited.extend(self.terminals.values().map(|t| t.master.as_raw_fd()));
        handoff::hand_over(&self.runtime, &program, "keeper", HANDOFF_VAR, Some(TRIAL_VAR), &state, &inherited)
    }

    fn state(&self, lock: RawFd, listener: Option<RawFd>) -> Vec<u8> {
        let mut w = Writer::default();
        // One of before 0.62 has none to give to its next Core then, and is
        // not to read this.
        let version = if listener.is_some() { 3 } else { STATE_VERSION };
        w.tag(STATE_TAG).u32(version).u32(self.next_id);
        w.u32(lock as u32).u32(listener.unwrap_or(-1) as u32);
        w.u32(self.rise.falls).u32(u32::from(self.throttled));
        match &self.core {
            Some(c) => {
                w.u32(1).u32(c.pid as u32).u32(c.stream.as_raw_fd() as u32);
                w.bytes(c.inbox.as_slice()).bytes(c.outbox.as_slice()).u64(c.since.elapsed().as_millis() as u64);
            }
            None => {
                w.u32(0);
            }
        }
        w.u32(self.terminals.len() as u32);
        for (&id, t) in &self.terminals {
            w.u32(id).u32(t.pid as u32).u32(t.master.as_raw_fd() as u32);
            w.u32(u32::from(t.cols) << 16 | u32::from(t.rows));
            w.u32(t.exit_status.is_some() as u32 | (t.ended as u32) << 1 | (t.paused as u32) << 2);
            w.u32(t.exit_status.unwrap_or(0) as u32);
            w.bytes(&t.checkpoint).u64(t.upto).bytes(&t.since).bytes(t.input.as_slice());
        }
        let closed: Vec<(&Pid, &u32)> = self.by_pid.iter().filter(|(_, id)| !self.terminals.contains_key(id)).collect();
        w.u32(closed.len() as u32);
        for (&pid, &id) in closed {
            w.u32(pid as u32).u32(id);
        }
        w.bytes(&self.layout);
        let now = Instant::now();
        w.u32(self.hung_up.len() as u32);
        for &(group, due) in &self.hung_up {
            w.u32(group as u32).u32(due.saturating_duration_since(now).as_millis() as u32);
        }
        w.finish()
    }

    /// Goes on from the state the version before handed down through `fd`.
    /// That one is no more, and every program ends with this process: so what
    /// cannot be had is said, and costs no more than itself.
    fn restore(runtime: Runtime, fd: RawFd) -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        sys::keep_boot(|| {
            let (pid, started) = crate::restore::read(&crate::restore::path()?)?.owner;
            (pid == std::process::id()).then_some(started)
        });
        let (mut keeper, core, lost) = Self::adopt(runtime, fd, || Ok(queue()))?;
        if let Some(core) = core {
            let pid = core.pid;
            match keeper.adopt_core(core) {
                // After everything the previous version still owed the Core.
                Ok(()) => keeper.send_core(&ToCore::HandedOff),
                // Nobody hears that one any more: another is begun.
                Err(e) => {
                    eprintln!("moonship keeper: the link to the Core is lost in the handoff: {e}");
                    let _ = sys::signal_process(pid, sys::SIGKILL);
                    keeper.watch_exit(pid);
                }
            }
        }
        for (what, e) in lost {
            eprintln!("moonship keeper: {} is lost in the handoff: {e}", named(what));
            if let Some(id) = what {
                keeper.send_core(&ToCore::Ended { id });
            }
        }
        keeper.watch_all();
        keeper.obey_inbox();
        Ok(keeper)
    }

    /// A Keeper of this version with all that the state in `fd` names, but for
    /// the Core that runs, which comes beside it, and the Terminals that are
    /// lost, each with why. Nothing is told, read or begun yet: the version
    /// before has this tried in a process of its own before it gives way.
    fn adopt(runtime: Runtime, fd: RawFd, queue: impl FnOnce() -> io::Result<Kqueue>) -> io::Result<(Self, Option<LinkState>, Lost)> {
        let bytes = handoff::read_state(fd)?;
        let state = State::decode(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let mut keep = vec![state.lock];
        keep.extend(state.listener);
        keep.extend(state.core.as_ref().map(|c| c.fd));
        keep.extend(state.terminals.iter().map(|t| t.master));
        if let Err(e) = sys::close_inherited(&keep) {
            eprintln!("moonship keeper: what else was open stays so: {e}");
        }

        let mut lost = Vec::new();
        // Whichever of the two is not to be had is made anew (`place`).
        let [lock, listener] = [Some(state.lock), state.listener].map(|fd| sys::adopt(fd?).map_err(|e| lost.push((None, e))).ok());
        let socket = listener.as_ref().and_then(|_| runtime.socket_made());
        let mut keeper = Keeper {
            // The Keeper before wrote down from where it goes on. That can lead
            // to this file by another one, which an update replaces.
            exe: crate::program::of_keeper(&runtime).unwrap_or_else(own_program),
            moved: None,
            refused: None,
            lock: lock.map(File::from),
            lives: None,
            kq: queue()?,
            listener: listener.map(UnixListener::from),
            socket,
            runtime,
            core: None,
            terminals: BTreeMap::new(),
            sources: HashMap::new(),
            by_pid: HashMap::new(),
            next_id: state.next_id,
            throttled: state.throttled,
            // A new version is tried from the beginning.
            rise: Rise::new(),
            stopping: false,
            layout: state.layout,
            hung_up: state.hung_up.iter().map(|&(group, left)| (group, Instant::now() + left)).collect(),
            buffer: vec![0; OUTPUT_BUFFER].into_boxed_slice(),
        };
        keeper.by_pid.extend(state.closed);
        for t in state.terminals {
            if t.exit_status.is_none() {
                keeper.by_pid.insert(t.pid, t.id);
            }
            let (master, ended) = match sys::adopt(t.master) {
                Ok(master) => (File::from(master), t.ended),
                // It stays as it was last, as one that nothing holds open.
                Err(e) => {
                    lost.push((Some(t.id), e));
                    let Ok(nothing) = File::open("/dev/null") else { continue };
                    (nothing, true)
                }
            };
            keeper.sources.insert(master.as_raw_fd(), Source::Terminal(t.id));
            let terminal = Terminal {
                pid: t.pid,
                master,
                cols: t.cols,
                rows: t.rows,
                exit_status: t.exit_status,
                ended,
                paused: t.paused,
                reading: false, // the kqueue is new
                checkpoint: t.checkpoint,
                upto: t.upto,
                since: t.since,
                input: Queue::from(t.input),
                pending: Vec::new(),
                cell: None,
            };
            keeper.terminals.insert(t.id, terminal);
        }
        Ok((keeper, state.core, lost))
    }

    /// Takes the link to the Core over. That may end at any time, and of one
    /// that has is heard as of any other.
    fn adopt_core(&mut self, c: LinkState) -> io::Result<()> {
        let stream = UnixStream::from(sys::adopt(c.fd)?);
        // A Keeper of before made the socket with the system's 8 KiB. A Mac
        // refuses this once the other end is gone.
        let _ = sys::socket_buffers(c.fd);
        self.kq.change(c.fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        self.sources.insert(c.fd, Source::Core);
        // It is to follow now, and its time for that begins.
        self.core = Some(CoreLink { inbox: Queue::from(c.inbox), outbox: Queue::from(c.outbox), ..CoreLink::new(c.pid, stream, Stage::Follows) });
        Ok(())
    }

    /// Has a new queue tell of all there is. Exits that came meanwhile went to
    /// one that is gone: every live child is watched again, and one that left
    /// is collected.
    fn watch_all(&mut self) {
        self.terminals.values_mut().for_each(|t| t.reading = false);
        if let Some(core) = &self.core {
            let _ = self.kq.change(core.stream.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD, 0);
        }
        let live: Vec<Pid> = self.by_pid.keys().copied().chain(self.core.as_ref().map(|c| c.pid)).collect();
        for pid in live {
            self.watch_exit(pid);
        }
        self.arm_kill();
        self.start_core(); // only if there is none
        self.refresh_all();
        self.flush_core();
        let ids: Vec<u32> = self.terminals.keys().copied().collect();
        for id in ids {
            self.flush_input(id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open(
        &mut self,
        id: u32,
        program: &str,
        argv: &[String],
        env: &[String],
        cwd: &str,
        cols: u16,
        rows: u16,
    ) -> io::Result<Pid> {
        let program = CString::new(program)?;
        let argv = argv.iter().map(|a| CString::new(a.as_str())).collect::<Result<Vec<_>, _>>()?;
        let envp = env.iter().map(|e| CString::new(e.as_str())).collect::<Result<Vec<_>, _>>()?;
        let cwd = CString::new(cwd)?;
        let size = sys::Winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // A test has the system refuse one more than so many.
        #[cfg(debug_assertions)]
        if std::env::var("MOONSHIP_TEST_TERMINALS").ok().and_then(|most| most.parse().ok()).is_some_and(|most: usize| self.terminals.len() >= most) {
            return Err(io::Error::from_raw_os_error(if cfg!(target_os = "macos") { sys::ENXIO } else { sys::ENOSPC }));
        }
        let room = (0..ROOM).map(|_| File::open("/dev/null")).collect::<io::Result<Vec<File>>>()?;
        let spawned = sys::spawn_in_pty(&program, &argv, &envp, Some(&cwd), size)?;
        drop(room);
        let fd = spawned.master.as_raw_fd();
        sys::set_nonblocking(fd)?;
        self.sources.insert(fd, Source::Terminal(id));
        self.by_pid.insert(spawned.pid, id);
        self.next_id = self.next_id.max(id + 1);
        let terminal = Terminal {
            pid: spawned.pid,
            master: spawned.master,
            cols,
            rows,
            exit_status: None,
            ended: false,
            paused: false,
            reading: false,
            checkpoint: Vec::new(),
            upto: 0,
            since: Vec::new(),
            input: Queue::default(),
            pending: Vec::new(),
            cell: None,
        };
        self.terminals.insert(id, terminal);
        self.refresh(id);
        Ok(spawned.pid)
    }

    fn set_paused(&mut self, id: u32, paused: bool) {
        if let Some(t) = self.terminals.get_mut(&id) {
            t.paused = paused;
            self.refresh(id);
        }
    }

    /// Whether the PTY of Terminal `id` should be read now.
    fn should_read(&self, id: u32) -> bool {
        let Some(t) = self.terminals.get(&id) else { return false };
        (self.core.is_some() || self.rise.down.is_some()) && !self.throttled && !t.ended && !t.paused && t.since.len() < link::SINCE_LIMIT
    }

    /// Watches the PTY of Terminal `id` for output exactly when it should:
    /// until output comes, once. While its output is read the kqueue does
    /// not watch it, or each KiB the program writes meanwhile would tell
    /// the kqueue, as it waits for the read to make room.
    fn refresh(&mut self, id: u32) {
        let want = self.should_read(id);
        let Some(t) = self.terminals.get_mut(&id) else { return };
        if want != t.reading {
            let flags = if want { sys::EV_ADD | sys::EV_ONESHOT } else { sys::EV_DELETE };
            if self.kq.change(t.master.as_raw_fd() as usize, sys::EVFILT_READ, flags, 0).is_ok() || !want {
                t.reading = want;
            }
        }
    }

    fn refresh_all(&mut self) {
        let ids: Vec<u32> = self.terminals.keys().copied().collect();
        for id in ids {
            self.refresh(id);
        }
    }

    /// While one program refills its PTY, read the other. Finish both
    /// as soon as either runs dry so a key's echo never has to wait
    /// for the other program to write a full round.
    fn read_terminals<const N: usize>(&mut self, ids: [u32; N], share: usize) {
        let size = share + link::OUTPUT_HEAD;
        debug_assert!(N * size <= self.buffer.len());
        let files = ids.map(|id| &self.terminals[&id].master);
        let mut bursts = [Burst::default(); N];
        loop {
            let mut progress = false;
            for (i, burst) in bursts.iter_mut().enumerate() {
                let start = i * size + link::OUTPUT_HEAD;
                progress |= burst.read(files[i], &mut self.buffer[start..(i + 1) * size]);
            }
            if bursts.iter().any(|b| b.done) {
                break;
            }
            if !progress {
                (0..SPIN_PAUSE).for_each(|_| std::hint::spin_loop());
            }
        }
        // Account for every byte even if sending the first message
        // fills the Core's outbox and suspends further reads.
        for (i, (&id, burst)) in ids.iter().zip(bursts).enumerate() {
            let start = i * size;
            let at = start + link::OUTPUT_HEAD;
            let Some(t) = self.terminals.get_mut(&id) else { continue };
            t.ended = burst.ended;
            if burst.len > 0 {
                t.since.extend_from_slice(&self.buffer[at..at + burst.len]);
                self.buffer[start..at].copy_from_slice(&link::output_head(id, burst.len));
                self.send_buffer(start, link::OUTPUT_HEAD + burst.len);
            }
            if burst.ended {
                self.send_core(&ToCore::Ended { id });
            }
            self.refresh(id);
        }
    }

    /// Gives the program as much of its pending input as it takes now.
    fn flush_input(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        while !t.input.is_empty() {
            match t.master.write(t.input.as_slice()) {
                Ok(n) => t.input.take(n),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let fd = t.master.as_raw_fd() as usize;
                    let _ = self.kq.change(fd, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                    return;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                // The program is gone; what it never read goes with it.
                Err(_) => return t.input.clear(),
            }
        }
    }

    fn exited(&mut self, pid: Pid, status: i32) {
        if self.core.as_ref().is_some_and(|c| c.pid == pid) {
            return self.core_died();
        }
        // A closed Terminal's program is collected and forgotten.
        if let Some(id) = self.by_pid.remove(&pid)
            && let Some(t) = self.terminals.get_mut(&id)
        {
            t.exit_status = Some(status);
            self.send_core(&ToCore::Exited { id, status });
        }
    }

    /// Hangs a Terminal up, as closing its window would, and forgets it. Its
    /// program may take its time to leave, or ignore the hangup until it is
    /// killed: it stays watched, and is collected whenever it exits. One
    /// that has exited is not hung up: what of its session outlived it, as
    /// `nohup` and `disown` keep a job past the shell's `exit`, is left
    /// alone, as Rex leaves it, and its number may be another's by now.
    ///
    /// Since 0.31, everything of its session goes with it: each process
    /// group of the session its program began, background jobs in groups
    /// of their own and those of a program that ended among them, read
    /// while its terminal is still open. What left the session (`setsid`:
    /// a daemon, an app opened from the shell) is left alone, and what
    /// never was of it, though a terminal of the same number is its own, in
    /// a container; as is anything `spared` names.
    fn close(&mut self, id: u32) {
        let Some(t) = self.terminals.remove(&id) else { return };
        self.sources.remove(&t.master.as_raw_fd());
        let mut groups = sys::pty_device(t.master.as_raw_fd()).map(|tty| sys::session_groups(t.pid, tty, |pid| self.spared(pid))).unwrap_or_default();
        if t.exit_status.is_none() && !groups.contains(&t.pid) {
            groups.push(t.pid);
        }
        for group in groups {
            self.hang_up(group);
        }
    }

    /// A process a Terminal's close leaves alone though it is of its
    /// session: none yet. The seam for a chat's program that took the
    /// Terminal's conversation over and still holds it (the agents part).
    fn spared(&self, _pid: Pid) -> bool {
        false
    }

    /// Hangs up process group `group`, and lets a stopped one go on to
    /// leave; what is left of it a [`GRACE`] later is killed.
    fn hang_up(&mut self, group: Pid) {
        if self.hung_up.iter().any(|&(held, _)| held == group) {
            return;
        }
        let _ = sys::signal_group(group, sys::SIGHUP);
        let _ = sys::signal_group(group, sys::SIGCONT);
        self.hung_up.push((group, Instant::now() + GRACE));
        self.arm_kill();
    }

    /// Sets the timer for the group first due to be killed.
    fn arm_kill(&self) {
        if let Some(due) = self.hung_up.iter().map(|&(_, due)| due).min() {
            // In whole milliseconds, rounded up: one early would find none
            // due, and be set again for none.
            let left = due.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000);
            let _ = self.kq.after(KILL, Duration::from_millis(left as u64));
        }
    }

    /// Kills what is left of each group hung up a [`GRACE`] ago.
    fn kill_left(&mut self) {
        let now = Instant::now();
        self.hung_up.retain(|&(group, due)| {
            if due > now {
                return true;
            }
            // Still there past the grace: said, and killed.
            if sys::signal_group(group, 0).is_ok() {
                eprintln!("moonship keeper: process group {group} stayed past the hangup and is killed");
            }
            let _ = sys::signal_group(group, sys::SIGKILL);
            false
        });
        self.arm_kill();
    }

    /// Hangs up every Terminal, as closing it would, and leaves once every
    /// group hung up is gone or killed.
    fn stop(&mut self) {
        let ids: Vec<u32> = self.terminals.keys().copied().collect();
        for id in ids {
            self.close(id);
        }
        // Nobody is to wait for it any more.
        self.lives = None;
        while !self.hung_up.is_empty() {
            // None of it left to signal, but a program to collect, is gone:
            // kill then fails.
            self.hung_up.retain(|&(group, _)| sys::signal_group(group, 0).is_ok());
            self.kill_left();
            std::thread::sleep(Duration::from_millis(10));
        }
        self.leave_place();
    }
}

/// Bumped whenever the Keeper's encoding changes; see `handoff`. A version
/// reads every encoding the version before it wrote.
const STATE_VERSION: u32 = 4;
const STATE_TAG: u8 = b'K';

/// What a Keeper hands to its next version, as read back.
struct State {
    next_id: u32,
    lock: RawFd,
    /// None since version 4, which is written only then: the Core has made the
    /// one that is found (`place`).
    listener: Option<RawFd>,
    throttled: bool,
    core: Option<LinkState>,
    terminals: Vec<TerminalState>,
    /// The programs of closed Terminals, still to be collected, with the
    /// Terminals they were in. Since version 2.
    closed: Vec<(Pid, u32)>,
    /// The layout the Core keeps here. Since version 2.
    layout: Vec<u8>,
    /// The process groups hung up, each with how long it has before what
    /// is left of it is killed. Since version 3.
    hung_up: Vec<(Pid, Duration)>,
}

/// What of it could not be had, each with why: Terminals, and what it is found
/// by (`named`).
type Lost = Vec<(Option<u32>, io::Error)>;

struct LinkState {
    pid: Pid,
    fd: RawFd,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
}

struct TerminalState {
    id: u32,
    pid: Pid,
    master: RawFd,
    cols: u16,
    rows: u16,
    exit_status: Option<i32>,
    ended: bool,
    paused: bool,
    checkpoint: Vec<u8>,
    upto: u64,
    since: Vec<u8>,
    input: Vec<u8>,
}

impl State {
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let message = handoff::whole_frame(bytes).ok_or("the Keeper's handoff state is not one whole frame")?;
        let mut r = Reader(message);
        if r.u8() != Some(STATE_TAG) {
            return Err("this is not a Keeper's handoff state".into());
        }
        let version = match r.u32() {
            Some(v @ 1..=STATE_VERSION) => v,
            Some(v) => {
                return Err(format!(
                    "Keeper handoff state version {v} is not supported (this version reads 1 to {STATE_VERSION})"
                ));
            }
            None => return Err("the Keeper's handoff state is truncated".into()),
        };
        Self::fields(&mut r, version).and_then(|state| r.end(state)).ok_or_else(|| "the Keeper's handoff state is malformed".into())
    }

    fn fields(r: &mut Reader, version: u32) -> Option<Self> {
        let (next_id, lock, listener) = (r.u32()?, r.u32()? as RawFd, r.u32()? as RawFd);
        // How many Cores ended soon after they began, and below how long this
        // one runs: what a version of before went by.
        let (_, throttled) = (r.u32()?, r.u32()? != 0);
        let core = match r.u32()? {
            0 => None,
            _ => {
                let (pid, fd) = (r.u32()? as Pid, r.u32()? as RawFd);
                let (inbox, outbox) = (r.bytes()?.to_vec(), r.bytes()?.to_vec());
                r.u64()?;
                Some(LinkState { pid, fd, inbox, outbox })
            }
        };
        let mut terminals = Vec::new();
        for _ in 0..r.u32()? {
            let (id, pid, master, size) = (r.u32()?, r.u32()? as Pid, r.u32()? as RawFd, r.u32()?);
            let (flags, status) = (r.u32()?, r.u32()? as i32);
            let (checkpoint, upto) = (r.bytes()?.to_vec(), r.u64()?);
            let (since, input) = (r.bytes()?.to_vec(), r.bytes()?.to_vec());
            terminals.push(TerminalState {
                id,
                pid,
                master,
                cols: (size >> 16) as u16,
                rows: size as u16,
                exit_status: (flags & 1 != 0).then_some(status),
                ended: flags & 2 != 0,
                paused: flags & 4 != 0,
                checkpoint,
                upto,
                since,
                input,
            });
        }
        let (mut closed, mut layout) = (Vec::new(), Vec::new());
        if version >= 2 {
            for _ in 0..r.u32()? {
                closed.push((r.u32()? as Pid, r.u32()?));
            }
            layout = r.bytes()?.to_vec();
        }
        let mut hung_up = Vec::new();
        if version >= 3 {
            for _ in 0..r.u32()? {
                hung_up.push((r.u32()? as Pid, Duration::from_millis(u64::from(r.u32()?))));
            }
        }
        let listener = (listener >= 0).then_some(listener);
        Some(State { next_id, lock, listener, throttled, core, terminals, closed, layout, hung_up })
    }
}
