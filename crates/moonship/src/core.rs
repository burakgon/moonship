//! The Core: keeps every Terminal's screen and serves the `moonship` command
//! over a Unix socket. The Keeper holds the Terminals themselves, so a Core
//! can die, or hand off to its next version, without any program noticing
//! (ADR-0005). One thread, one kernel event queue.

mod above;
mod agent_tab;
mod alerts;
mod around;
mod begin;
mod carried;
mod conversations;
mod far;
mod files;
mod gate;
mod line_editor;
mod projects;
mod list;
mod held;
mod instead;
mod pages;
mod setup;
mod sleep;
mod sleeper;
mod signing;
mod turn;
mod updates;
pub use sleeper::home_beside;
pub(crate) use signing::words as sign_in_words;
mod who;
mod wrote;
use crate::agents::Agent;
use crate::antigravity;
use crate::chat::prompt;
use crate::claude::{self, Shown};
use crate::codex;
use crate::handoff::{self, ClientState, State, TerminalState};
use crate::keeper::{KEEPER_FD_VAR, LISTENER_FD_VAR};
use crate::layout::{self, Conversation, Layout, Phase, Resume, Untold};
use crate::link::{self, Held, ToCore, ToKeeper};
use crate::restore;
use crate::resume;
use crate::runtime::Runtime;
use crate::sys::{self, Kevent, Kqueue, Pid};
use crate::wire::{self, Queue, Reply, Request};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A bell this soon after the Terminal was written to answers a key, as
/// when a completion finds nothing or an editor refuses a motion: it asks
/// for nobody's attention.
const BELL_AFTER_WRITING: Duration = Duration::from_secs(2);

const COLS: u16 = 80;
const ROWS: u16 = 24;

/// A watcher owed more than this pauses its Terminal, so the program waits
/// instead of anything being dropped. The Terminal resumes once every
/// watcher is owed less than `RESUME_BELOW`.
const PAUSE_ABOVE: usize = 1 << 20;
const RESUME_BELOW: usize = 256 << 10;

/// A viewer owed more than this is sent nothing more until it has caught
/// up; then it is sent the screen afresh. Whoever only looks never makes a
/// program wait. Of a screen that shows images it is owed as much as those
/// take: that screen would bring all of them along, megabytes for each draw of
/// a Claude Code that shows some (0.55).
const VIEWER_BEHIND: usize = 48 << 10;

/// What a program draws on the alternate screen is a picture, which leaves no
/// history: once it has waited this long for a viewer, that is sent the screen
/// afresh as soon as it has got what it is owed.
const VIEWER_LATE: Duration = Duration::from_millis(100);

/// What the socket of a viewer is given at a time from then on, once most of
/// what it held is read, and for how long: a full one is half a second of what
/// a narrow line carries.
const SLOW_PIECE: usize = 8 << 10;
const SLOW_FOR: Duration = Duration::from_secs(10);

/// Stop at a complete frame when a single PTY read exceeds the viewer
/// budget. A slow connection must not drain an entire burst to resync.
const VIEWER_PIECE: usize = 32 << 10;

/// The largest piece of a screen sent in one frame.
const SCREEN_PIECE: usize = 1 << 20;

/// How much output a Terminal receives between checkpoints, at least: a
/// Core that dies replays about this much per Terminal. A larger screen, or
/// a long history, waits for `CHECKPOINT_SHARE` times as much output as its
/// last checkpoint took, so that writing checkpoints costs at most a
/// quarter of what reading the output did; but never for half of what the
/// Keeper keeps, which stops reading at that.
const CHECKPOINT_EVERY: u64 = 1 << 20;
const CHECKPOINT_SHARE: u64 = 4;
const CHECKPOINT_AT_MOST: u64 = link::SINCE_LIMIT as u64 / 2;

/// How long one turn of the Core's loop spends advancing pending finds,
/// so a full 8 MiB history never stalls output or input.
const FIND_SLICE: Duration = Duration::from_millis(1);

/// The variable through which a Core finds the state its previous version
/// handed down.
pub const HANDOFF_VAR: &str = "MOONSHIP_HANDOFF";

pub fn run() -> io::Result<()> {
    let runtime = Runtime::locate();
    let core = match std::env::var(HANDOFF_VAR) {
        Ok(fd) => {
            // The Keeper answers for a Core that it begins. One of an earlier
            // version may have nobody left who does.
            crate::apart::for_itself();
            Core::restore(runtime, handoff::parse_fd(&fd)?)?
        }
        Err(_) => Core::start(runtime)?,
    };
    core.serve()
}

fn inherited(var: &str) -> io::Result<OwnedFd> {
    let value = std::env::var(var).map_err(|_| io::Error::new(io::ErrorKind::NotFound, format!("{var} is not set")))?;
    sys::adopt(handoff::parse_fd(&value)?)
}

struct Terminal {
    pid: Pid,
    cols: u16,
    rows: u16,
    screen: vt::Screen,
    repaint: Option<line_editor::Repaint>,
    received: u64,
    checkpointed: u64,
    exit_status: Option<i32>,
    watchers: Vec<RawFd>,
    /// Clients waiting for the program to exit.
    waiters: Vec<RawFd>,
    /// Attach clients: shown the screen, then its output.
    viewers: Vec<RawFd>,
    /// Viewers that fell behind: sent nothing until they catch up.
    stale: Vec<RawFd>,
    /// The Keeper was asked to stop reading it until its watchers catch up.
    paused: bool,
    /// No process holds it open any more.
    ended: bool,
    /// How many bytes the last checkpoint took.
    last_checkpoint: u64,
    /// The output received when the Terminal was last asked whether it
    /// had gone quiet.
    ticked: u64,
    /// When the Terminal was last written to.
    written: Option<Instant>,
    /// What was typed there last, and how soon that showed.
    keyed: Option<gate::Keyed>,
    /// The output offset when a line was last written to the Terminal, after
    /// which a shell may work in another folder.
    line_at: Option<u64>,
    /// When it was opened, until it is known how its program began.
    opened: Option<Instant>,
    /// What was typed to its shell and runs in front of it.
    typed: Typed,
    /// How its agent stands with sleep.
    rest: sleep::Rest,
    /// What its agent left running as it ended its turn.
    left: Option<Left>,
}

/// The program in front of a Terminal's shell, and the agent it is. One that
/// starts another is looked at a few times. A job Ctrl-Z stopped stays the
/// one in front, until `fg` brings it back.
#[derive(Default)]
struct Typed {
    front: Pid,
    looks: u8,
    agent: Option<Agent>,
    /// Whether the agent is a job its shell holds stopped.
    stopped: bool,
    /// Whether it came back, in the group of the sh that waits for it.
    back: bool,
}

/// A socket with what is half read and what is still owed.
struct Peer {
    stream: UnixStream,
    inbox: Queue,
    outbox: Queue,
    /// Bytes of screens queued since the outbox was last empty: a viewer
    /// is behind only when it owes more than these and `VIEWER_BEHIND`.
    screens: usize,
    /// How long the last of them was.
    screen: usize,
    /// Since when it is owed something, and when it last waited for that
    /// for `VIEWER_LATE`.
    owed: Option<Instant>,
    waited: Option<Instant>,
}

impl Peer {
    fn new(stream: UnixStream) -> Self {
        Peer { stream, inbox: Queue::default(), outbox: Queue::default(), screens: 0, screen: 0, owed: None, waited: None }
    }

    /// Whether what a program draws is late for it, and more than the screen
    /// that would take its place, with `images` bytes of images.
    fn late(&mut self, images: usize) -> bool {
        self.waits() && self.outbox.len() > self.screens + self.screen.max(images)
    }

    fn waits(&mut self) -> bool {
        let waits = self.owed.is_some_and(|since| since.elapsed() >= VIEWER_LATE);
        if waits {
            self.waited = Some(Instant::now());
        }
        waits
    }

    /// Whether it waited a moment ago: its socket is not filled then.
    fn slow(&self) -> bool {
        self.waited.is_some_and(|at| at.elapsed() < SLOW_FOR)
    }

    fn behind(&self, images: usize) -> bool {
        self.outbox.len() > self.screens + VIEWER_BEHIND.max(images)
    }

    fn queue_output(&mut self, bytes: &[u8]) {
        let head = wire::output_head(bytes.len());
        if self.outbox.is_empty() && !self.slow() {
            // Straight into the socket without copying into the
            // outbox; only what the socket does not take waits there.
            let sent = self
                .stream
                .write_vectored(&[io::IoSlice::new(&head), io::IoSlice::new(bytes)])
                .unwrap_or(0);
            if sent >= head.len() + bytes.len() {
                return;
            }
            if sent < head.len() {
                self.outbox.push(&head[sent..]);
                self.outbox.push(bytes);
            } else {
                self.outbox.push(&bytes[sent - head.len()..]);
            }
        } else {
            self.outbox.push(&head);
            self.outbox.push(bytes);
        }
    }

    /// Reads all that is available into `buf`; `false` once the other side
    /// has gone.
    fn receive(&mut self, buf: &mut [u8]) -> bool {
        loop {
            match self.stream.read(buf) {
                Ok(0) => return false,
                Ok(n) => self.inbox.push(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return true,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
    }

    /// Writes what is owed as far as the socket takes it now, or a piece of it
    /// to a slow one: `Ok(true)` if the socket is to tell when it takes more,
    /// `Err` if the other side has gone.
    fn send(&mut self) -> io::Result<bool> {
        let slow = self.slow();
        while !self.outbox.is_empty() {
            let piece = if slow { SLOW_PIECE.min(self.outbox.len()) } else { self.outbox.len() };
            match self.stream.write(&self.outbox.as_slice()[..piece]) {
                Ok(n) => {
                    self.outbox.take(n);
                    if slow {
                        return Ok(true);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(true),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(false)
    }
}

/// A client following the Sidebar: what it was last told, and what may
/// have changed since.
#[derive(Default)]
struct Follower {
    /// The Sidebar as it was last told, encoded with its clock at rest.
    sidebar: Option<Vec<u8>>,
    /// Each Terminal's Facts as they were last told, encoded.
    facts: HashMap<u32, Vec<u8>>,
    /// The Sidebar may have changed since.
    sidebar_due: bool,
    /// The Terminals whose Facts may have changed since.
    due: BTreeSet<u32>,
}

/// A `Request::Find` still stepping through a Terminal's history.
struct PendingFind {
    client: RawFd,
    id: u32,
    count: bool,
    finder: vt::Finder,
}

/// What a watched file descriptor belongs to.
#[derive(Clone, Copy)]
enum Source {
    Listener,
    Client,
    Keeper,
    /// The hold on idle sleep began or ended.
    Awake,
    /// The branch of a checkout in the list was read.
    Branches,
    /// The agents of this computer were looked at, or set up.
    SetUp,
    /// What there is to bring by itself was looked for.
    UpdatesDue,
    /// The relay answered an alert to a phone.
    Alerts,
}

struct Core {
    /// The setups the next Terminal opened runs before its program, one after
    /// the other: of each the command, the folder of its repository in the
    /// project, the one it runs in and the workspace's name.
    begin: Vec<[String; 4]>,
    /// The first lines of the chat that is opened next.
    says: Vec<String>,
    runtime: Runtime,
    /// The path this Core was started from. A Handoff executes whatever
    /// binary is at this path at that moment.
    exe: PathBuf,
    /// When it was: it knows of nothing that was typed before.
    began: Instant,
    kq: Kqueue,
    listener: UnixListener,
    keeper: Peer,
    sources: HashMap<RawFd, Source>,
    clients: HashMap<RawFd, Peer>,
    terminals: BTreeMap<u32, Terminal>,
    /// Activity belongs to the window, across Splits and tab changes.
    /// An idle viewer may hear about a new Pane last, even seconds later.
    windows: Vec<handoff::Window>,
    /// Defer a size change on disconnect. Sending a new screen may itself
    /// discover another client that has gone away.
    refit: BTreeSet<u32>,
    next_id: u32,
    /// Set while the Keeper hands off, which it does before the Core: holds
    /// the client that asked for the Handoff, while it is still connected.
    handoff: Option<Option<RawFd>>,
    stopping: bool,
    layout: Layout,
    projects: crate::projects::Catalog,
    /// Whether the Keeper keeps layouts and closes Terminals: one older
    /// than both does neither, until it hands off.
    keeper_current: bool,
    /// The version of the link the Keeper speaks (`link::VERSION`).
    keeper_link: u32,
    followers: HashMap<RawFd, Follower>,
    /// Helpers asleep between turns, each on a dedicated client connection.
    listening: HashMap<u32, RawFd>,
    /// Opener, deadline for each one-shot inbox read. Never consumes a result.
    inboxes: HashMap<RawFd, (u32, Instant)>,
    /// What may have changed since the followers were last told: the
    /// layout, and the Facts of these Terminals.
    layout_changed: bool,
    /// The file of profiles as it was last looked at, and when.
    profiles: (Option<(std::time::SystemTime, u64)>, Instant),
    changed: BTreeSet<u32>,
    /// Whether what only the Core reads in the layout changed since the
    /// Keeper was last handed it.
    memory_changed: bool,
    /// The Keeper this Core runs under, as the restore file names it.
    owner: restore::Owner,
    /// Where the restore file is, if anywhere.
    restore_path: Option<PathBuf>,
    /// What the restore file was last given; `None` while it tells of
    /// another Keeper's Terminals, which wait to be restored and are never
    /// written over until they are.
    kept: Option<Vec<u8>>,
    /// Those Terminals are back, though the file could not be told: the disk
    /// was full.
    taken: bool,
    /// Puts that file on the disk itself, and those of the sleepers, once the
    /// Core serves.
    flusher: Option<restore::Flusher>,
    /// Whether what comes back after a reboot may have changed since it
    /// was last kept.
    restore_changed: bool,
    /// The Terminals whose agent is at work, or asks, as the restore file has
    /// it: where the computer goes down, that was cut off. One that ends stays
    /// for as long as its command does, since the computer may be going down.
    at_work: BTreeSet<u32>,
    /// The Terminals whose shell may have moved to another folder since the
    /// turn began: asked once a turn, however much output comes.
    following: BTreeSet<u32>,
    /// A Terminal has had output since the Terminals were last asked
    /// whether they had gone quiet: they will be, in a moment.
    settling: bool,
    /// The Terminals it is being found out of which conversation they show,
    /// with how often it was tried.
    looks: BTreeMap<u32, usize>,
    /// The Terminals whose Claude Code goes back from its list of sessions,
    /// as something is to be typed to the one it showed: since when, and how
    /// often it was asked to.
    backs: BTreeMap<u32, (Instant, u32)>,
    /// How far each Terminal's Codex that does not tell was looked into.
    codexes: BTreeMap<u32, codex::Shown>,
    /// What the conversation is called that each Terminal's Antigravity
    /// shows.
    antigravities: BTreeMap<u32, antigravity::Called>,
    /// Finds still stepping through a Terminal's history, one slice a turn.
    finds: Vec<PendingFind>,
    /// The conversation each Terminal was opened to resume, and when, until
    /// its agent tells which one it has: a second resume in that moment
    /// would start it twice.
    resuming: BTreeMap<u32, (&'static str, String, Instant)>,
    /// How each program that a Restore brought back is resumed, until it has
    /// told so itself or has ended: a computer that ends before that brings it
    /// back again.
    returned: BTreeMap<u32, Resume>,
    /// parity (0.29): what the agent a chat runs in its Terminal form told,
    /// by Terminal, kept for the chat and taken for nothing else.
    held: BTreeMap<u32, held::Kept>,
    /// The chats opened in the place of a Terminal that still is there.
    instead: BTreeMap<u32, u32>,
    around: around::Told,
    /// What sockets are read into, made once.
    buffer: Box<[u8]>,
    /// What keeps the computer from idle sleep while an agent works.
    keeping: crate::awake::Keeping,
    /// The agents at work, as the program that keeps their files is told.
    files: files::Files,
    /// The rows a person put away, and the notifications.
    list: list::List,
    /// The updates and installs of agents this computer keeps, each in a
    /// Terminal nobody sees.
    updates: updates::Updates,
    signing: signing::Signing,
    set_up: setup::SetUp,
    /// The phones told of them while Moonship is closed there.
    phones: alerts::Phones,
    /// The agent each Terminal opened as `install:NAME` installs: a second
    /// install of one waits until its first ended.
    installs: BTreeMap<u32, String>,
    /// The processes that took a scheduled task's turn, each with when it
    /// started: what they start, no person did.
    runs: BTreeMap<Pid, u64>,
    /// The connections that give a start its place in the Terminal it waits
    /// in.
    placing: BTreeMap<RawFd, begin::Placing>,
    /// What the next chat that a connection has opened is to say first.
    firsts: BTreeMap<RawFd, Vec<String>>,
    /// The Terminals into which only one connection's words go now, with
    /// what others wrote there meanwhile.
    gates: BTreeMap<u32, gate::Gate>,
    /// The Terminals whose program draws a taller screen for a moment.
    taller: BTreeMap<u32, above::Taller>,
    /// The connections whose gate opened by itself, with its Terminal, until
    /// they say that they know.
    opened: BTreeSet<(RawFd, u32)>,
    /// The far ends of Bridges it began in this login, and for whom.
    far_ends: far::FarEnds,
    /// The pages of this computer's browser, and the windows that show them.
    pages: pages::Pages,
    /// The conversations that went to a project, as they can come back, and
    /// what those without one made.
    turns: turn::Turns,
}

/// What a Terminal runs: the path of its program, its arguments and its
/// environment.
type Ready = (PathBuf, Vec<String>, Vec<(String, String)>);

/// What is to be started, before its Terminal has it.
struct Called<'a> {
    argv: &'a [String],
    /// It is a chat's program, which runs a setup itself.
    chat: bool,
    profile: Option<&'a crate::profiles::Start>,
    cwd: &'a str,
    workspace: Option<&'a str>,
    env: &'a [String],
}

impl Core {
    /// Starts a Core under its Keeper, rebuilding every screen from what the
    /// Keeper holds before serving anyone, so that no client ever finds a
    /// Terminal missing.
    fn start(runtime: Runtime) -> io::Result<Self> {
        let mut keeper = UnixStream::from(inherited(KEEPER_FD_VAR)?);
        // A Keeper of before made the socket with the system's 8 KiB.
        sys::socket_buffers(keeper.as_raw_fd())?;
        let listener = UnixListener::from(inherited(LISTENER_FD_VAR)?);
        let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("the Keeper did not {what}"));
        let hello = ToCore::decode(&wire::receive(&mut keeper, link::MAX_FRAME)?);
        let Some(ToCore::Hello { next_id, terminals: count, layout }) = hello else {
            return Err(invalid("say hello"));
        };
        let mut terminals = BTreeMap::new();
        for _ in 0..count {
            // A large checkpoint comes in pieces before the rest.
            let mut pieces = Vec::new();
            let held = loop {
                match ToCore::decode(&wire::receive(&mut keeper, link::MAX_FRAME)?) {
                    Some(ToCore::Piece { id, bytes }) if !terminals.contains_key(&id) => pieces.push((id, bytes)),
                    Some(ToCore::Held(mut held)) if pieces.iter().all(|&(id, _)| id == held.id) => {
                        if !pieces.is_empty() {
                            let mut checkpoint = Vec::with_capacity(pieces.len() * link::PIECE + held.checkpoint.len());
                            pieces.iter().for_each(|(_, bytes)| checkpoint.extend_from_slice(bytes));
                            checkpoint.extend_from_slice(&held.checkpoint);
                            held.checkpoint = checkpoint;
                        }
                        break held;
                    }
                    _ => return Err(invalid("hand over every Terminal")),
                }
            };
            terminals.insert(held.id, rebuild(held));
        }
        keeper.set_nonblocking(true)?;
        // On a full disk the Terminals still have their Core: only what looks
        // for its number does not find it.
        if let Err(e) = std::fs::write(runtime.pid_file(), std::process::id().to_string()) {
            eprintln!("moonship: cannot write core.pid: {e}");
        }
        let mut core = Core::new(runtime, listener, Peer::new(keeper), next_id)?;
        core.terminals = terminals;
        // An older Keeper keeps no layout: this Core keeps it to itself.
        core.keeper_current = layout.is_some();
        core.keeper_link = std::env::var(link::VERSION_VAR).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        core.take_sleepers(false);
        core.take_layout(&layout.unwrap_or_default());
        core.take_turns();
        // Not the first Core of its Keeper: a window may be there already.
        if !core.terminals.is_empty() {
            core.pages.begun_anew(Instant::now());
        }
        Ok(core)
    }

    /// Takes the layout a previous Core kept, as it holds now: Terminals
    /// it does not know become Tabs, those gone leave it; one it cannot
    /// read is no layout. Then looks at what runs in front of each shell,
    /// as a program may have left while no Core ran, and judges every
    /// Status, as the rebuilt screens report it: what was judged before
    /// marks nothing again.
    fn take_layout(&mut self, bytes: &[u8]) {
        let taken = bytes.strip_suffix(TAKEN).and_then(Layout::decode);
        if taken.is_some() {
            // The file still tells of them as of another Keeper's.
            self.taken = true;
            self.kept.get_or_insert_default();
            self.projects.none_waits();
        }
        self.layout = taken.or_else(|| Layout::decode(bytes)).unwrap_or_default();
        // Those of updates are no one's to see, and stay so.
        let ids: Vec<u32> = self.terminals.keys().copied().filter(|&id| !self.aside(id)).collect();
        self.layout.reconcile(&ids);
        projects::keep_names(&mut self.projects, &mut self.layout);
        // Upgrading from before Projects, the first known folder is the
        // best available launch location. Parents always precede Helpers.
        for &id in &ids {
            if let Some(row) = self.layout.workspaces.get(&id).and_then(|w| self.row_now(w)) {
                self.layout.workspaces.insert(id, row);
            } else if let Some(folder) = self.layout.folder(id).map(String::from) {
                self.remember_workspace(id, self.layout.opener(id), &folder);
            }
        }
        // What closed its last Terminal while no Core ran leaves, if it was
        // without a project.
        self.leave_empty();
        let interrupted: Vec<_> = self.layout.consultations.all().iter()
            .filter(|t| t.open() && !self.live(t.terminal)).map(|t| t.terminal).collect();
        for id in interrupted {
            self.layout.consultations.ended(id, false);
        }
        for &id in &ids {
            self.watch_front(id);
            self.find_typed(id);
        }
        for (id, pid, started) in self.layout.questions.sources() {
            if !self.live(id) || self.who(u32::try_from(pid).ok()).terminal() != Some(id)
                || sys::process(pid).is_none_or(|p| p.started != started) || !self.hear_end(pid)
            {
                self.layout.questions.forget(id, pid, started);
                if self.layout.questions.count(id) == 0 { self.layout.questions_ended(id); }
            }
        }
        // What told how to resume it and ended while no Core ran is
        // forgotten; the end of the rest is heard.
        for (pid, started) in self.layout.resume_owners() {
            let running = sys::process(pid).is_some_and(|process| process.started == started);
            if !running || !self.hear_end(pid) {
                self.layout.forget_resumes(pid, |r| r.started == started);
            }
        }
        for (pid, argv) in self.layout.joinable() {
            self.layout.serves(pid, has_server(pid, &argv));
        }
        let (updates, signing) = (&self.updates, &self.signing);
        for (&id, t) in self.terminals.iter().filter(|(id, _)| !updates.hides(**id) && !signing.hides(**id)) {
            self.layout.judge(id, speaks(id, t, &self.layout).map(|record| does(record, t)));
            // Nothing tells since when one is as it is that the Core before
            // this one did not know of.
            let seen = if self.layout.stamped(id) { seconds() } else { 0 };
            let phase = phase(id, t, &self.layout);
            if at_work(phase, t) {
                self.at_work.insert(id);
            }
            self.layout.stamp(id, phase, seen);
        }
        // What sessions in the background told a Terminal that need not show
        // them, as the hook of before did; then what those Terminals show
        // whose Claude Code left its own to the background.
        for (pid, started) in self.layout.resume_owners() {
            if claude::session(pid).is_some_and(|session| session.background) {
                self.layout.forget_resumes(pid, |r| r.started == started);
            }
        }
        for &id in &ids {
            self.look_served(id);
            self.check_left(id);
            self.find_shown(id);
            self.find_untold(id);
        }
        self.keep_layout();
    }

    /// Hands the layout to the Keeper, which keeps it for the next Core:
    /// every change to it comes here, and so do the followers' news, but
    /// for what only the Core reads in it, which waits for the next turn.
    fn keep_layout(&mut self) {
        self.layout_changed = true;
        self.memory_changed = false;
        self.restore_changed = true;
        if self.keeper_current {
            self.send_keeper(&ToKeeper::Layout { bytes: self.layout_held() });
        }
    }

    /// Hands the layout to the Keeper before going on, as far as its
    /// socket takes it: a client told of a change finds it after any crash.
    fn keep_layout_now(&mut self) {
        self.keep_layout();
        if !self.keeper.outbox.is_empty() {
            let _ = self.keeper.stream.set_nonblocking(false);
            self.flush_keeper();
            let _ = self.keeper.stream.set_nonblocking(true);
        }
    }

    /// The layout as the next Core takes it.
    fn layout_held(&self) -> Vec<u8> {
        let mut bytes = self.layout.encode();
        if self.taken {
            bytes.extend_from_slice(TAKEN);
        }
        bytes
    }

    /// What comes back after a reboot, and which of it is without a project:
    /// of that, what an agent has a conversation in, with all its tabs. A
    /// shell alone does not come back.
    fn restorable(&self) -> (Layout, BTreeSet<String>) {
        let mut saved = self.layout.restorable();
        // What was brought back a moment ago comes back once more.
        for (&id, resume) in &self.returned {
            if saved.contains(id) && saved.resumes(id).next().is_none() {
                saved.set_resume(id, 0, resume.clone());
            }
        }
        let talks = |id: u32| self.terminals.get(&id).is_some_and(|t| t.rest.sleeper.is_some()) || saved.resumes(id).any(|r| r.uid == sys::uid() && resume::trusted(&r.argv).is_some());
        let temps: Vec<(u32, &String)> = saved.workspaces.iter().filter(|(_, workspace)| self.projects.is_temp(workspace)).map(|(&id, workspace)| (id, workspace)).collect();
        let kept: BTreeSet<String> = temps.iter().filter(|(id, _)| talks(*id)).map(|(_, workspace)| (*workspace).clone()).collect();
        let gone: Vec<u32> = temps.into_iter().filter(|(id, workspace)| saved.contains(*id) && !kept.contains(*workspace)).map(|(id, _)| id).collect();
        for id in gone {
            if saved.contains(id) {
                saved.remove(id);
            }
        }
        // An agent asleep sleeps on, by its record, and what nobody read of it
        // waits on; a Core of before, which reads neither, opens its
        // conversation as of any agent.
        for (id, sleeper) in self.sleepers().filter(|(id, _)| saved.contains(*id)).collect::<Vec<_>>() {
            if self.layout.unseen(id) {
                saved.waits_on(id);
            }
            saved.set_resume(id, 0, Resume { started: 0, depth: 0, uid: sys::uid(), time: 0, argv: sleeper.command.clone(), cwd: sleeper.folder.clone(), folder: String::new() });
        }
        // What was at work is told as cut off then. Not since when, which would
        // have the file written with each turn's second.
        for &id in &self.at_work {
            if saved.contains(id) && saved.resumes(id).next().is_some() {
                saved.stamp(id, Some(Phase::Works), 0);
            }
        }
        (saved, kept)
    }

    /// The same as the file holds it.
    fn restorable_bytes(&self) -> Vec<u8> {
        let (saved, temps) = self.restorable();
        restore::encode(self.owner, &saved, &self.projects.temps_of(&temps))
    }

    /// Writes what comes back after a reboot, if it changed, unless the
    /// file tells of Terminals that wait to be restored. The serve loop
    /// does at each turn, before the turn's requests are heard. The records of
    /// the agents asleep come first: with this file goes what the Keeper before
    /// kept of them.
    fn keep_restorable(&mut self) {
        self.restore_changed = false;
        let (layout, terminals) = (&self.layout, &self.terminals);
        self.at_work.retain(|id| terminals.contains_key(id));
        self.returned.retain(|id, _| terminals.get(id).is_some_and(goes_on) && layout.resumes(*id).next().is_none());
        let (saved, temps) = self.restorable();
        self.projects.kept_are(&temps);
        if !self.keep_sleepers() {
            return;
        }
        let (Some(path), Some(kept)) = (&self.restore_path, &self.kept) else { return };
        let bytes = restore::encode(self.owner, &saved, &self.projects.temps_of(&temps));
        if bytes == *kept {
            return;
        }
        if restore::write(path, &bytes).is_ok() {
            self.kept = Some(bytes);
            self.taken = false;
            self.flush_kept();
        } else {
            self.keeps_again();
        }
    }

    /// Writes once more in a while what could not be written: a full disk has
    /// room again at some time, and nothing else may change until then.
    fn keeps_again(&self) {
        let _ = self.kq.after(KEEP, KEEP_AGAIN);
    }

    /// Has what was written of what comes back put on the disk itself, a
    /// moment later.
    fn flush_kept(&self) {
        self.flusher.iter().for_each(restore::Flusher::changed);
    }

    /// A report of how to resume a program in Terminal `id` (OSC 7577):
    /// heard only if signed with the Terminal's secret within a minute of
    /// now, and no older than what the same program last told.
    fn heard_resume(&mut self, id: u32, body: &[u8]) {
        let (Some(t), Some(token)) = (self.terminals.get(&id), self.layout.token(id)) else { return };
        let now = seconds();
        let Some(heard) = resume::hear(body, token, now) else { return };
        // A program there tells for itself now, even one already gone.
        self.resuming.remove(&id);
        if self.layout.resume(id, heard.pid).is_some_and(|told| told.time > heard.time) {
            return;
        }
        let top = t.pid;
        // What a chat had a Codex open holds until that tells for itself.
        if self.codexes.get_mut(&id).is_some_and(|kept| kept.told(heard.pid)) {
            self.find_codex(id);
        }
        // The agent a chat runs in its Terminal form: the chat's (parity).
        if self.held_report(id, &heard, body) {
            return;
        }
        let (chats, talks) = (self.layout.chats(), self.layout.talks());
        let changed = match heard.report {
            // A report that is no good takes back whatever its program
            // told before.
            None => self.layout.void_resumes(heard.pid),
            Some(report) => {
                let Some(owner) = sys::process(heard.pid) else { return };
                // The hook of before told of sessions in the background, too.
                if claude::session(heard.pid).is_some_and(|session| session.background) {
                    return;
                }
                let (argv, cwd) = match report {
                    resume::Report::Clear => (Vec::new(), None),
                    resume::Report::Set { argv, cwd } => (argv, cwd),
                };
                // Where it works now stands in for a folder it did not name.
                let folder = if cwd.is_none() { sys::folder(heard.pid).unwrap_or_default() } else { String::new() };
                let (started, depth, uid, time, cwd) = (owner.started, depth_below(heard.pid, top), sys::uid(), heard.time, cwd.unwrap_or_default());
                let server = has_server(heard.pid, &argv);
                self.layout.set_resume(id, heard.pid, Resume { started, depth, uid, time, argv, cwd, folder });
                self.layout.serves(heard.pid, server);
                if !self.hear_end(heard.pid) {
                    self.layout.forget_resumes(heard.pid, |r| r.started == started);
                }
                // A Codex may show on what it takes back here.
                self.find_codex(id);
                true
            }
        };
        if changed {
            self.memory_changed = true;
            self.restore_changed = true;
            // A chat says it is one in its report: the Sidebar tells, and
            // only then.
            self.layout_changed |= self.layout.chats() != chats || self.layout.talks() != talks;
            // Whether it can be put to sleep now is told.
            self.changed.insert(id);
        }
        self.came_back(id);
    }

    /// Goes on with the conversation of the agent in Terminal `id` as a
    /// chat: a new Tab in its place, from the resume command its agent
    /// reported; the old one is hung up, and the chat starts the agent only
    /// once the old one is gone.
    fn as_chat(&mut self, id: u32) -> Reply {
        if let Some(sleeper) = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()) {
            return Reply::Failed { reason: crate::asleep::refusal(sleeper.agent.title(), id) };
        }
        if !self.live(id) {
            return Reply::Failed { reason: format!("no terminal {id}") };
        }
        // One in the background goes on there: no other can take it up. A
        // Pi's file is its alone.
        let own = self.layout.teller(id).is_some_and(|(_, own)| own);
        let shown = self.layout.conversation(id).filter(|shown| own || shown.agent == "pi");
        let Some(Conversation { agent: whose, pid, session, folder }) = shown else {
            return Reply::Failed { reason: "This Terminal tells of no Claude Code conversation to go on with.".into() };
        };
        let name = if whose == "pi" { "Pi" } else { "Claude Code" };
        // Its program ends for this: never in the middle of its work, nor
        // over what it asks.
        let status = self.terminals.get(&id).and_then(|t| agent(id, t, &self.layout)).map(|agent| agent.status).unwrap_or_default();
        if self.terminals.get(&id).and_then(|t| speaks(id, t, &self.layout)).and_then(leaves).is_some() {
            return Reply::Failed { reason: format!("A command that {name} started is still running, and would end: stop it first.") };
        }
        match status.as_str() {
            "working" => return Reply::Failed { reason: format!("{name} is working: stop it first.") },
            "blocked" => return Reply::Failed { reason: format!("{name} asks something: answer it first.") },
            _ => {}
        }
        let Some(exe) = self.exe.to_str().map(str::to_owned) else { return Reply::Failed { reason: "Moonship's path is not UTF-8".into() } };
        let folder = folder.or_else(|| self.layout.folder(id).map(str::to_owned)).unwrap_or_default();
        let mut argv: Vec<String> = [exe.as_str(), "chat", "--agent", whose, "--resume", &session, "--after", &pid.to_string()].map(str::to_owned).to_vec();
        // What was chosen since its last answer is in no record.
        if whose == "claude"
            && let Some(effort) = self.terminals.get(&id).and_then(|t| crate::chat::effort(&t.screen))
        {
            argv.extend(["--effort".to_owned(), effort]);
        }
        let workspace = self.layout.workspaces.get(&id).cloned();
        let place = self.layout.place(id);
        // The same agent in the same home: its conversation is there.
        let profile = Some((self.layout.profile(id).to_owned(), self.layout.extras(id).to_owned())).filter(|(profile, _)| !profile.is_empty());
        let through = profile.as_ref().map(|(profile, extras)| crate::profiles::Through { profile, extras });
        match self.open_in(&argv, &folder, &[], None, workspace.as_deref(), through) {
            Ok(new) => {
                let _ = self.layout.tab(new, place);
                self.list_goes_on(id, new);
                self.close(id);
                self.keep_layout_now();
                Reply::Opened { id: new }
            }
            Err(e) => Reply::Failed { reason: e.to_string() },
        }
    }

    /// Whether Claude Code in Terminal `id` left its conversation to the
    /// background, where nothing in the Terminal tells: under tmux, and
    /// while no Core ran.
    fn check_left(&mut self, id: u32) {
        if let Some((pid, true)) = self.layout.teller(id)
            && claude::session(pid).is_some_and(|session| session.left())
        {
            self.left(id);
            self.look_for(id, 0);
        }
    }

    /// Claude Code in Terminal `id` took back its Status: it ends, or left
    /// its conversation and shows its list of those in the background, from
    /// which it goes back to that one. That one is still what a chat reads
    /// there, wherever it goes on; nothing is typed to it until it is in
    /// front again (`goes_back`).
    fn left(&mut self, id: u32) {
        let talks = self.layout.talks();
        self.layout.listing(id);
        self.looks.remove(&id);
        self.backs.remove(&id);
        self.layout_changed |= self.layout.talks() != talks;
    }

    /// Finds out in a moment what Terminal `id` shows: a title goes with its
    /// Status, but comes after it.
    fn look_for(&mut self, id: u32, tries: usize) {
        if let Some(&delay) = LOOKS.get(tries) {
            self.looks.insert(id, tries);
            let _ = self.kq.after(LOOK + id as usize, delay);
        }
    }

    /// Finds which conversation Terminal `id` shows since its Claude Code
    /// left its own, or goes back to from its list, which has no Status: that
    /// one, in the background by now, or another from there that a person
    /// opened. None where that cannot be told: a chat missed is found in the
    /// Terminal, a wrong one misleads. One that the Claude Code of another
    /// Terminal left there stays that Terminal's, also while it is open here:
    /// two chats of one conversation were taken for two, and what was written
    /// in one went to the agent of the other (0.50).
    fn find_shown(&mut self, id: u32) {
        let Some(tries) = self.looks.remove(&id) else { return };
        let (Some((teller, false)), Some(t)) = (self.layout.teller(id), self.terminals.get(&id)) else { return };
        let talks = self.layout.talks();
        let (tells, listed) = (!t.screen.records().is_empty(), self.layout.listed(id));
        let (mut anothers, had) = (None, self.layout.anothers(id).is_some());
        let left = claude::session(teller).filter(claude::Session::left);
        let found = match left {
            // As after it was suspended.
            None if tells => {
                self.layout.come_back(id);
                self.layout_changed |= self.layout.talks() != talks;
                return;
            }
            // Suspended, or it is about to be written down that it left: it
            // is what it showed.
            None => return self.look_for(id, tries + 1),
            Some(own) => {
                let last = self.layout.shown_from_background(id).filter(|pid| sys::process(*pid).is_some());
                let last = last.and_then(|pid| Some((pid, claude::session(pid).filter(|session| session.background)?)));
                let shown = match last {
                    // The same process goes on, after `/clear` in another
                    // session.
                    Some((pid, session)) if !tells || !listed => Shown::This(pid, session),
                    _ if tells => claude::shown(teller, t.screen.title(), &own.parked, &self.shown_elsewhere(id), &self.left_elsewhere(id)),
                    // Under tmux no Status tells what is there.
                    _ if !sys::front_group(t.pid).is_some_and(|front| sys::in_group(teller, front)) => {
                        self.layout.leave(id, None, false);
                        self.layout_changed |= self.layout.talks() != talks;
                        return;
                    }
                    _ => claude::runs(teller, &own.parked).map_or(Shown::Unknown, |(pid, session)| Shown::This(pid, session)),
                };
                // Another Terminal's stands there: this one's is its own.
                if shown == Shown::Anothers {
                    anothers = Some(claude::called(teller, &own.parked));
                }
                let found = match shown {
                    Shown::This(pid, session) => Some((pid, session)),
                    Shown::Anothers => claude::runs(teller, &own.parked),
                    Shown::Unknown => None,
                };
                // Its own, unless another conversation was begun in it since:
                // a job is named by the session it was made for.
                found.map(|(pid, session)| (pid, own.parked == session.job && session.id.starts_with(&session.job), session))
            }
        };
        if let Some((pid, ..)) = &found {
            self.hear_end(*pid);
        }
        if found.is_none() || anothers.is_some() {
            // Just opened, or its process has just gone and it goes on in
            // another: until the next look it is what it was.
            self.look_for(id, tries + 1);
            if tries == 0 {
                return;
            }
        }
        let own = found.as_ref().is_some_and(|(_, own, _)| *own);
        let shows = found.map(|(pid, _, session)| Untold { pid, session: session.id, folder: session.folder });
        match anothers {
            Some(name) => self.layout.show_anothers(id, shows, name),
            None if tells => {
                self.backs.remove(&id);
                self.layout.leave(id, shows, own);
            }
            None => self.layout.list(id, shows, own),
        }
        // Its row goes by its own, and tells nothing of the other.
        if self.layout.anothers(id).is_some() != had {
            self.judge(id);
        }
        self.layout_changed |= self.layout.talks() != talks;
    }

    /// The conversations from the background that Terminals other than `id`
    /// show, by their processes.
    fn shown_elsewhere(&self, id: u32) -> Vec<Pid> {
        let others = self.layout.terminals().into_iter().filter(|other| *other != id && !self.layout.listed(*other));
        others.filter_map(|other| self.layout.shown_from_background(other)).collect()
    }

    /// The jobs that the Claude Code of Terminals other than `id` left its
    /// conversation to, also that of a chat in Terminal form, which leads the
    /// group in front there.
    fn left_elsewhere(&self, id: u32) -> Vec<String> {
        let others = self.terminals.iter().filter(|(other, t)| **other != id && t.exit_status.is_none());
        let claudes = others.filter_map(|(other, t)| self.layout.teller(*other).map(|(teller, _)| teller).or_else(|| sys::front_group(t.pid)));
        claudes.filter_map(claude::session).map(|session| session.parked).filter(|job| !job.is_empty()).collect()
    }

    /// Something is to be typed to the conversation Terminal `id` showed, and
    /// Claude Code's list of sessions is in front, whose field would begin
    /// another with it, or another Terminal's conversation, whose agent would
    /// have it: it goes back to that one, by the keys a person has for it, by
    /// way of the list. Until it is there what is to be typed waits; not where
    /// there is no way back, or it was tried in vain.
    fn goes_back(&mut self, id: u32) -> Result<(), &'static str> {
        /// How long the list has to go once it was asked to.
        const GOES: Duration = Duration::from_millis(1500);
        /// How long nobody typed there: what they did may open one of them.
        const STILL: Duration = Duration::from_millis(300);
        const TRIES: u32 = 3;
        let Some(t) = self.terminals.get(&id) else { return Err(wire::ELSEWHERE) };
        // What it shows after it is found in a moment.
        let Some(shown) = self.layout.shown_from_background(id).and_then(claude::session) else { return Ok(()) };
        let lists = t.screen.records().is_empty() && claude::lists(t.screen.title());
        if !lists && self.layout.anothers(id).is_none() {
            return Ok(());
        }
        let (at, tries) = self.backs.get(&id).copied().map_or((None, 0), |(at, tries)| (Some(at), tries));
        if at.is_some_and(|at| at.elapsed() < GOES) || t.written.is_some_and(|at| at.elapsed() < STILL) || t.screen.modes().synchronized {
            return Ok(());
        }
        let own = self.layout.teller(id).and_then(|(teller, _)| claude::session(teller)).is_some_and(|own| own.left() && own.parked == shown.job);
        let key = if lists { prompt::way_back(&t.screen, own) } else { prompt::to_the_list(&t.screen) };
        let key = key.filter(|_| tries < TRIES).ok_or(wire::ELSEWHERE)?;
        self.backs.insert(id, (Instant::now(), tries + 1));
        self.pass_on(id, key);
        Ok(())
    }

    /// Whether what is meant for process `pid` can be typed in Terminal `id`
    /// now, or why not: `agent_there`, and the way there where Claude Code
    /// shows its list.
    fn reaches(&mut self, id: u32, pid: Pid) -> Result<(), String> {
        let there = self.agent_there(id, pid);
        if there.as_ref().is_err_and(|why| why == wire::TAKEN) && self.layout.listed(id) {
            self.goes_back(id)?;
        }
        there
    }

    /// Finds which conversation an agent in Terminal `id` shows, where it
    /// does not tell.
    fn find_untold(&mut self, id: u32) {
        self.find_antigravity(id);
        self.find_codex(id);
        self.keep_chat_title(id);
        self.came_back(id);
    }

    /// Keeps what a chat calls its conversation in its title: its agent's
    /// own program, in front of it in Terminal form, may set one that names
    /// only the project, as Pi does, and the row keeps the chat's (0.30).
    fn keep_chat_title(&mut self, id: u32) {
        let Some(t) = self.terminals.get(&id) else { return };
        if self.layout.program(id) != "moonship" {
            return;
        }
        let called = facts(id, t, &self.layout).title;
        if self.layout.chat_call(id, &called) {
            self.changed.insert(id);
        }
    }

    /// Finds the agent that was typed to a Terminal's shell. Not all report
    /// at once: Codex and Antigravity don't before their first message, and
    /// none does while it asks to sign in. It is followed all the same.
    fn find_typed(&mut self, id: u32) {
        let shell = SHELLS.contains(&self.layout.program(id));
        let Some(t) = self.terminals.get_mut(&id).filter(|t| shell && !t.ended && t.exit_status.is_none()) else { return };
        let (was, stopped) = (t.typed.agent, t.typed.stopped);
        let top = sys::process(t.pid);
        let shell = top.as_ref().and_then(|top| Shell::of(t.pid, top));
        // What Ctrl-Z stopped gave its shell the terminal, and stays.
        let job = if shell == Some(Shell::AtPrompt) { sys::stopped_job(t.pid) } else { None };
        let front = match (top, shell) {
            (_, Some(Shell::Runs(agent))) => agent,
            (Some(top), None) => top.foreground,
            _ => job.or_else(|| sys::given_since(t.pid)).unwrap_or(0),
        };
        let mut gone = false;
        if t.typed.front != front {
            // A chat gives the terminal to a form of its own, and lives. Where
            // its shell has it again, what came back is over.
            gone = t.typed.back && (shell.is_some() || sys::group_of(t.typed.front) != Some(t.pid));
            t.typed = Typed { front, back: matches!(shell, Some(Shell::Runs(_))), ..Typed::default() };
        }
        if front > 0 && t.typed.agent.is_none() && t.typed.looks < 10 {
            t.typed.looks += 1;
            t.typed.agent = Agent::in_front(front);
            t.typed.agent.into_iter().for_each(|agent| self.set_up.seen(agent));
        }
        t.typed.stopped = job.is_some() && t.typed.agent.is_some();
        if t.typed.agent != was || t.typed.stopped != stopped || gone {
            self.changed.insert(id);
        }
        if gone {
            self.program_gone(id);
        }
    }

    /// The program in front in the Terminal whose own is `top`.
    fn front_of(top: Pid) -> Option<Pid> {
        sys::process(top).map(|program| if program.foreground > 0 { program.foreground } else { top })
    }

    /// Whether a Codex runs in Terminal `id`, as its Status says.
    fn has_codex(&self, id: u32) -> bool {
        self.has(id, codex::APP)
    }

    /// Whether agent `app` runs in Terminal `id`, as its Status says.
    fn has(&self, id: u32, app: &str) -> bool {
        let reports = |t: &Terminal| t.exit_status.is_none() && t.screen.records().iter().any(|r| r.app.as_deref() == Some(app));
        !self.layout.gone(id) && self.terminals.get(&id).is_some_and(reports)
    }

    /// Whether the Codex in Terminal `id` shows a conversation that is not
    /// known yet, and may be in a moment: it is written down after the title
    /// has its name, and nothing need come from its program by then.
    fn awaits(&self, id: u32) -> bool {
        self.codexes.get(&id).is_some_and(codex::Shown::awaits) && self.layout.conversation(id).is_none()
    }

    /// Finds which conversation a Codex in Terminal `id` shows that does not
    /// tell how to resume it: none before its first message. One does not
    /// that was started with options of its own. And one takes back what it
    /// told, though it shows it still: until the end of a turn that began
    /// with other permissions than the one before, and for as long as it may
    /// write everywhere.
    fn find_codex(&mut self, id: u32) {
        let talks = self.layout.talks();
        // Also those that sleep: a name they have too is not this one's.
        let asleep = self.sleepers().filter(|(other, _)| *other != id).map(|(_, sleeper)| sleeper.session.clone());
        let others: Vec<String> = talks.iter().filter(|(other, _)| *other != id).map(|(_, session)| session.clone()).chain(asleep).collect();
        let top = self.terminals.get(&id).filter(|_| self.has_codex(id)).map(|t| (t.pid, t.screen.title().to_owned()));
        if let Some((top, title)) = &top {
            self.codexes.entry(id).or_default().titled(title);
            if self.held_shown(id, *top, &others) {
                return;
            }
        }
        // What is kept of one as if it had told is no word of its own.
        let told = || self.layout.resumes_by(id).filter(|(pid, told)| told.time > 0 && sys::process(*pid).is_some());
        let tells = told().any(|(_, told)| !told.argv.is_empty());
        let teller = told().map(|(pid, _)| pid).find(|&pid| codex::in_front(pid) == Some(pid));
        // One that woke was started with the conversation it slept in.
        let woke = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()).filter(|sleeper| !sleeper.sleeps()).map(|sleeper| (sleeper.session.clone(), sleeper.folder.clone()));
        let shows = top.and_then(|(top, _)| {
            let kept = self.codexes.entry(id).or_default();
            if !tells
                && kept.names_one()
                && kept.opened().is_none()
                && let Some(pid) = Self::front_of(top).and_then(codex::in_front)
            {
                kept.begins(pid);
            }
            if let Some((session, folder)) = woke
                && kept.names_one()
                && kept.opened().is_none()
                && let Some(pid) = Self::front_of(top).and_then(codex::in_front)
            {
                kept.opens(pid, session, folder);
            }
            // What its chat had it open, until it shows another.
            if let Some((pid, session, folder)) = kept.opened() {
                return Some(Untold { pid, session, folder });
            }
            // One that tells knows best.
            if tells {
                return None;
            }
            let pid = teller.or_else(|| Self::front_of(top).and_then(codex::in_front)).filter(|&pid| codex::shares(pid))?;
            kept.look(pid, &others).map(|(session, folder)| Untold { pid, session, folder })
        });
        let shows = shows.filter(|shown| self.hear_end(shown.pid));
        self.keep_codex(id, shows.as_ref());
        self.layout.show_untold(id, shows);
        self.layout_changed |= self.layout.talks() != talks;
    }

    /// Keeps how to resume the Codex in Terminal `id` as if it had told, where
    /// it would but for Moonship's own words ([`codex::start`]): by the
    /// conversation it was found to show, or none.
    fn keep_codex(&mut self, id: u32, shows: Option<&Untold>) {
        let shows = shows.filter(|shown| codex::start::untold(shown.pid)).map(|shown| (shown.pid, codex::resumed(&shown.session), shown.folder.clone()));
        let kept = self.layout.resumes_by(id).find(|(_, told)| told.time == 0 && codex::resumes(&told.argv)).map(|(pid, told)| (pid, told.argv.clone(), told.folder.clone()));
        if kept == shows {
            return;
        }
        // One that ended is kept for its grace, should the computer go down.
        if let Some((pid, ..)) = kept.filter(|(pid, ..)| sys::process(*pid).is_some()) {
            self.layout.forget_resumes(pid, |_| true);
        }
        if let Some((pid, argv, folder)) = shows
            && let (Some(process), Some(t)) = (sys::process(pid), self.terminals.get(&id))
        {
            self.layout.set_resume(id, pid, Resume { started: process.started, depth: depth_below(pid, t.pid), uid: sys::uid(), time: 0, argv, cwd: String::new(), folder });
        }
        self.memory_changed = true;
        self.restore_changed = true;
        self.changed.insert(id);
    }

    /// The Codex in process `pid` of Terminal `id` was had to open `session`
    /// from its chat ([`Request::Shows`]); or the Pi there goes on to that
    /// one, of which it tells once something was said in it.
    fn opened_there(&mut self, id: u32, pid: Pid, session: String, folder: String) -> Reply {
        if self.has(id, "pi") && self.layout.resume(id, pid).is_some() && sys::process(pid).is_some() && resume::uuid(&session) {
            let talks = self.layout.talks();
            self.layout.show_unsaid(id, Untold { pid, session, folder });
            self.layout_changed |= self.layout.talks() != talks;
            return Reply::Done;
        }
        let front = || self.terminals.get(&id).and_then(|t| Self::front_of(t.pid)).and_then(codex::in_front) == Some(pid);
        let its = self.has_codex(id) && sys::process(pid).is_some() && (self.layout.resume(id, pid).is_some() || self.layout.conversation(id).is_some_and(|shown| shown.pid == pid) || front());
        if !its || !resume::uuid(&session) {
            return Reply::Failed { reason: wire::ELSEWHERE.into() };
        }
        self.codexes.entry(id).or_default().opens(pid, session, folder);
        self.find_codex(id);
        Reply::Done
    }

    /// Finds which conversation the Antigravity in Terminal `id` shows, which
    /// it tells nobody, and keeps it as if it had told how to resume that
    /// one: another after `/clear`, none before the first message.
    fn find_antigravity(&mut self, id: u32) {
        let Some(t) = self.terminals.get(&id).filter(|t| t.exit_status.is_none()) else { return };
        if self.layout.gone(id) || !t.screen.records().iter().any(|r| r.app.as_deref() == Some(antigravity::APP)) {
            return;
        }
        let top = t.pid;
        let kept = self.layout.resumes_by(id).filter(|&(pid, told)| told.time == 0 && sys::process(pid).is_some()).find_map(|(pid, told)| Some((pid, antigravity::resumes(&told.argv)?)));
        let (known, pid) = match kept {
            Some((pid, known)) => (Some(known), pid),
            None => {
                let Some(pid) = Self::front_of(top).and_then(antigravity::in_front) else { return };
                // One that tells by itself knows best.
                if self.layout.resume(id, pid).is_some() {
                    return;
                }
                (None, pid)
            }
        };
        let talks = self.layout.talks();
        let (shows, server) = antigravity::shows(pid).unzip();
        if self.layout.call(id, self.antigravities.entry(id).or_default().by(shows.as_deref())) {
            self.changed.insert(id);
        }
        match shows {
            // It leaves: no chat any more, but what it showed is kept for its
            // grace, should the computer go down.
            None => self.layout.serves(pid, false),
            Some(shows) if known.as_ref() != Some(&shows) => {
                self.memory_changed = true;
                self.restore_changed = true;
                self.changed.insert(id);
                self.layout.forget_resumes(pid, |_| true);
                if let Some(process) = sys::process(pid)
                    && self.hear_end(pid)
                {
                    let (argv, folder) = (antigravity::resumed(&shows), sys::folder(pid).unwrap_or_default());
                    self.layout.set_resume(id, pid, Resume { started: process.started, depth: depth_below(pid, top), uid: sys::uid(), time: 0, argv, cwd: String::new(), folder });
                }
            }
            Some(_) => {}
        }
        // Its server may be heard a moment after. Once it was, the chat says
        // itself when it does not answer.
        if server.flatten().is_some() {
            self.layout.serves(pid, true);
        }
        self.layout_changed |= self.layout.talks() != talks;
    }

    /// The conversation an agent's program shows in Terminal `id`, for a
    /// follower that shows it as a chat: the agent, its session, folder and
    /// process, and the Terminal's Status. Failed once the Terminal, its conversation or
    /// its program is gone, or a chat holds it: the follower ends.
    fn talk(&mut self, id: u32) -> Reply {
        self.check_left(id);
        self.find_untold(id);
        if let Some(told) = self.sleeper_talk(id) {
            return told;
        }
        let Some(terminal) = self.terminals.get(&id).filter(|t| t.exit_status.is_none()) else {
            return Reply::Failed { reason: format!("no terminal {id}") };
        };
        if self.layout.chats().iter().any(|(chat, _)| *chat == id) {
            return Reply::Failed { reason: "This Terminal holds a chat.".into() };
        }
        let Some(Conversation { agent: whose, pid, session, folder }) = self.layout.conversation(id) else {
            return Reply::Failed { reason: "This Terminal tells of no conversation.".into() };
        };
        let agent = agent(id, terminal, &self.layout);
        let folder = folder.or_else(|| self.layout.folder(id).map(str::to_owned)).unwrap_or_default();
        let (mut status, mut kind, mut message) = agent.map(|a| (a.status, a.kind, a.message)).unwrap_or_default();
        // Its turn is over where it waits for a command it left running: a
        // message is written to it as to one at rest, and nothing is stopped.
        if status == "working" && claude::left_running(&message) {
            status = status_word(vt::Status::Done).into();
        }
        // Its list has no Status: what the conversation does behind it, its
        // own process writes down.
        if self.layout.listed(id) {
            let (does, asks) = claude::doing(pid);
            (status, kind, message) = (does.into(), wire::LISTED.into(), asks);
        }
        Reply::Talk { session, folder, pid, status, kind, message, reports: terminal.screen.records_version(), agent: whose.into(), keys: terminal.rest.typed, cut: self.list.rows.is_cut(id) }
    }

    /// Asks to hear when process `pid` ends; false if it has ended.
    fn hear_end(&self, pid: Pid) -> bool {
        self.kq.change(pid as usize, sys::EVFILT_PROC, sys::EV_ADD | sys::EV_ONESHOT, sys::NOTE_EXIT).is_ok()
    }

    /// Forgets how to resume process `pid` once its grace is over, unless
    /// that number now names a process that told since.
    fn resume_owner_gone(&mut self, pid: Pid) {
        let running = sys::process(pid).map(|process| process.started);
        for (id, owner, started) in self.layout.questions.sources() {
            if owner == pid && Some(started) != running && self.layout.questions.forget(id, owner, started) {
                self.questions_changed(id);
            }
        }
        let (chats, talks) = (self.layout.chats(), self.layout.talks());
        if running.is_none() {
            for id in self.layout.terminals() {
                if self.layout.shown_from_background(id) == Some(pid) {
                    self.left(id);
                    // It may go on in another process.
                    self.look_for(id, 0);
                }
            }
        }
        if self.layout.forget_resumes(pid, |r| Some(r.started) != running) {
            self.memory_changed = true;
            self.restore_changed = true;
            self.layout_changed |= self.layout.chats() != chats || self.layout.talks() != talks;
        }
    }

    /// Brings back the Terminals the restore file tells of, if they wait
    /// to be: each running `argv` in its folder, or in `cwd` if that is
    /// gone, with `env`. The file is taken first, before anything opens, so
    /// that what fails to come back is never tried again.
    fn bring_back(&mut self, argv: &[String], cwd: &str, env: Vec<String>) -> Reply {
        if self.kept.is_some() {
            return Reply::Restored { ids: Vec::new() };
        }
        let saved = self.restore_path.as_deref().and_then(restore::read);
        let bytes = self.restorable_bytes();
        // Taken first, so that none comes back twice. A disk that is full
        // keeps nobody from their tabs: they are kept once it has room.
        self.kept = Some(match self.restore_path.as_deref().map(|path| restore::write(path, &bytes)) {
            Some(Err(e)) if crate::sys::is_full(&e) => {
                self.taken = true;
                Vec::new()
            }
            Some(Err(e)) => return Reply::Failed { reason: format!("the Terminals to restore cannot be taken: {e}") },
            _ => bytes,
        });
        let Some(restore::Saved { owner, layout: mut saved, .. }) = saved else {
            self.projects.none_waits();
            self.leave_empty();
            return Reply::Restored { ids: Vec::new() };
        };
        projects::keep_names(&mut self.projects, &mut saved);
        let profiles = crate::profiles::read();
        let (mut opened, mut ids) = (BTreeMap::new(), Vec::new());
        let mut asleep: BTreeMap<u32, sleeper::Sleeper> = sleeper::all().into_iter().filter(|sleeper| sleeper.owner == owner).map(|sleeper| (sleeper.terminal, sleeper)).collect();
        // Keep the name of the lasting program, not the sh that waits for
        // Resume and then execs it.
        let lasting = argv.first().and_then(|shell| Path::new(shell).file_name()).map(|name| name.to_string_lossy().into_owned());
        for old in saved.terminals() {
            let workspace = saved.workspaces.get(&old).and_then(|workspace| self.row_now(workspace));
            // An agent that slept sleeps on: nothing is started.
            if let Some(sleeper) = asleep.remove(&old) {
                let id = self.lay_back(sleeper, lasting.as_deref(), (saved.profile(old), saved.extras(old)), workspace);
                if saved.unseen(old) {
                    self.layout.waits_on(id);
                }
                opened.insert(old, id);
                ids.push(id);
                continue;
            }
            // Older layouts have no workspace IDs. Parents are restored
            // first, so a Helper can inherit its opener's new association.
            let parent = saved.opener(old).and_then(|p| opened.get(&p));
            let workspace = workspace.or_else(|| parent.and_then(|p| self.layout.workspaces.get(p)).cloned());
            // What is without a project goes on in its own folder and in no
            // other: that may be on a drive that is away.
            let there = |folder: &&str| Path::new(folder).is_dir();
            let own = workspace.as_deref().and_then(|workspace| self.projects.temp_folder(workspace)).map(str::to_owned);
            let folder = saved.folder(old).filter(there).or_else(|| own.as_deref().filter(there));
            let away = own.is_some() && folder.is_none();
            let folder = folder.unwrap_or(cwd).to_owned();
            // What is resumed goes on as it was set up, in its profile's
            // home; the shell that follows it is none of the profile's.
            let through = crate::profiles::Through { profile: saved.profile(old), extras: saved.extras(old) };
            let profile = profiles.kept(through);
            let theirs: Vec<String> = profile.iter().flat_map(|profile| profile.environment_with(through.extras)).map(|(name, _)| name).collect();
            // A program that told how to resume it comes back resumed, the
            // nearest to the Terminal's own of those that can: what they told
            // is a command Moonship trusts, heard by this user, and the
            // folder the report named, if it named one, is there.
            let resumed = saved
                .resumes(old)
                .filter(|r| r.uid == sys::uid())
                .filter_map(|r| {
                    let place = match (r.cwd.as_str(), r.folder.as_str()) {
                        ("", found) if Path::new(found).is_dir() => found,
                        ("", _) if away => return None,
                        ("", _) => &folder,
                        (named, _) => Some(named).filter(|named| Path::new(named).is_dir())?,
                    };
                    let program = self.resumed(resume::trusted(&r.argv)?, argv, &env, &theirs)?;
                    Some(((r.depth, std::cmp::Reverse(r.time)), program, place.to_owned(), r.clone()))
                })
                .min_by(|a, b| a.0.cmp(&b.0))
                .map(|(_, program, place, told)| (program, place, Some(told)));
            // Its conversation waits for its folder where that is away, and a
            // shell has nothing to come back for.
            let waits = own.as_deref().filter(|_| resumed.is_none()).and_then(|own| waiting(&saved, old, own));
            if let Some((command, place, _)) = waits.as_ref().filter(|(command, ..)| command.first().is_some_and(|word| word != "moonship")) {
                if let Some(id) = self.lay_down(command.clone(), place.clone(), lasting.as_deref(), (through.profile, through.extras), workspace) {
                    opened.insert(old, id);
                    ids.push(id);
                }
                continue;
            }
            // A chat shows what was said there, and starts nothing by itself.
            let resumed = resumed.or_else(|| {
                let (command, place, told) = waits?;
                Some((self.resumed(command, argv, &env, &theirs)?, place, Some(told)))
            });
            if away && resumed.is_none() {
                continue;
            }
            let through = profile.filter(|_| resumed.is_some()).map(|_| through);
            // It comes back in its conversation and goes on with nothing by
            // itself: the lists tell that it was cut off in what it did.
            let cut = resumed.is_some() && matches!(saved.since_of(old), Some((Phase::Works, _)));
            let (program, folder, told) = resumed.unwrap_or_else(|| (argv.to_vec(), folder, None));
            if let Ok(id) = self.open_in(&program, &folder, &env, None, workspace.as_deref(), through) {
                if let Some(name) = &lasting {
                    self.layout.set_program(id, name.clone());
                }
                self.returned.extend(told.map(|told| (id, told)));
                if cut {
                    self.list.rows.cut_off(id);
                }
                opened.insert(old, id);
                ids.push(id);
            }
        }
        self.layout.restore(saved, &opened);
        self.list_restored(&opened);
        self.turns_brought_back(&opened);
        // One whose tab did not come back.
        asleep.values().for_each(sleeper::Sleeper::forget);
        self.projects.none_waits();
        self.leave_empty();
        self.keep_layout_now();
        Reply::Restored { ids }
    }

    /// The program of a Terminal that resumes `trusted`, a command ADR 0006
    /// knows, and is the shell `argv` once it ends. A chat opens again in
    /// this very Moonship; an agent is found by its bare name.
    fn resumed(&self, trusted: Vec<String>, argv: &[String], env: &[String], theirs: &[String]) -> Option<Vec<String>> {
        let mut command = vec![self.exe.to_str()?.to_owned()];
        match trusted.first().map(String::as_str) {
            Some("moonship") => command.extend(trusted.into_iter().skip(1)),
            _ => command.extend(["exec-agent".to_owned()].into_iter().chain(trusted)),
        }
        // A configured command may itself be an agent. The first word then
        // says nothing about the login shell.
        let shell = env.iter().find_map(|s| s.strip_prefix("SHELL=")).or_else(|| argv.first().map(String::as_str))?;
        resume::wrapped(shell, &self.launch_argv(argv, false).ok()?, command, theirs)
    }

    fn new(runtime: Runtime, listener: UnixListener, keeper: Peer, next_id: u32) -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let exe = if exe.is_absolute() { exe } else { std::env::current_dir()?.join(exe) };
        let mut core = Core {
            begin: Vec::new(),
            says: Vec::new(),
            runtime,
            exe,
            began: Instant::now(),
            kq: Kqueue::new()?,
            listener,
            keeper,
            sources: HashMap::new(),
            clients: HashMap::new(),
            terminals: BTreeMap::new(),
            windows: Vec::new(),
            refit: BTreeSet::new(),
            next_id,
            handoff: None,
            stopping: false,
            layout: Layout::default(),
            projects: crate::projects::Catalog::load(),
            keeper_current: true,
            keeper_link: link::VERSION,
            followers: HashMap::new(),
            listening: HashMap::new(),
            inboxes: HashMap::new(),
            layout_changed: false,
            profiles: (crate::profiles::stamp(), Instant::now()),
            changed: BTreeSet::new(),
            memory_changed: false,
            owner: (0, 0),
            restore_path: restore::path(),
            kept: Some(Vec::new()),
            taken: false,
            flusher: None,
            restore_changed: true,
            at_work: BTreeSet::new(),
            following: BTreeSet::new(),
            settling: false,
            looks: BTreeMap::new(),
            backs: BTreeMap::new(),
            codexes: BTreeMap::new(),
            antigravities: BTreeMap::new(),
            finds: Vec::new(),
            resuming: BTreeMap::new(),
            returned: BTreeMap::new(),
            held: BTreeMap::new(),
            instead: BTreeMap::new(),
            around: around::Told::default(),
            buffer: vec![0; 64 << 10].into_boxed_slice(),
            keeping: crate::awake::Keeping::start(),
            files: files::Files::default(),
            list: list::List::default(),
            updates: updates::Updates::default(),
            signing: signing::Signing::default(),
            set_up: setup::SetUp::default(),
            phones: alerts::Phones::new(),
            installs: BTreeMap::new(),
            runs: BTreeMap::new(),
            placing: BTreeMap::new(),
            firsts: BTreeMap::new(),
            gates: BTreeMap::new(),
            taller: BTreeMap::new(),
            opened: BTreeSet::new(),
            far_ends: far::FarEnds::default(),
            pages: pages::Pages::default(),
            turns: turn::Turns::default(),
        };
        let keeper = std::os::unix::process::parent_id();
        core.owner = (keeper, sys::process(keeper as Pid).map_or(0, |keeper| keeper.started));
        core.list = list::List::load(core.owner);
        core.updates = updates::Updates::load(core.owner);
        core.signing = signing::Signing::load(core.owner);
        core.phones.load(core.owner);
        // A file of this Keeper's is this Core's to keep; one of another's
        // waits to be restored.
        core.kept = match core.restore_path.as_deref().and_then(restore::read) {
            Some(saved) if saved.owner != core.owner => {
                core.projects.come_back(&saved.temps, &saved.layout.workspaces);
                None
            }
            Some(saved) => Some(restore::encode(saved.owner, &saved.layout, &saved.temps)),
            None => Some(Vec::new()),
        };
        // A Keeper that does not read for this long is not coming back.
        core.keeper.stream.set_write_timeout(Some(Duration::from_secs(1)))?;
        core.watch(core.listener.as_raw_fd(), Source::Listener)?;
        core.watch(core.keeper.stream.as_raw_fd(), Source::Keeper)?;
        if let Some(fd) = core.keeping.fd() {
            core.watch(fd, Source::Awake)?;
        }
        if let Some(fd) = core.projects.branches() {
            core.watch(fd, Source::Branches)?;
        }
        if let Some(fd) = core.phones.fd() {
            core.watch(fd, Source::Alerts)?;
        }
        Ok(core)
    }

    fn serve(mut self) -> io::Result<()> {
        let mut events = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 64];
        if let Some(restore) = &self.restore_path {
            crate::projects::clear_removed(restore);
        }
        crate::chat::sweep_daily(self.restore_path.clone());
        if let Some(runtime) = crate::chat::secrets::runtime() {
            let live: Vec<u32> = self.terminals.keys().copied().collect();
            crate::chat::secrets::begins(&runtime, &live);
        }
        crate::tasks::clock::start();
        // A limit renewed and a banked reset about to end, told by the Core
        // with the window closed too (0.31).
        crate::usage::alerts::start();
        crate::projects::watch::start();
        crate::road::start();
        self.clear_sleepers();
        crate::projects::repositories::start();
        self.files = files::Files::new(&self.exe);
        self.flusher = self.restore_path.clone().and_then(|path| restore::Flusher::start(path, sleeper::flusher()));
        self.begin_set_up();
        self.begin_looking();
        self.tell_mended();
        while !self.stopping {
            for id in std::mem::take(&mut self.following) {
                self.follow_folder(id);
            }
            self.stamp();
            self.tell_files();
            self.tend_list();
            self.tend_helpers();
            self.tend_updates();
            self.tend_set_up();
            self.tend_alerts();
            // Any agent at work keeps the computer awake, as the list shows
            // it, and so does what one left running as it ended its turn: one
            // that waits for the person or rests does not.
            self.keeping.works(self.layout.works() || self.terminals.iter().any(|(&id, t)| t.exit_status.is_none() && speaks(id, t, &self.layout).and_then(leaves).is_some()));
            // With "Always", a window or a phone that follows holds too.
            self.keeping.followed(!self.followers.is_empty());
            // No follower needs to hear of it.
            if std::mem::take(&mut self.memory_changed) && self.keeper_current {
                self.send_keeper(&ToKeeper::Layout { bytes: self.layout_held() });
            }
            if self.restore_changed {
                self.keep_restorable();
            }
            let inbox_timeout = self.deliver_inboxes();
            self.publish();
            self.tell_elsewhere();
            for id in std::mem::take(&mut self.refit) {
                self.fit_window(id);
            }
            let timeout = (!self.finds.is_empty() || !self.refit.is_empty())
                .then_some(Duration::ZERO)
                .or(inbox_timeout);
            let n = self.kq.wait(&mut events, timeout)?;
            for ev in &events[..n] {
                self.handle(ev)?;
            }
            if !self.finds.is_empty() {
                self.step_finds();
            }
        }
        self.stop();
        Ok(())
    }

    fn handle(&mut self, ev: &Kevent) -> io::Result<()> {
        let fd = ev.ident as RawFd;
        match (ev.filter, self.sources.get(&fd).copied()) {
            (sys::EVFILT_READ, Some(Source::Listener)) => self.accept()?,
            (sys::EVFILT_READ, Some(Source::Client)) => self.read_client(fd),
            (sys::EVFILT_READ, Some(Source::Keeper)) => self.read_keeper(),
            (sys::EVFILT_WRITE, Some(Source::Client)) => self.flush(fd),
            (sys::EVFILT_WRITE, Some(Source::Keeper)) => self.flush_keeper(),
            // The windows that follow are told.
            (sys::EVFILT_READ, Some(Source::Awake)) => self.layout_changed |= self.keeping.heard(),
            (sys::EVFILT_READ, Some(Source::Branches)) => self.projects.branches_read(&self.kq),
            (sys::EVFILT_READ, Some(Source::SetUp)) => self.set_up_done(),
            (sys::EVFILT_READ, Some(Source::UpdatesDue)) => self.updates_found(),
            (sys::EVFILT_READ, Some(Source::Alerts)) => self.phones.wakes(),
            (sys::EVFILT_VNODE, _) => self.projects.head_event(fd),
            // A program that told how to resume it ended; once the grace
            // is over, it is forgotten. Nobody joins it any more.
            (sys::EVFILT_PROC, _) => {
                let talks = self.layout.talks();
                self.layout.serves(ev.ident as Pid, false);
                self.layout_changed |= self.layout.talks() != talks;
                let _ = self.kq.after(ev.ident, GRACE);
            }
            (sys::EVFILT_TIMER, _) if ev.ident == SETTLE => self.settle(),
            (sys::EVFILT_TIMER, _) if ev.ident >= SERVED => self.look_served((ev.ident - SERVED) as u32),
            (sys::EVFILT_TIMER, _) if ev.ident >= turn::TIMER => self.turn_timer((ev.ident - turn::TIMER) as u32),
            (sys::EVFILT_TIMER, _) if ev.ident >= sleep::TIMER => self.sleep_timer((ev.ident - sleep::TIMER) as u32),
            (sys::EVFILT_TIMER, _) if ev.ident >= above::TIMER => self.taller_timer((ev.ident - above::TIMER) as u32),
            (sys::EVFILT_TIMER, _) if ev.ident >= gate::TIMER => self.gate_timer((ev.ident - gate::TIMER) as u32),
            (sys::EVFILT_TIMER, _) if ev.ident >= LOOK => self.find_shown((ev.ident - LOOK) as u32),
            // The list is tended as the turn ends.
            (sys::EVFILT_TIMER, _) if ev.ident == list::TIMER => self.list_timer(),
            (sys::EVFILT_TIMER, _) if ev.ident == updates::TIMER => self.update_timer(),
            (sys::EVFILT_TIMER, _) if ev.ident == updates::looks::TIMER => self.look_timer(),
            (sys::EVFILT_TIMER, _) if ev.ident == signing::TIMER => self.sign_in_timer(),
            (sys::EVFILT_TIMER, _) if ev.ident == pages::TIMER => self.window_timer(),
            (sys::EVFILT_TIMER, _) if ev.ident == KEEP => self.restore_changed = true,
            (sys::EVFILT_TIMER, _) if ev.ident == alerts::TIMER => self.phones.wakes(),
            (sys::EVFILT_TIMER, _) => self.resume_owner_gone(ev.ident as Pid),
            _ => {}
        }
        Ok(())
    }

    fn watch(&mut self, fd: RawFd, source: Source) -> io::Result<()> {
        self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        self.sources.insert(fd, source);
        Ok(())
    }

    fn accept(&mut self) -> io::Result<()> {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    let fd = stream.as_raw_fd();
                    self.watch(fd, Source::Client)?;
                    self.clients.insert(fd, Peer::new(stream));
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn read_client(&mut self, fd: RawFd) {
        let Some(client) = self.clients.get_mut(&fd) else { return };
        let open = client.receive(&mut self.buffer);
        self.serve_inbox(fd);
        if !open {
            self.drop_client(fd);
        }
    }

    /// Answers a client's requests one at a time, so that a Handoff hands
    /// over whatever requests follow it, unanswered.
    fn serve_inbox(&mut self, fd: RawFd) {
        loop {
            // A client waiting on a Handoff, on agents that are set up or on
            // an in-progress Find, a test of a phone's alerts or a Terminal
            // whose screen is a taller one is answered before anything it
            // asked after it.
            if self.handoff == Some(Some(fd)) || self.set_up.awaited_by(fd) || self.finds.iter().any(|find| find.client == fd) || self.phones.waits(fd) || self.above_holds(fd) {
                return;
            }
            let Some(client) = self.clients.get_mut(&fd) else { return };
            let request = match client.inbox.take_frame(wire::MAX_FRAME) {
                Ok(Some(message)) => Request::decode(&message),
                Ok(None) => return,
                Err(()) => return self.drop_client(fd),
            };
            // What only a person asks, by the table beside `who`: refused
            // to a program here, before any part sees it.
            if let Some(reason) = request.as_ref().and_then(|request| self.refused(fd, request)) {
                self.send(fd, &Reply::Failed { reason });
                continue;
            }
            let Some(request) = request else {
                self.began(fd);
                self.send(fd, &Reply::Failed { reason: "malformed request".into() });
                continue;
            };
            let Some(request) = self.until_its_own(fd, request) else { return };
            self.answer(fd, request);
        }
    }

    /// Answers `request` of client `fd` now, or once what it waits for is
    /// there.
    fn answer(&mut self, fd: RawFd, request: Request) {
        let reply = match request {
            Request::Handoff => self.begin_handoff(fd),
            Request::Wait { id } => self.wait(fd, id),
            Request::List(words) if words.first().is_some_and(|word| word == "alerts") => self.alerts_request(fd, &words),
            Request::Attach { id } => self.attach(fd, id),
            Request::Above { id, rows } => self.above(fd, id, rows),
            Request::Sidebar => self.follow(fd),
            Request::FarEnd { told } => self.far_end(fd, &told),
            Request::Setup(words) => self.set_up_asked(fd, words),
            Request::Network(words) => self.network(fd, &words),
            Request::Browser { words, payload } => self.browser(fd, &words, payload),
            Request::ToolCall { terminal, turn, call } => match self.tool_call(fd, terminal, &turn, call) {
                Ok(reply) => reply,
                Err(reason) => Some(Reply::Failed { reason }),
            },
            Request::Consult(call) => match self.consult(fd, call) {
                Ok(reply) => reply,
                Err(reason) => Some(Reply::Failed { reason }),
            },
            Request::LegacyConsult(call) => match self.consult(fd, call) {
                Ok(Some(Reply::Turns(mut turns))) => {
                    for turn in &mut turns { turn.for_previous_version(); }
                    Some(Reply::Turns(turns))
                }
                Ok(reply) => reply,
                Err(reason) => Some(Reply::Failed { reason }),
            },
            Request::Find { id, text, row, col, backwards, count } => {
                self.find(fd, id, count, |s| s.start_find(&text, (row, col as usize), backwards, count))
            }
            Request::CopyFind { id, from, text, backwards } => {
                self.find(fd, id, false, |s| s.start_copy_find(&text, (from.0, from.1 as usize), backwards))
            }
            Request::Write { id, bytes } => {
                self.typed(fd, id, &bytes);
                Some(self.respond(fd, Request::Write { id, bytes }))
            }
            request => Some(self.respond(fd, request)),
        };
        self.began(fd);
        if let Some(reply) = reply {
            self.send(fd, &reply);
        }
    }

    fn respond(&mut self, client: RawFd, request: Request) -> Reply {
        match request {
            Request::Open { argv, cwd, env } => {
                // An agent's install while its first still runs: that one,
                // in front, rather than two installs of it at once.
                if let Some(id) = crate::app::welcome::catalogue::installs(&argv).and_then(|agent| self.install_running(agent)) {
                    let _ = self.layout.focus(id);
                    self.keep_layout_now();
                    return Reply::Opened { id };
                }
                // A shell or a newly launched Agent can open Helpers even
                // before a first Status. A stale inherited id opens a Tab.
                let parent = env.iter().find_map(|pair| pair.strip_prefix("MOONSHIP_TERMINAL="))
                    .and_then(|id| id.parse().ok()).filter(|id| self.terminals.contains_key(id));
                // A tab an agent opens stands beside its own.
                let opener = if parent.is_none() { self.agent_asks(client) } else { None };
                let workspace = opener.and_then(|opener| self.workspace_beside(opener, &cwd));
                let reply = self.open_at(&argv, &cwd, &env, parent, workspace.as_deref(), false);
                // A tab of one's own, not what an agent opens.
                if let (Reply::Opened { id }, None, None) = (&reply, parent, opener) {
                    self.note_tab(*id, crate::projects::started::profile_of(&argv));
                }
                reply
            }
            Request::WorkspaceProgram { workspace, argv, cwd, env } => {
                if self.projects.folder(&workspace).as_deref() != Ok(cwd.as_str()) {
                    return Reply::Failed { reason: "This workspace changed. Select its folder again.".into() };
                }
                match self.open_in(&argv, &cwd, &env, None, Some(&workspace), None) {
                    Ok(id) => {
                        self.keep_layout_now();
                        self.note_tab(id, crate::projects::started::profile_of(&argv));
                        Reply::Opened { id }
                    }
                    Err(e) => Reply::Failed { reason: e.to_string() },
                }
            }
            Request::Helper { parent, argv, cwd, env, focus } => {
                let Some(t) = self.terminals.get(&parent) else {
                    return Reply::Failed { reason: format!("no terminal {parent}") };
                };
                let folder = (focus && !t.ended).then(|| sys::folder(t.pid)).flatten().unwrap_or(cwd);
                self.open_at(&argv, &folder, &env, Some(parent), None, focus)
            }
            Request::Read { id, history } => match self.terminals.get(&id) {
                Some(t) if history => Reply::Screen { rows: [t.screen.history(), t.screen.rows()].concat() },
                Some(t) => Reply::Screen { rows: t.screen.rows() },
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            // Words for an agent go in only while it has its Terminal in
            // front.
            Request::WriteFor { id, pid, bytes } => {
                if let Err(reason) = self.reaches(id, pid) {
                    return Reply::Failed { reason };
                }
                // With nothing to write it writes nothing, and answers
                // whether it would: a follower asks so before it judges the
                // screen of a message it has not typed yet.
                if bytes.is_empty() {
                    return Reply::Done;
                }
                self.respond(client, Request::Write { id, bytes })
            }
            Request::Gate { id, pid, shut } => self.gate(client, id, pid, shut),
            Request::Shows { id, pid, session, folder } => self.opened_there(id, pid, session, folder),
            Request::Write { id, bytes } if self.terminals.contains_key(&id) => {
                if self.layout.consultations.latest(id).is_some() && !self.who_asks(client).person() {
                    return Reply::Failed { reason: crate::consult::BY_COMMAND.into() };
                }
                self.type_in(client, id, bytes)
            }
            Request::Scrollback { id, top } => match self.terminals.get(&id) {
                Some(t) => {
                    let (start, end) = (t.screen.history_start(), t.screen.history_total());
                    let top = top.clamp(start, end);
                    Reply::Scrollback { top, start, end, bytes: t.screen.viewport(top) }
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::CopyMove { id, from, motion, count, text } => match self.terminals.get(&id) {
                Some(t) => {
                    let (row, col) = t.screen.copy_motion((from.0, from.1 as usize), motion, count, &text);
                    Reply::Moved { at: (row, col as u32), start: t.screen.copy_rows().0 }
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::CopyText { id, a, b, shape } => match self.terminals.get(&id) {
                Some(t) => {
                    let (a, b) = ((a.0, a.1 as usize), (b.0, b.1 as usize));
                    // Rows before those of the alternate screen are the
                    // history's, which a find shows over it.
                    let before = a.0.min(b.0) < t.screen.copy_rows().0;
                    Reply::Text { text: if before { t.screen.history_text(a, b, shape) } else { t.screen.copy_text(a, b, shape) } }
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Text { id } => match self.terminals.get(&id) {
                Some(t) => Reply::Text { text: t.screen.all_text() },
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Beside { id, side, argv, cwd, env, focus } => {
                let (Some(side), Some(t)) = (layout::side_from_code(side), self.terminals.get(&id)) else {
                    return Reply::Failed { reason: format!("no terminal {id}, or no such side") };
                };
                // Splits stay with the original Workspace even when the
                // shell has changed directory. If no record is available,
                // the Terminal still supplies its live folder while the
                // pid is valid. A moved saved folder remains an error.
                let workspace = self.layout.workspaces.get(&id).filter(|w| self.projects.contains(w)).cloned();
                let folder = match workspace.as_deref().map(|id| self.projects.folder(id)) {
                    Some(Ok(folder)) => folder,
                    Some(Err(reason)) => return Reply::Failed { reason },
                    None => t.asleep().map(|sleeper| sleeper.folder.clone()).or_else(|| (!t.ended).then(|| sys::folder(t.pid)).flatten()).unwrap_or(cwd),
                };
                match self.open_in(&argv, &folder, &env, None, workspace.as_deref(), None) {
                    Ok(new) => {
                        let placed = self.layout.join(new, id, side).and_then(|()| if focus { self.layout.focus(new) } else { Ok(()) });
                        self.keep_layout_now();
                        match placed {
                            Ok(()) => Reply::Opened { id: new },
                            Err(reason) => Reply::Failed { reason },
                        }
                    }
                    Err(e) => Reply::Failed { reason: e.to_string() },
                }
            }
            Request::Clear { id } => match self.terminals.get_mut(&id) {
                // The alternate screen's program keeps it as it drew it.
                Some(t) if t.screen.modes().alt_screen => Reply::Done,
                Some(t) => {
                    // A shell may be using the kernel's line discipline,
                    // where Ctrl-L would become part of the user's command.
                    // Only the Keeper can inspect the PTY before a redraw.
                    let redraw = (self.keeper_link >= 3 && !t.ended && t.exit_status.is_none()).then_some(t.pid);
                    t.screen.clear_history(true);
                    t.checkpointed = t.received;
                    let (upto, screen) = (t.received, checkpoint(&t.screen, t.last_checkpoint as usize));
                    let viewers: Vec<RawFd> = t.viewers.iter().filter(|fd| !t.stale.contains(fd)).copied().collect();
                    self.send_keeper_screen(id, screen, |screen| ToKeeper::Checkpoint { id, upto, screen });
                    // Viewers were sent rows the history no longer keeps:
                    // they start over.
                    for fd in viewers {
                        self.send_screen(fd, id);
                    }
                    // Shells without job control can leave another reader
                    // in their own foreground group.
                    if let Some(pid) = redraw && !foreground(pid).1 && sys::shell_alone(pid) {
                        self.send_keeper(&ToKeeper::Redraw { id });
                    }
                    self.keep_sleepers_screen(id);
                    Reply::Done
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Find { .. } | Request::CopyFind { .. } | Request::Above { .. } => unreachable!("handled before respond"),
            Request::Owner { pid } => {
                // Some agent shells strip MOONSHIP_TERMINAL. Walk the
                // kernel's process tree once, independent of the environment.
                match self.who(Some(pid)).terminal() {
                    Some(id) => Reply::Owner { id },
                    None => Reply::Failed { reason: "no live Terminal owns that process".into() },
                }
            }
            // Asked by a Bridge of this computer for the peer of its socket.
            Request::Who { pid } => Reply::Text { text: self.who(Some(pid)).word() },
            // Asked by this computer's App as it starts: one of a newer
            // version hands this Core off to its own file (`forward`).
            Request::CoreVersion => Reply::Text { text: env!("CARGO_PKG_VERSION").into() },
            // Heard by the bridge at this end, beside the Core: a recording
            // and a service are seconds of work the Core never waits on.
            Request::Voice { .. } => Reply::Failed { reason: "Talking is heard by another computer through its bridge.".into() },
            Request::Layout => Reply::Sidebar(Box::new(self.sidebar())),
            Request::Join { id, target, side } => {
                let side = layout::side_from_code(side).ok_or("no such side");
                self.change_layout(|layout| layout.join(id, target, side?))
            }
            Request::Divide { id, side, at } => {
                let side = layout::side_from_code(side).ok_or("no such side");
                self.change_layout(|layout| layout.divide(id, side?, at))
            }
            Request::Tab { id, at } => self.change_layout(|layout| layout.tab(id, (at > 0).then_some(at as usize))),
            Request::Move { id, at } => self.change_layout(|layout| layout.move_to(id, at as usize)),
            Request::Pin { id, pinned } => self.change_layout(|layout| layout.pin(id, pinned)),
            Request::Rename { id, name } => {
                let reply = self.change_layout(|layout| layout.rename(id, &name));
                if reply == Reply::Done {
                    self.changed.insert(id);
                }
                reply
            }
            Request::Balance { id } => self.change_layout(|layout| layout.balance(id)),
            Request::Focus { id } => {
                self.come_to(id);
                self.change_layout(|layout| layout.focus(id))
            }
            Request::Focused { id, focused } => match self.terminals.get(&id) {
                Some(t) => {
                    let told = (!t.ended).then(|| t.screen.modes().focus(focused)).flatten();
                    match told {
                        // In its turn among the keys.
                        Some(bytes) if self.gates.contains_key(&id) => self.type_in(client, id, bytes.to_vec()),
                        Some(bytes) => {
                            self.send_keeper(&ToKeeper::Input { id, bytes: bytes.to_vec() });
                            Reply::Done
                        }
                        None => Reply::Done,
                    }
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Close { id, .. } | Request::CloseWith { id, .. } if !self.terminals.contains_key(&id) => Reply::Failed { reason: format!("no terminal {id}") },
            Request::Close { .. } | Request::CloseWith { .. } if !self.keeper_current => Reply::Failed {
                reason: "the Keeper is an older version, which cannot close a Terminal: run moonship handoff first".into(),
            },
            Request::Close { id, .. } | Request::CloseWith { id, .. } => {
                // A Helper can open another or move to its own Tab while
                // the card asks. Keep both kinds out of the confirmation.
                let helpers = match request {
                    Request::CloseWith { helpers, .. } => {
                        let confirmed: BTreeSet<_> = helpers.into_iter().collect();
                        self.layout.helpers_of(id).into_iter().filter(|id| confirmed.contains(id)).collect()
                    }
                    Request::Close { helpers: true, .. } => self.layout.helpers_of(id),
                    _ => Vec::new(),
                };
                for id in helpers.into_iter().chain([id]) {
                    self.close(id);
                }
                self.keep_layout_now();
                Reply::Done
            }
            Request::Restore { argv, cwd, env } => self.bring_back(&argv, &cwd, env),
            Request::AsChat { id } => self.as_chat(id),
            Request::Talk { id } => self.helper_talk(id, client).unwrap_or_else(|| self.talk(id)),
            // Heard as if the Terminal's program had written it there.
            Request::Report { id, body } => {
                if body.len() <= vt::RESUME_MAX {
                    self.heard_resume(id, &body);
                }
                Reply::Done
            }
            Request::Foreground { id } => match self.terminals.get(&id) {
                None => Reply::Failed { reason: format!("no terminal {id}") },
                Some(t) if t.exit_status.is_some() => Reply::Foreground { name: String::new(), busy: false },
                Some(t) => {
                    let (mut name, busy) = foreground(t.pid);
                    // A chat's own program is Moonship's: what works is its
                    // agent.
                    if name == "moonship" && self.layout.chats().iter().any(|&(chat, _)| chat == id) {
                        let agent = agent(id, t, &self.layout).map(|agent| crate::conversations::title(&agent.app));
                        agent.filter(|title| !title.is_empty()).unwrap_or("An agent").clone_into(&mut name);
                    }
                    Reply::Foreground { name, busy }
                }
            },
            Request::Programs => Reply::Text {
                text: crate::directory::programs().into_iter().take(1024).map(|(name, state)| format!("{name}\t{state}\n")).collect(),
            },
            // What runs a profile's agent, for who asks its own program of
            // its plan on this computer: never over a Bridge.
            Request::Runs { profile } => match crate::profiles::runs(&profile) {
                Ok(text) => Reply::Text { text },
                Err(reason) => Reply::Failed { reason },
            },
            // An agent's program is asked for seconds, which this loop has
            // not: who asks does that itself, a Bridge at its end here.
            Request::Usage { .. } => Reply::Failed { reason: "Ask what a plan has left with `moonship usage`.".into() },
            // A version is asked of the agent's program and the network:
            // the same.
            Request::Held { id, pid, mark } => self.held_told(client, id, pid, mark),
            Request::Around { id, words } => self.around(client, id, &words),
            Request::Versions { .. } => Reply::Failed { reason: "Ask for the versions of the agents with `moonship agents versions`.".into() },
            Request::Profiles { words } => {
                let told = self.signs_in(&words).unwrap_or_else(|| crate::profiles::asked(&words));
                self.look_at_profiles();
                // What a project always starts with is told in its row.
                if words.first().is_some_and(|word| word == "always") && words.len() > 2 {
                    self.projects.changed();
                }
                match told {
                    Ok(text) => Reply::Text { text },
                    Err(reason) => Reply::Failed { reason },
                }
            }
            Request::AgentTab(tab) => match self.agent_tab(tab) {
                Ok(id) => Reply::Opened { id },
                Err(reason) => Reply::Failed { reason },
            },
            Request::ToolFolder { terminal, turn } => match self.tool_folder(client, terminal, &turn) {
                Ok(text) => Reply::Text { text },
                Err(reason) => Reply::Failed { reason: reason.into() },
            },
            Request::ToolContext { .. } | Request::Capabilities => {
                let owner = self.who_asks(client).terminal()
                    .filter(|&id| match &request {
                        Request::ToolContext { turn } => self.layout.consultations.matches_turn(id, turn),
                        _ => true,
                    });
                Reply::Capabilities(crate::capabilities::Context::for_caller(owner, &self.layout.consultations))
            }
            Request::QuestionEvent { id, event } => {
                let Some((pid, started)) = sys::peer_pid(client)
                    .and_then(|peer| self.terminals.get(&id).and_then(|t| event.source(peer as Pid, t.pid)))
                    .filter(|(pid, _)| {
                        // A chat that follows the conversation there is
                        // nobody's: it speaks for the Terminal it shows.
                        let who = self.who(u32::try_from(*pid).ok());
                        // What Codex runs for a conversation runs below its
                        // server, which is no one Terminal's.
                        who.terminal() == Some(id) || who.person() && event.of_a_chat() || event.of_a_command() && self.who_asks(client).terminal() == Some(id)
                    })
                    .filter(|(pid, _)| self.live(id) && self.hear_end(*pid))
                else { return Reply::Failed { reason: "question source does not own this Terminal".into() } };
                let before = self.layout.questions.count(id);
                let changed = match self.layout.questions.apply(id, pid, started, event) {
                    Ok(changed) => changed,
                    Err(reason) => return Reply::Failed { reason },
                };
                if changed {
                    let after = self.layout.questions.count(id);
                    if after > before {
                        let reported = before == 0 && self.terminals.get(&id).and_then(|t| speaking(t.screen.records()))
                            .is_some_and(|r| r.status == vt::Status::Blocked && r.kind == Some(vt::Kind::Question));
                        self.layout.new_questions(id, reported);
                    }
                    self.questions_changed(id);
                }
                Reply::Done
            }
            Request::DismissQuestions { id, revision } => {
                if revision == 0 || revision != self.layout.questions.revision(id) {
                    return Reply::Failed { reason: "these questions have changed".into() };
                }
                let who = self.who_asks(client);
                if !who.person() && who.terminal() != Some(id) {
                    return Reply::Failed { reason: "this reminder belongs to another Terminal".into() };
                }
                self.layout.questions.dismiss(id);
                self.questions_changed(id);
                Reply::Done
            }
            Request::Activity | Request::Directory => {
                let owner = self.who_asks(client).terminal();
                let mut live: Vec<_> = self.terminals.iter().filter(|(id, _)| !self.aside(**id)).filter_map(|(&id, t)| {
                    if let Some(sleeper) = t.asleep() {
                        return Some(crate::directory::Live { terminal: id, app: sleeper.agent.word().into(), status: "asleep".into(), inferred: false, accepting: false, parent: 0, kind: String::new(), questions: 0 });
                    }
                    if t.ended || t.exit_status.is_some() || self.layout.gone(id) {
                        return None;
                    }
                    let a = agent(id, t, &self.layout)?;
                    let parent = self.layout.consultations.latest(id).map_or(0, |turn| turn.question.parent);
                    let accepting = parent != 0 && owner.is_none_or(|o| o == parent) && self.live(parent);
                    Some(crate::directory::Live { terminal: id, app: a.app, status: a.status, inferred: a.inferred, accepting, parent, kind: a.kind, questions: self.layout.questions.count(id) })
                }).collect();
                live.sort_unstable_by_key(|e| e.terminal);
                if matches!(request, Request::Activity) { Reply::Activity(live) } else { Reply::Directory(live) }
            }
            Request::Status => {
                let mut ids: Vec<u32> = self.terminals.keys().copied().filter(|&id| !self.aside(id)).collect();
                ids.sort_unstable();
                let agents = ids
                    .into_iter()
                    .filter_map(|id| {
                        let t = &self.terminals[&id];
                        if let Some(sleeper) = t.asleep() {
                            return Some(wire::Agent { id, status: "asleep".into(), kind: String::new(), app: sleeper.agent.word().into(), message: sleeper.says(), inferred: false });
                        }
                        let told = agent(id, t, &self.layout);
                        // Ctrl-Z stopped it: told as its row tells it (0.30).
                        if !t.typed.stopped || t.exit_status.is_some() {
                            return told;
                        }
                        let typed = t.typed.agent.map(|typed| typed.word().to_owned());
                        let app = told.map(|told| told.app).filter(|app| !app.is_empty()).or(typed).unwrap_or_default();
                        Some(wire::Agent { id, status: "idle".into(), kind: String::new(), app, message: STOPPED_JOB.into(), inferred: false })
                    })
                    .collect();
                Reply::Agents { agents }
            }
            Request::Watch { id } => match self.terminals.get_mut(&id) {
                Some(t) if t.ended && t.asleep().is_none() => Reply::Done,
                Some(t) => {
                    t.watchers.push(client);
                    let _ = sys::socket_buffers(client);
                    Reply::Watching
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Write { id, .. } => Reply::Failed { reason: format!("no terminal {id}") },
            Request::Present { id, size, intent } => {
                if !self.terminals.contains_key(&id) {
                    return Reply::Failed { reason: format!("no terminal {id}") };
                }
                let index = self.windows.iter().position(|w| w.client == client);
                let mut window = index.map(|i| self.windows.remove(i))
                    .unwrap_or_else(|| handoff::Window { client, panes: BTreeMap::new() });
                let followed = window.panes.get(&id).is_some_and(|pane| pane.passive);
                if let Some(size) = size {
                    let passive = match intent {
                        wire::Presentation::Claim => false,
                        wire::Presentation::Offer => followed,
                        wire::Presentation::Follow => true,
                    };
                    window.panes.insert(id, handoff::Presentation { size, passive });
                } else {
                    window.panes.remove(&id);
                }
                // A layout change updates each offer in place. Only input
                // brings a window to the front. New connections join last
                // in priority until the person there interacts.
                let at = match intent {
                    wire::Presentation::Claim => self.windows.len(),
                    wire::Presentation::Offer | wire::Presentation::Follow => index.unwrap_or(0),
                };
                // A single tap can activate a window with multiple
                // splits. Switch all visible grids together, even if the
                // viewer only sent a claim for the split receiving input.
                let mut siblings = Vec::new();
                if intent == wire::Presentation::Claim {
                    for (&pane, registration) in &mut window.panes {
                        if pane != id && (registration.passive || index != Some(at)) {
                            registration.passive = false;
                            siblings.push(pane);
                        }
                    }
                }
                // No longer visible. Showing this window again is a
                // fresh offer, not a renewal of its last input priority.
                if !window.panes.is_empty() {
                    self.windows.insert(at, window);
                }
                if intent == wire::Presentation::Claim || (intent == wire::Presentation::Offer && !followed) {
                    self.fit_window(id);
                    for sibling in siblings {
                        self.fit_window(sibling);
                    }
                }
                Reply::Done
            }
            Request::Resize { id, cols, rows, cell, colors } => self.resize(id, cols, rows, cell, colors),
            Request::Shutdown => {
                self.stopping = true;
                Reply::Done
            }
            Request::Record(_) => Reply::Failed { reason: "commits are served by the host".into() },
            Request::Document(_) => Reply::Failed { reason: "project files are served by the host".into() },
            Request::Projects(call) => self.project_request(client, call),
            Request::Workspace(_) => Reply::Failed { reason: "workspaces are served by the host".into() },
            Request::Review(_) => Reply::Failed { reason: "review is served by the host".into() },
            Request::Models { .. } => Reply::Failed { reason: "model lists are served by the host".into() },
            Request::DevelopmentServers | Request::Preview { .. } | Request::Chat { .. } =>
                Reply::Failed { reason: "previews require an active Bridge".into() },
            Request::List(words) => self.list_request(client, &words),
            Request::Updates(words) => self.updates_request(client, &words),
            Request::Hear(_) | Request::HearSound(_) => Reply::Failed { reason: "hearing is served by the host".into() },
            Request::Devices { .. } => Reply::Failed { reason: "devices are served by the host".into() },
            Request::Handoff | Request::Wait { .. } | Request::Attach { .. } | Request::Sidebar | Request::FarEnd { .. } | Request::Setup(_) | Request::Network(_) | Request::Browser { .. } | Request::ToolCall { .. } | Request::Consult(_) | Request::LegacyConsult(_) => {
                unreachable!("answered by serve_inbox")
            }
        }
    }

    /// Answers at once if the program has exited; otherwise answers when it
    /// does, and `None` now.
    fn wait(&mut self, client: RawFd, id: u32) -> Option<Reply> {
        match self.terminals.get_mut(&id) {
            Some(t) if let Some(status) = t.exit_status.filter(|_| t.asleep().is_none()) => Some(Reply::Exited { status }),
            Some(t) => {
                t.waiters.push(client);
                None
            }
            None => Some(Reply::Failed { reason: format!("no terminal {id}") }),
        }
    }

    fn send(&mut self, fd: RawFd, reply: &Reply) {
        if let Some(client) = self.clients.get_mut(&fd) {
            client.outbox.push(&reply.encode());
            self.flush(fd);
        }
    }

    /// Writes what a client is owed, as far as its socket takes it now.
    fn flush(&mut self, fd: RawFd) {
        let Some(client) = self.clients.get_mut(&fd) else { return };
        match client.send() {
            Ok(left) => {
                if left {
                    let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                }
                if client.outbox.is_empty() {
                    client.screens = 0;
                    client.owed = None;
                } else {
                    client.owed.get_or_insert_with(Instant::now);
                    if client.slow() {
                        client.waits();
                    }
                }
                if client.outbox.len() < RESUME_BELOW {
                    self.resume_drained();
                }
                // A slow one gets its next screen once this piece is read, as
                // the screen is then.
                if !left {
                    self.catch_up(fd);
                }
            }
            Err(_) => self.drop_client(fd),
        }
    }

    fn fit_window(&mut self, id: u32) {
        if self.fits_later(id) {
            return;
        }
        let Some(t) = self.terminals.get(&id) else {
            return;
        };
        // A passive viewer can register before, during or after the last
        // active viewer disconnects. None of those orderings grants input.
        let Some(size) = self.windows.iter().rev()
            .find_map(|w| w.panes.get(&id).filter(|p| !p.passive).map(|p| p.size))
        else {
            return;
        };
        if (t.cols, t.rows) == (size.cols, size.rows)
            && t.screen.cell_pixels() == Some(size.cell)
            && t.screen.colors() == Some(size.colors)
        {
            return;
        }
        self.resize(id, size.cols, size.rows, Some(size.cell), Some(size.colors));
    }

    fn resize(
        &mut self,
        id: u32,
        cols: u16,
        rows: u16,
        cell: Option<(u16, u16)>,
        colors: Option<vt::Colors>,
    ) -> Reply {
        let Some(t) = self.terminals.get_mut(&id) else {
            return Reply::Failed {
                reason: format!("no terminal {id}"),
            };
        };
        // A window tells the size of its cells, and its colors,
        // which programs may ask; the command line keeps those
        // known.
        if cell.is_some() {
            t.screen.set_cell_pixels(cell);
        }
        if colors.is_some() {
            t.screen.set_colors(colors);
        }
        if matches!(self.layout.program(id), "zsh" | "bash") && t.asleep().is_none() {
            line_editor::Repaint::resize(&mut t.repaint, &mut t.screen, cols, rows);
        } else {
            t.repaint = None;
            t.screen.resize(cols, rows);
        }
        (t.cols, t.rows) = t.screen.size();
        t.checkpointed = t.received;
        let (cols, rows, upto, screen) = (
            t.cols,
            t.rows,
            t.received,
            checkpoint(&t.screen, t.last_checkpoint as usize),
        );
        let viewers: Vec<RawFd> = t
            .viewers
            .iter()
            .filter(|fd| !t.stale.contains(fd))
            .copied()
            .collect();
        // A Keeper of before the size of cells reads no more.
        let cell = t.screen.cell_pixels().filter(|_| self.keeper_link >= 2);
        self.send_keeper_screen(id, screen, |screen| ToKeeper::Resize {
            id,
            cols,
            rows,
            upto,
            screen,
            cell,
        });
        // A resize brings rows back from the history viewers
        // are never sent: they start over.
        for fd in viewers {
            self.send_screen(fd, id);
        }
        Reply::Done
    }

    fn drop_client(&mut self, fd: RawFd) {
        let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_DELETE, 0);
        self.sources.remove(&fd);
        self.clients.remove(&fd);
        self.followers.remove(&fd);
        self.listening.retain(|_, client| *client != fd);
        self.inboxes.remove(&fd);
        self.projects.client_gone(fd);
        self.placing.remove(&fd);
        self.firsts.remove(&fd);
        self.turns.client_gone(fd);
        self.set_up.client_gone(fd);
        self.window_gone(fd);
        self.gate_left(fd);
        self.above_left(fd);
        self.finds.retain(|find| find.client != fd);
        self.phones.drop_client(fd);
        if self.handoff == Some(Some(fd)) {
            self.handoff = Some(None); // never answer whoever gets this number next
        }
        if let Some(index) = self.windows.iter().position(|w| w.client == fd) {
            let removed = self.windows.remove(index);
            self.refit.extend(removed.panes.into_iter().filter_map(|(id, pane)| (!pane.passive).then_some(id)));
        }
        for t in self.terminals.values_mut() {
            t.watchers.retain(|&w| w != fd);
            t.waiters.retain(|&w| w != fd);
            t.viewers.retain(|&w| w != fd);
            t.stale.retain(|&w| w != fd);
        }
        self.resume_drained();
    }

    /// Starts telling a client what the Sidebar shows: everything, once it
    /// is owed nothing else, then what changes.
    fn follow(&mut self, client: RawFd) -> Option<Reply> {
        #[cfg(target_os = "linux")]
        sys::follower_buffer(client);
        let due = self.terminals.keys().copied().collect();
        self.followers.insert(client, Follower { sidebar_due: true, due, ..Follower::default() });
        None
    }

    /// Who lists this computer's agents is told again once the file of
    /// profiles is another: a person may write it by hand.
    fn look_at_profiles(&mut self) {
        let stamp = crate::profiles::stamp();
        if stamp != self.profiles.0 {
            self.projects.changed();
            self.set_up.look();
        }
        self.profiles = (stamp, Instant::now());
    }

    /// Tells every follower owed nothing what changed since it was last
    /// told, as it is now: one that falls behind hears the latest once it
    /// has caught up, never every change it missed.
    fn publish(&mut self) {
        if self.profiles.1.elapsed() >= Duration::from_secs(1) {
            self.look_at_profiles();
        }
        self.projects.follow_branches(&self.kq, &self.layout.workspaces, !self.followers.is_empty());
        let layout_changed = std::mem::take(&mut self.layout_changed) | self.projects.take_changed();
        let changed = std::mem::take(&mut self.changed);
        let fds: Vec<RawFd> = self.followers.keys().copied().collect();
        let ready: BTreeSet<RawFd> = fds.iter().copied().filter(|fd| self.clients.get(fd).is_some_and(|c| c.outbox.is_empty())).collect();
        let told = self.told_of(&changed, &ready);
        // All are told the same.
        let wanted = self.followers.values().any(|follower| layout_changed || follower.sidebar_due);
        // As it is told, and with its clock at rest: that the clock goes
        // on is no news.
        let sidebar = wanted.then(|| {
            let sidebar = Box::new(self.sidebar());
            let mut rests = sidebar.clone();
            rests.clock = 0;
            (Reply::Sidebar(rests).encode(), Reply::Sidebar(sidebar).encode())
        });
        for fd in fds {
            let Some(follower) = self.followers.get_mut(&fd) else { continue };
            follower.sidebar_due |= layout_changed;
            follower.due.extend(&changed);
            if !ready.contains(&fd) {
                continue;
            }
            let mut frames = Vec::new();
            if std::mem::take(&mut follower.sidebar_due)
                && let Some((resting, frame)) = &sidebar
                && follower.sidebar.as_ref() != Some(resting)
            {
                frames.extend_from_slice(frame);
                follower.sidebar = Some(resting.clone());
            }
            for id in std::mem::take(&mut follower.due) {
                let Some(frame) = told.get(&id) else {
                    follower.facts.remove(&id);
                    continue;
                };
                if follower.facts.get(&id) != Some(frame) {
                    frames.extend_from_slice(frame);
                    follower.facts.insert(id, frame.clone());
                }
            }
            if let Some(client) = self.clients.get_mut(&fd).filter(|_| !frames.is_empty()) {
                client.outbox.push(&frames);
                self.flush(fd);
            }
        }
    }

    /// What the followers that are `ready` for it are told of each Terminal
    /// that `changed` or that they are still owed, worked out once for all.
    fn told_of(&mut self, changed: &BTreeSet<u32>, ready: &BTreeSet<RawFd>) -> BTreeMap<u32, Vec<u8>> {
        if ready.is_empty() {
            return BTreeMap::new();
        }
        let due: BTreeSet<u32> = self.followers.iter().filter(|(fd, _)| ready.contains(fd)).flat_map(|(_, follower)| &follower.due).chain(changed).copied().collect();
        let told = |core: &mut Core, id: u32| {
            if core.aside(id) {
                return None;
            }
            let stands = core.stands(id);
            let mut facts = facts(id, core.terminals.get(&id)?, &core.layout);
            match stands {
                sleep::Stands::Never => {}
                sleep::Stands::Not(why) => (facts.sleep, facts.sleep_says) = (crate::asleep::NOT_NOW, why.into()),
                sleep::Stands::Can(_) => facts.sleep = crate::asleep::CAN,
            }
            Some((id, Reply::Facts(facts).encode()))
        };
        due.into_iter().filter_map(|id| told(self, id)).collect()
    }

    /// Starts showing a Terminal to a viewer: its screen now, then its
    /// output as it comes.
    fn attach(&mut self, client: RawFd, id: u32) -> Option<Reply> {
        let Some(t) = self.terminals.get_mut(&id) else {
            return Some(Reply::Failed { reason: format!("no terminal {id}") });
        };
        // Its output streams on this connection from now on.
        let _ = sys::viewer_buffers(client);
        // One whose agent sleeps goes on once that wakes.
        let ended = t.ended && t.asleep().is_none();
        if !ended {
            t.viewers.push(client);
        }
        self.send_screen(client, id);
        ended.then_some(Reply::Done)
    }

    /// Sends a viewer the Terminal's screen as it is now, but for its
    /// history: a fresh start, then the screen in pieces that each fit a
    /// frame.
    fn send_screen(&mut self, client: RawFd, id: u32) {
        let Some(t) = self.terminals.get(&id) else { return };
        let (cols, rows, screen, first) = (t.cols, t.rows, t.screen.snapshot_without_history(), t.screen.history_total());
        let Some(peer) = self.clients.get_mut(&client) else { return };
        let before = peer.outbox.len();
        // Room for it all at once: a screen with images is tens of
        // megabytes, which a queue growing as it is filled would hold twice.
        peer.outbox.reserve(screen.len() + screen.len().div_ceil(SCREEN_PIECE) * 9 + 64);
        peer.outbox.push(&Reply::Attached { cols, rows, len: screen.len() as u64 }.encode());
        peer.outbox.push(&Reply::Numbered { first }.encode());
        for piece in screen.chunks(SCREEN_PIECE) {
            peer.outbox.push_output(piece);
        }
        peer.screen = peer.outbox.len() - before;
        peer.screens += peer.screen;
        self.flush(client);
    }

    /// A client has been sent everything it was owed: every screen it fell
    /// behind on starts over.
    fn catch_up(&mut self, fd: RawFd) {
        let behind: Vec<u32> = self.terminals.iter().filter(|(id, t)| t.stale.contains(&fd) && !self.taller.contains_key(id)).map(|(&id, _)| id).collect();
        for id in behind {
            if let Some(t) = self.terminals.get_mut(&id) {
                t.stale.retain(|&w| w != fd);
            }
            self.send_screen(fd, id);
        }
    }

    fn owed(&self, fd: RawFd) -> usize {
        self.clients.get(&fd).map_or(0, |c| c.outbox.len())
    }

    /// Resumes every paused Terminal whose watchers have caught up.
    fn resume_drained(&mut self) {
        let ready: Vec<u32> = self
            .terminals
            .iter()
            .filter(|(_, t)| t.paused && t.watchers.iter().all(|&w| self.owed(w) < RESUME_BELOW))
            .map(|(&id, _)| id)
            .collect();
        for id in ready {
            if let Some(t) = self.terminals.get_mut(&id) {
                t.paused = false;
            }
            self.send_keeper(&ToKeeper::Resume { id });
        }
    }

    fn send_keeper(&mut self, message: &ToKeeper) {
        self.keeper.outbox.push(&message.encode());
        self.flush_keeper();
    }

    /// Sends a screen of Terminal `id` with the message `complete` makes of
    /// it: one larger than a piece goes in pieces before that message, all
    /// but its last, to a Keeper that takes pieces.
    fn send_keeper_screen(&mut self, id: u32, mut screen: Vec<u8>, complete: impl FnOnce(Vec<u8>) -> ToKeeper) {
        if self.keeper_link >= 1 && screen.len() > link::PIECE {
            let last = (screen.len() - 1) / link::PIECE * link::PIECE;
            // Room for it all at once, and each piece queued as it is.
            self.keeper.outbox.reserve(screen.len() + screen.len().div_ceil(link::PIECE) * 13 + 64);
            for piece in screen[..last].chunks(link::PIECE) {
                link::queue_piece(&mut self.keeper.outbox, id, piece);
            }
            screen.drain(..last);
        }
        self.send_keeper(&complete(screen));
    }

    fn flush_keeper(&mut self) {
        match self.keeper.send() {
            Ok(true) => {
                let fd = self.keeper.stream.as_raw_fd() as usize;
                let _ = self.kq.change(fd, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
            }
            Ok(false) => {}
            // Without its Keeper a Core has nothing left to serve.
            Err(_) => self.stopping = true,
        }
    }

    fn read_keeper(&mut self) {
        if !self.keeper.receive(&mut self.buffer) {
            self.stopping = true; // the Keeper is gone, and every Terminal with it
        }
        // Take the inbox aside so Output frames are fed straight from it
        // without copying their bytes, putting it back before any other
        // message (which may hand off and serialize what remains).
        let mut inbox = std::mem::take(&mut self.keeper.inbox);
        loop {
            match inbox.peek_frame(link::MAX_FRAME) {
                Ok(Some(message)) => {
                    let len = message.len();
                    if let Some((id, bytes)) = ToCore::output(message) {
                        self.output(id, bytes);
                        inbox.consume_frame(len);
                    } else {
                        let decoded = ToCore::decode(message);
                        inbox.consume_frame(len);
                        self.keeper.inbox = inbox;
                        match decoded {
                            Some(message) => self.heard(message),
                            None => eprintln!("moonship core: ignored a malformed message from the Keeper"),
                        }
                        inbox = std::mem::take(&mut self.keeper.inbox);
                    }
                }
                Ok(None) => {
                    self.keeper.inbox = inbox;
                    return;
                }
                Err(()) => {
                    self.keeper.inbox = inbox;
                    eprintln!("moonship core: the Keeper sent an oversized frame");
                    self.stopping = true;
                    return;
                }
            }
        }
    }

    fn heard(&mut self, message: ToCore) {
        match message {
            ToCore::Output { id, bytes } => self.output(id, &bytes),
            ToCore::Ended { id } if self.sleeper_ended(id, None) => {}
            ToCore::Ended { id } => self.output_ended(id),
            ToCore::Exited { id, status } => {
                if self.sleeper_ended(id, Some(status)) {
                    return;
                }
                let Some(t) = self.terminals.get_mut(&id) else { return };
                t.exit_status = Some(status);
                t.screen.program_exited();
                let waiters = std::mem::take(&mut t.waiters);
                self.helper_over(id);
                self.memory_changed = true;
                for fd in waiters {
                    self.send(fd, &Reply::Exited { status });
                }
                if self.layout.guess_over(id) {
                    self.keep_layout();
                }
                self.judge(id);
            }
            ToCore::Opened { id, pid } => {
                if let Some(t) = self.terminals.get_mut(&id) {
                    t.pid = pid;
                }
            }
            ToCore::OpenFailed { id, reason } => {
                if self.did_not_open(id, &reason) {
                    return;
                }
                if let Some(t) = self.terminals.get_mut(&id) {
                    t.screen.feed(format!("moonship: {reason}\r\n").as_bytes());
                }
                self.output_ended(id);
            }
            ToCore::HandedOff => self.follow_keeper(),
            ToCore::HandoffFailed { reason } => self.handoff_failed(reason),
            ToCore::Hello { .. } | ToCore::Piece { .. } | ToCore::Held(_) => {} // only ever the first messages
        }
    }

    fn output(&mut self, id: u32, bytes: &[u8]) {
        if !self.writes(id) {
            return;
        }
        if !self.settling {
            self.settling = self.kq.after(SETTLE, Duration::from_secs(1)).is_ok();
        }
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let (before, before_title, before_cleared) = (t.screen.records_version(), t.screen.title_version(), t.screen.records_cleared());
        // Watchers and the Keeper count the original PTY bytes. Only the
        // screen and viewers see a redraw aligned to the new columns.
        let adjusted = if t.repaint.is_some() {
            line_editor::Repaint::output(&mut t.repaint, self.layout.program(id), &t.screen, bytes)
        } else {
            None
        };
        let display = adjusted.as_deref().unwrap_or(bytes);
        // What a program reports now is no gone program's: if these bytes carry
        // a status report, drop what the gone program left and keep only it.
        let dropped_gone = if self.layout.gone(id) {
            t.screen.feed_replacing_records(display)
        } else {
            t.screen.feed(display);
            false
        };
        t.received += bytes.len() as u64;
        if let Some(keyed) = &mut t.keyed {
            keyed.drew(Instant::now());
        }
        let events = t.screen.take_events();
        let records_changed = t.screen.records_version() != before;
        let cleared = t.screen.records_cleared() != before_cleared;
        let mut changed = records_changed || t.screen.title_version() != before_title;
        if records_changed {
            self.memory_changed |= self.layout.set_gone(id, false);
        }
        // Written a line, a shell may work in another folder, which its
        // small output follows; once output exceeds `QUIET` since that line,
        // a program is flooding the terminal and folder checks wait for
        // `settle()`, so `proc_pidinfo` is never called mid-burst.
        if t.line_at.is_some_and(|at| t.received - at < QUIET) && SHELLS.contains(&self.layout.program(id)) {
            self.following.insert(id);
        }
        let records_empty = t.screen.records().is_empty();
        // A rebuilt screen would replay the gone program's reports: from a
        // checkpoint taken now, it does not. Its judged Status resets too, so
        // the next Agent's report is judged afresh.
        if dropped_gone {
            let reset = self.layout.judge(id, None);
            self.checkpoint_after_drop(id, reset && records_empty);
        }
        if cleared {
            self.left(id);
        }
        // Looked for anew with each change, but for one that is about to be.
        if changed && self.looks.get(&id) != Some(&0) && self.layout.teller(id).is_some_and(|(_, own)| !own) {
            self.look_for(id, 0);
        }
        // Whatever ran in front and is gone is over before what the output
        // asks for is heard.
        changed |= self.watch_front(id);
        let mut asked = false;
        let mut renamed = false;
        for event in events {
            match event {
                vt::Event::Reply(reply) => self.send_keeper(&ToKeeper::Input { id, bytes: reply }),
                vt::Event::Bell => {
                    self.attention(id, None);
                    asked = true;
                    changed = true;
                }
                vt::Event::Notification(text) => {
                    self.attention(id, Some(text));
                    asked = true;
                    changed = true;
                }
                vt::Event::Resume(body) => self.heard_resume(id, &body),
                // The clipboard is the App's, which sets it from the Panes
                // it shows.
                vt::Event::Clipboard(_) => {}
                // A Codex's says which conversation it shows.
                vt::Event::Title(title) => renamed |= self.has_codex(id) && self.codexes.entry(id).or_default().titled(&title),
            }
        }
        if renamed {
            self.find_codex(id);
        }
        // A program that just started being watched by asking for attention
        // must have its foreground process recorded now, in case it prints
        // nothing more before exiting back to its shell.
        if asked {
            changed |= self.watch_front(id);
        }
        let Some(t) = self.terminals.get_mut(&id) else { return };
        // An image coming in chunks is waited for, up to what the Keeper
        // keeps: a checkpoint holds no image, and a screen rebuilt from one
        // taken now would let the rest of it go, and the text after it
        // would come back where the image was.
        let owed = t.received - t.checkpointed;
        let due = owed >= CHECKPOINT_EVERY.max(t.last_checkpoint * CHECKPOINT_SHARE).min(CHECKPOINT_AT_MOST) && (!t.screen.image_loading() || owed >= CHECKPOINT_AT_MOST);
        let checkpoint = (due || adjusted.is_some()).then(|| {
            t.checkpointed = t.received;
            let screen = checkpoint(&t.screen, t.last_checkpoint as usize);
            t.last_checkpoint = screen.len() as u64;
            (t.received, screen)
        });
        let watchers = t.watchers.clone();
        let viewers: Vec<RawFd> = t.viewers.iter().filter(|fd| !t.stale.contains(fd)).copied().collect();
        let draws = t.screen.modes().alt_screen;
        let images = if viewers.is_empty() { 0 } else { t.screen.images_written() };
        if !viewers.is_empty() || !watchers.is_empty() {
            for fd in viewers {
                if let Some(client) = self.clients.get_mut(&fd) {
                    for piece in display.chunks(VIEWER_PIECE) {
                        client.queue_output(piece);
                        if client.behind(images) || draws && client.late(images) {
                            // Mark it before flush: a reader can catch up
                            // immediately and needs the rest of this burst.
                            if let Some(t) = self.terminals.get_mut(&id) {
                                t.stale.push(fd);
                            }
                            break;
                        }
                    }
                    if client.slow() {
                        client.owed.get_or_insert_with(Instant::now);
                        let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                    } else if !client.outbox.is_empty() {
                        self.flush(fd);
                    }
                }
            }
            for &fd in &watchers {
                if let Some(client) = self.clients.get_mut(&fd) {
                    client.queue_output(bytes);
                    if !client.outbox.is_empty() {
                        self.flush(fd);
                    }
                }
            }
            let behind = watchers.iter().any(|&w| self.owed(w) > PAUSE_ABOVE);
            if let Some(t) = self.terminals.get_mut(&id).filter(|t| behind && !t.paused) {
                t.paused = true;
                self.send_keeper(&ToKeeper::Pause { id });
            }
        }
        if let Some((upto, screen)) = checkpoint {
            self.send_keeper_screen(id, screen, |screen| ToKeeper::Checkpoint { id, upto, screen });
        }
        if changed {
            self.judge(id);
        }
        self.way_drawn(id);
        // What a Restore brought back and could not go on is a shell by
        // the first that this prints.
        if self.returned.contains_key(&id) && !self.terminals.get(&id).is_some_and(goes_on) {
            self.restore_changed = true;
        }
        self.drew_taller(id);
    }

    /// Whether what runs in front of a Terminal's shell is worth watching:
    /// while an Agent there may yet be found gone, reported or guessed.
    fn watched(&self, id: u32, t: &Terminal) -> bool {
        t.exit_status.is_none() && (!t.screen.records().is_empty() && !self.layout.gone(id) || self.layout.inferred(id).is_some())
    }

    /// Looks at what runs in front of a Terminal whose program is a shell,
    /// while it is watched: once the shell has the terminal again, the
    /// program that ran in front of it is gone, and its work under way with
    /// it; what it finished stays.
    fn watch_front(&mut self, id: u32) -> bool {
        let Some(t) = self.terminals.get(&id) else { return false };
        if !self.watched(id, t) {
            // What made it so is kept with the layout.
            self.layout.set_front(id, None);
            return false;
        }
        let Some(program) = sys::process(t.pid).filter(|program| SHELLS.contains(&program.name.as_str())) else {
            return false;
        };
        if program.foreground != t.pid {
            self.memory_changed |= self.layout.set_front(id, Some(program.foreground));
            false
        } else if t.typed.back {
            // The sh that waits for it has the terminal all the while.
            let gone = sys::group_of(t.typed.front) != Some(t.pid);
            if gone {
                self.find_typed(id);
            }
            gone
        } else if self.layout.front(id).is_some_and(|job| sys::holds_stopped(t.pid, job)) {
            // Ctrl-Z stopped it and gave its shell the terminal: it is not
            // gone, `fg` brings it back.
            false
        } else if sys::given_since(t.pid).is_some() {
            // `fg` just did.
            false
        } else if self.layout.set_front(id, None) {
            self.program_gone(id);
            true
        } else {
            // It may have come back, and told something for the first time.
            self.find_typed(id);
            false
        }
    }

    /// The program that ran in front of a Terminal's shell is gone, and so
    /// is its work under way, reported or guessed; what it finished stays,
    /// until what runs after it asks anew.
    fn program_gone(&mut self, id: u32) {
        // Only the reporting process owns a supplemental question. A
        // foreground command finishing does not end its parent's work.
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let before = t.screen.records_version();
        t.screen.program_exited();
        let changed = t.screen.records_version() != before;
        self.memory_changed |= self.layout.set_gone(id, !t.screen.records().is_empty());
        if self.layout.gone(id) {
            self.conversation_over(id);
        }
        // A rebuilt screen would replay the reports: from a checkpoint
        // taken now, it does not.
        if changed {
            self.checkpoint_now(id);
        }
        if self.layout.guess_over(id) {
            self.keep_layout();
        }
    }

    /// A program asked for attention, with a notification's text or a
    /// bell. Unless it reports its Status itself, has exited, or the bell
    /// answers a key just pressed, as when a completion finds nothing, its
    /// Agent waits for the user, inferred. Only its output asks: what that
    /// changes is judged after it.
    fn attention(&mut self, id: u32, asked: Option<String>) {
        let hidden = self.aside(id);
        let Some(t) = self.terminals.get_mut(&id).filter(|_| !hidden) else { return };
        let answers_a_key = asked.is_none() && t.written.is_some_and(|at| at.elapsed() < BELL_AFTER_WRITING);
        if t.exit_status.is_some() || answers_a_key {
            return;
        }
        if !t.screen.records().is_empty() {
            // What a program that reports said stands while it runs; once
            // it is gone, what runs after it asks anew.
            if !self.layout.gone(id) {
                return;
            }
            t.screen.forget_records();
            self.memory_changed |= self.layout.set_gone(id, false);
            self.layout.judge(id, None);
            let inferred = self.layout.infer_waiting(id, asked.unwrap_or_default());
            self.checkpoint_after_drop(id, inferred);
        } else if self.layout.infer_waiting(id, asked.unwrap_or_default()) {
            self.keep_layout();
        }
        // A question found on a screen that went quiet: nothing else of the
        // Terminal changes then by which the windows would hear of it.
        self.changed.insert(id);
    }

    /// Checkpoints Terminal `id`, whose gone program's records were just
    /// dropped, and hands the Keeper the layout that says so right after,
    /// telling followers too if `tell`: queued together, the two reach the
    /// Keeper but for a crash between their writes. Sent first, the layout
    /// would leave a longer window, the whole checkpoint's: a Core rebuilt
    /// from the checkpoint before, with the records no gone program's,
    /// would keep the gone program's beside the new.
    fn checkpoint_after_drop(&mut self, id: u32, tell: bool) {
        self.checkpoint_now(id);
        if tell {
            self.keep_layout();
        } else if std::mem::take(&mut self.memory_changed) && self.keeper_current {
            self.send_keeper(&ToKeeper::Layout { bytes: self.layout_held() });
        }
    }

    /// Has Terminal `id` stand in the folder its program works in now.
    fn follow_folder(&mut self, id: u32) {
        if let Some(t) = self.terminals.get(&id)
            && let Some(folder) = sys::folder(t.pid)
            && self.layout.set_folder(id, folder)
        {
            self.memory_changed = true;
            self.restore_changed = true;
            // Its followers are told where it works now.
            self.changed.insert(id);
        }
    }

    /// Checkpoints each Terminal that has gone quiet owing output since its
    /// last checkpoint: once output stops, the Keeper holds a checkpoint and
    /// little more. A Terminal still busy is asked again in a moment, and
    /// checkpointed only as often as reading its output allows.
    fn settle(&mut self) {
        self.settling = false;
        let mut busy = false;
        let ids: Vec<u32> = self.terminals.keys().copied().collect();
        for id in ids {
            if self.awaits(id) || self.terminals.get(&id).is_some_and(|t| t.received != t.ticked) {
                self.find_typed(id);
                self.find_untold(id);
            }
            busy |= self.awaits(id);
            let Some(t) = self.terminals.get_mut(&id).filter(|t| t.asleep().is_none()) else { continue };
            let recent = t.received - t.ticked;
            t.ticked = t.received;
            if t.opened.is_some() {
                if recent >= QUIET {
                    busy = true;
                } else if t.began() {
                    t.opened = None;
                } else if asks_for_trust(&t.screen) {
                    t.opened = None;
                    self.attention(id, Some(TRUST_QUESTION.into()));
                    continue;
                }
            }
            let follow_shell = t.line_at.is_some() && SHELLS.contains(&self.layout.program(id));
            if recent < QUIET && follow_shell {
                self.following.insert(id);
            }
            if t.received - t.checkpointed < SETTLE_OWED {
                if recent >= QUIET && follow_shell {
                    busy = true;
                }
                continue;
            }
            if recent < QUIET {
                self.checkpoint_now(id);
            } else {
                busy = true;
            }
        }
        if busy {
            self.settling = self.kq.after(SETTLE, Duration::from_secs(1)).is_ok();
        }
    }

    /// Checkpoints a Terminal's screen now: so that a screen rebuilt after a
    /// crash does not replay what a decision of the Core undid, or once its
    /// output stops.
    fn checkpoint_now(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        t.checkpointed = t.received;
        let (upto, screen) = (t.received, checkpoint(&t.screen, t.last_checkpoint as usize));
        t.last_checkpoint = screen.len() as u64;
        self.send_keeper_screen(id, screen, |screen| ToKeeper::Checkpoint { id, upto, screen });
    }

    /// What the Sidebar shows, told by this computer's clock.
    fn sidebar(&self) -> layout::Sidebar {
        let mut told = self.layout.sidebar();
        // The conversation of one asleep is shown as a chat too.
        let followed = self.sleepers().filter(|(_, sleeper)| sleeper.followed).map(|(id, sleeper)| (id, sleeper.session.clone()));
        told.talks.extend(followed.filter(|(id, _)| !self.layout.talks().iter().any(|(there, _)| there == id)));
        told.talks.sort_unstable();
        told.asleep = self.sleepers().filter(|(_, sleeper)| sleeper.sleeps()).map(|(id, sleeper)| (id, sleeper.since)).collect();
        self.with_list(layout::Sidebar { clock: seconds(), awake: self.keeping.holds(), awake_as: self.keeping.told_as(), helper_chats: self.helper_chats(), updates: self.updates.told(), ..told.with_projects(self.projects.revision()) })
    }

    /// Notes since when the Agents that changed are as they are now.
    fn stamp(&mut self) {
        let now = seconds();
        // What an agent left in a shell is over once it was looked at.
        if self.layout_changed {
            self.changed.extend(self.layout.all_gone());
            // So is what one asleep came to; and one whose Helper works or
            // answered is not to be put to sleep.
            let mut asleep: Vec<u32> = self.sleepers().map(|(id, _)| id).collect();
            asleep.extend(self.read_of_the_woken());
            asleep.extend(self.read_of_the_marked());
            self.changed.extend(asleep);
            self.changed.extend(self.layout.consultations.all().iter().map(|turn| turn.question.parent).filter(|parent| *parent != 0));
        }
        for &id in &self.changed {
            let Some(t) = self.terminals.get(&id).filter(|_| !self.aside(id)) else { continue };
            let phase = phase(id, t, &self.layout);
            let ends = matches!(phase, None | Some(Phase::Ended)) && self.layout.resumes(id).next().is_some();
            self.restore_changed |= if at_work(phase, t) { self.at_work.insert(id) } else { !ends && self.at_work.remove(&id) };
            if self.layout.stamp(id, phase, now) {
                (self.layout_changed, self.memory_changed) = (true, true);
            }
        }
    }

    /// Judges the Status of the Agent in a Terminal, if it is one, after
    /// anything that may have changed it or anything else the Sidebar shows
    /// of the Terminal: one that comes to need the user waits in the
    /// Attention strip.
    fn judge(&mut self, id: u32) {
        if self.aside(id) {
            return;
        }
        self.changed.insert(id);
        self.count_served(id);
        let there = self.terminals.get(&id);
        let report = there.and_then(|t| speaks(id, t, &self.layout));
        let (status, kind) = (report.zip(there).map(|(record, t)| does(record, t)), report.and_then(|r| r.kind));
        let left = report.and_then(leaves).filter(|_| status == Some(vt::Status::Done));
        // What an Agent reports needs no guess.
        let uninferred = status.is_some() && self.layout.uninfer(id);
        let news = !self.waits_unread(id, status) && status != self.layout.judged(id);
        let news = match news && self.stops_again(id, status, left) {
            true => self.layout.done_again(id),
            false => news && self.layout.judge_record(id, status, kind),
        };
        if news || uninferred {
            self.keep_layout();
        }
        if status == Some(vt::Status::Working) {
            self.came_back(id);
        }
    }

    /// Looks which of the commands that the Agent in Terminal `id` left running
    /// are servers, as it begins to tell of them and as their number changes,
    /// and a few times after that: one takes a while until it listens.
    fn count_served(&mut self, id: u32) {
        let Some(t) = self.terminals.get(&id) else { return };
        let left = speaks(id, t, &self.layout).and_then(leaves);
        if left == t.left.map(|left| left.told) {
            return;
        }
        let (pid, tries) = (t.pid, 0);
        let left = left.map(|told| Left { told, serve: served(pid, told), tries });
        if left.is_some_and(|left| left.serve < left.told) {
            let _ = self.kq.after(SERVED + id as usize, LISTENS[0]);
        }
        if let Some(t) = self.terminals.get_mut(&id) {
            t.left = left;
        }
    }

    /// The same once more, by its timer.
    fn look_served(&mut self, id: u32) {
        self.count_served(id);
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let (pid, Some(left)) = (t.pid, t.left.as_mut()) else { return };
        let before = std::mem::replace(&mut left.serve, served(pid, left.told));
        left.tries += 1;
        let (left, after) = (*left, LISTENS.get(left.tries).copied());
        if let Some(after) = after.filter(|_| left.serve < left.told) {
            let _ = self.kq.after(SERVED + id as usize, after);
        }
        if (before < left.told) != (left.serve < left.told) {
            self.judge(id);
        }
    }

    /// Closes a Terminal: it leaves at once, whoever watched it or waited
    /// for its program hears that it is over, and the Keeper hangs it up.
    fn close(&mut self, id: u32) {
        // One that slept is gone for good, whatever ends before the rest.
        if let Some(sleeper) = self.terminals.get_mut(&id).and_then(|t| t.rest.sleeper.take()) {
            sleeper.forget();
        }
        self.layout.consultations.ended(id, true);
        self.output_ended(id);
        let Some(t) = self.terminals.remove(&id) else { return };
        self.windows.retain_mut(|window| {
            window.panes.remove(&id);
            !window.panes.is_empty()
        });
        for fd in t.waiters {
            self.send(fd, &Reply::Failed { reason: format!("terminal {id} was closed") });
        }
        if self.layout.workspaces.contains_key(&id) { self.projects.changed(); }
        self.layout.stands = self.projects.stands_of(self.layout.workspaces.values());
        self.layout.remove(id);
        self.forget_turned(id);
        self.leave_empty();
        self.codexes.remove(&id);
        self.antigravities.remove(&id);
        self.held.remove(&id);
        // Followers forget it.
        self.changed.insert(id);
        self.send_keeper(&ToKeeper::Close { id });
    }

    /// The Terminal will never carry output again: tell its watchers.
    fn output_ended(&mut self, id: u32) {
        self.its_own(id);
        let Some(t) = self.terminals.get_mut(&id) else { return };
        t.ended = true;
        self.conversation_over(id);
        self.gates.remove(&id);
        self.helper_over(id);
        if self.layout.questions.clear(id) { self.layout.questions_ended(id); }
        self.memory_changed = true;
        // Output read after the exit may have reported work under way.
        let Some(t) = self.terminals.get_mut(&id) else { return };
        if t.exit_status.is_some() {
            t.screen.program_exited();
            self.judge(id);
        }
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let (viewers, stale) = (std::mem::take(&mut t.viewers), std::mem::take(&mut t.stale));
        for fd in std::mem::take(&mut t.watchers) {
            self.send(fd, &Reply::Done);
        }
        for fd in viewers {
            // One that fell behind still sees how the screen ended.
            if stale.contains(&fd) {
                self.send_screen(fd, id);
            }
            self.send(fd, &Reply::Done);
        }
    }

    fn open_at(&mut self, argv: &[String], cwd: &str, env: &[String], parent: Option<u32>, workspace: Option<&str>, focus: bool) -> Reply {
        match self.open_in(argv, cwd, env, parent, workspace, None) {
            Ok(id) => {
                if focus {
                    let _ = self.layout.focus(id);
                }
                self.keep_layout_now();
                Reply::Opened { id }
            }
            Err(e) => Reply::Failed { reason: e.to_string() },
        }
    }

    /// Workspaces and interactive Helpers name the checked agent by its
    /// absolute path. Read the login shell's startup files in the new Terminal, keeping the
    /// original argv for the Sidebar and Restore. An agent started through
    /// one of the user's profiles is named by its word alone: the launcher
    /// finds the program the profile says, or the agent's own.
    fn launch_argv(&self, argv: &[String], profile: bool) -> io::Result<Vec<String>> {
        let mut start = Vec::new();
        if let Some(first) = argv.first()
            && (first.starts_with('/') || profile && !first.contains('/'))
            && Path::new(first).file_name().and_then(|n| n.to_str()).is_some_and(crate::agents::launched)
        {
            let exe = self.exe.to_str().ok_or_else(|| io::Error::other("Use a UTF-8 executable path"))?;
            start.extend([exe.to_owned(), "exec-agent".into()]);
        }
        start.extend_from_slice(argv);
        Ok(start)
    }

    /// The environment of what is started in Terminal `id`, in `cwd`: that of
    /// the command that opened it, with what the project of `workspace` and
    /// `profile` add and the Terminal's own `token`.
    fn environment(&self, id: u32, cwd: &str, workspace: Option<&str>, env: &[String], token: Option<&str>, profile: Option<&crate::profiles::Start>) -> Vec<(String, String)> {
        let mut env = program_env(&self.runtime, &self.exe, id, env, token);
        let project = workspace.filter(|_| crate::projects::settings::has_variables()).and_then(|of| self.projects.project_for(of, cwd));
        crate::projects::variables::give(&mut env, cwd, project, profile.map_or(&[], |start| &start.env));
        // The mods a Claude Code started there loads: whoever's they are,
        // Moonship's stands beside them.
        let mods = env.iter().position(|(name, _)| name == claude::mods::NAMED).map(|at| env.remove(at).1);
        env.extend(claude::mods::named(&mods.unwrap_or_default()).map(|mods| (claude::mods::NAMED.to_owned(), mods)));
        env
    }

    /// What `called` is started as in Terminal `id`: the program's path, its
    /// arguments and its environment. The setups of a workspace just made go
    /// with it.
    fn ready(&mut self, id: u32, token: Option<&str>, called: &Called<'_>) -> io::Result<Ready> {
        self.make_ready(called.profile, called.argv);
        let exe = self.exe.to_str().ok_or_else(|| io::Error::other("Use a UTF-8 executable path"))?.to_owned();
        let env = self.environment(id, called.cwd, called.workspace, called.env, token, called.profile);
        let mut start = self.launch_argv(called.argv, called.profile.is_some())?;
        // Codex's own program goes through the launcher by its word too, as
        // that shell has it: it is not to run its commands with the
        // variables and the ports of another project. So does Claude Code's,
        // whose conversation is to stay in this Terminal, one that the
        // person's list gives MCP servers, and any where its project may have
        // several repositories: which it has, the launcher looks for.
        let several = |word: &str| crate::agents::launched(word) && self.projects.perhaps_several(called.cwd);
        let always = [crate::agents::Agent::Codex, crate::agents::Agent::Claude].map(crate::agents::Agent::name);
        let word = start.first().filter(|word| always.contains(&word.as_str()) || crate::mcp_list::given::gives(word) || several(word));
        if let Some(path) = word.and_then(|word| find_program(word, &env)).as_deref().and_then(Path::to_str) {
            start.splice(..1, [&exe, "exec-agent", "--here", path].map(str::to_owned));
        }
        // A new workspace's setup runs first, in the same Terminal; a chat
        // runs it as its first step. Of several repositories each one's,
        // which begins with its command.
        let setups = std::mem::take(&mut self.begin);
        if !setups.is_empty() {
            let words = if called.chat { ["--setup", "--setup-root", "--setup-path", "--setup-name"] } else { ["--setup", "--root", "--path", "--name"] };
            let told = setups.into_iter().flat_map(|setup| words.map(str::to_owned).into_iter().zip(setup)).flat_map(|(word, value)| [word, value]);
            if called.chat {
                start.extend(told);
            } else {
                start = [exe, "begin".into()].into_iter().chain(told).chain(["--".into()]).chain(start).collect();
            }
        }
        let says = std::mem::take(&mut self.says);
        if called.chat {
            start.extend(says.into_iter().flat_map(|note| ["--says".to_owned(), note]));
        }
        let path = start.first().and_then(|name| find_program(name, &env)).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("command not found: {}", called.argv.first().map_or("", |s| s)))
        })?;
        Ok((path, start, env))
    }

    /// Opens a Terminal that runs `argv`. `through` is the profile of the
    /// Terminal this one stands in for, where it does.
    fn open_in(&mut self, argv: &[String], cwd: &str, env: &[String], parent: Option<u32>, workspace: Option<&str>, through: Option<crate::profiles::Through>) -> io::Result<u32> {
        // An agent's install, never a second one while its first runs.
        let installs = crate::app::welcome::catalogue::installs(argv).map(str::to_owned);
        if let Some(running) = installs.as_deref().and_then(|agent| self.install_running(agent)) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("It is being installed in Terminal {running}.")));
        }
        // `claude@work`, from any client and over a Bridge: the agent as
        // it was set up on this computer, the one place its file is read.
        let opener = parent.map_or("", |parent| self.layout.profile(parent));
        let profile = crate::profiles::read().start(argv, through, opener).map_err(io::Error::other)?;
        let argv = profile.as_ref().map_or(argv, |start| &start.argv[..]);
        // `chat:claude`, from any client and over a Bridge: a chat with it.
        let exe = self.exe.to_str().ok_or_else(|| io::Error::other("Use a UTF-8 executable path"))?.to_owned();
        let exe = exe.as_str();
        let chat = crate::chat::program_of(exe, argv).transpose().map_err(io::Error::other)?;
        let argv = chat.as_deref().unwrap_or(argv);
        // `update:codex,pi`: their agents updated in a Terminal the person
        // sees, named for them.
        let update = crate::versions::program_of(exe, argv).transpose().map_err(io::Error::other)?;
        let argv = update.as_ref().map_or(argv, |(argv, _)| &argv[..]);
        // `action:test`: an action of the project the folder is in, in a
        // Terminal named after it and known by the word.
        let action = crate::projects::actions::program_of(exe, argv, cwd).transpose().map_err(io::Error::other)?;
        let argv = action.as_ref().map_or(argv, |(argv, ..)| &argv[..]);
        // `install:claude`: an agent installed by its makers' line in a
        // Terminal the person sees, named for it.
        let install = crate::app::welcome::catalogue::program_of(exe, argv).transpose().map_err(io::Error::other)?;
        let argv = install.as_ref().map_or(argv, |(argv, _)| &argv[..]);
        let id = self.next_id;
        // A secret for its programs to sign how to resume them with; none
        // when Moonship runs as root, where the protocol hears no report.
        let token = (sys::uid() != 0).then(resume::token).flatten();
        // Another repository of its workspace has the variables of its project.
        let of = workspace.or_else(|| parent.and_then(|parent| self.layout.workspaces.get(&parent)).map(String::as_str)).map(str::to_owned);
        let (path, start, mut env) = self.ready(id, token.as_deref(), &Called { argv, chat: chat.is_some(), profile: profile.as_ref(), cwd, workspace: of.as_deref(), env })?;
        let program = path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path is not UTF-8"))?;
        // The ports of its workspace, after all that may say a PORT itself.
        let workspace = workspace.map(str::to_owned).or_else(|| self.workspace_for(parent, cwd));
        if let Some(first) = workspace.as_deref().and_then(|workspace| self.projects.ports(workspace)) {
            crate::projects::ports::tell(&mut env, first);
        }
        self.send_keeper(&ToKeeper::Open {
            id,
            program: program.to_owned(),
            argv: start,
            env: env.iter().map(|(k, v)| format!("{k}={v}")).collect(),
            cwd: cwd.to_owned(),
            cols: COLS,
            rows: ROWS,
        });
        self.terminals.insert(id, Terminal { opened: Some(Instant::now()), ..Terminal::opening() });
        self.next_id += 1;
        self.changed.insert(id);
        let agent = profile.is_some() || chat.is_some() || argv.first().is_some_and(|word| crate::projects::started::word(word).is_some()) || argv.get(1).is_some_and(|word| word == "consult-helper");
        self.list.opened.push((id, agent));
        let program = argv.first().and_then(|name| Path::new(name).file_name());
        self.layout.set_program(id, program.map(|name| name.to_string_lossy().into_owned()).unwrap_or_default());
        if let Some(profile) = profile {
            self.layout.set_profile(id, profile.id, profile.extras);
        }
        self.layout.set_folder(id, cwd.to_owned());
        if let Some(workspace) = workspace {
            self.begun_beside(id, &workspace);
            self.layout.workspaces.insert(id, workspace);
            self.projects.changed();
        }
        if let Some(token) = token {
            self.layout.set_token(id, token);
        }
        match parent {
            Some(parent) => self.layout.add_helper(id, parent),
            None => self.layout.add(id),
        }
        if let Some((_, name)) = &update {
            let _ = self.layout.rename(id, name);
        }
        if let Some((_, name, word)) = action {
            let _ = self.layout.rename(id, &name);
            self.layout.set_program(id, word);
        }
        if let Some((_, name)) = &install {
            let _ = self.layout.rename(id, name);
        }
        if let Some(agent) = installs {
            self.installs.insert(id, agent);
        }
        Ok(id)
    }

    /// The Terminal that runs the install of `agent`, found as it was
    /// opened, `install:NAME`, whatever it is called now; until its install
    /// said it ended, as it does before it waits for Return.
    fn install_running(&mut self, agent: &str) -> Option<u32> {
        let terminals = &self.terminals;
        self.installs.retain(|id, _| terminals.get(id).is_some_and(|t| !t.ended && t.exit_status.is_none()));
        self.installs.iter().find(|(id, name)| name.as_str() == agent && terminals.get(id).is_some_and(|t| t.screen.title() != crate::app::welcome::catalogue::ENDED)).map(|(id, _)| *id)
    }

    /// Changes the layout as a client asked, answering whether it could.
    fn change_layout(&mut self, change: impl FnOnce(&mut Layout) -> Result<(), String>) -> Reply {
        match change(&mut self.layout) {
            Ok(()) => {
                self.keep_layout_now();
                Reply::Done
            }
            Err(reason) => Reply::Failed { reason },
        }
    }

    /// Queues a Find to be stepped in `step_finds` so one turn of the Core
    /// spends at most `FIND_SLICE` on finding, however many clients ask at once.
    fn find(&mut self, client: RawFd, id: u32, count: bool, start: impl FnOnce(&vt::Screen) -> vt::Finder) -> Option<Reply> {
        let Some(t) = self.terminals.get(&id) else {
            return Some(Reply::Failed { reason: format!("no terminal {id}") });
        };
        let finder = start(&t.screen);
        self.finds.push(PendingFind { client, id, count, finder });
        None
    }

    /// Advances pending finds for at most `FIND_SLICE` in total, replying to
    /// any that finish and serving any requests queued behind them.
    fn step_finds(&mut self) {
        let deadline = Instant::now() + FIND_SLICE;
        let mut i = 0;
        while i < self.finds.len() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() && i > 0 {
                break;
            }
            let (client, id, count) = (self.finds[i].client, self.finds[i].id, self.finds[i].count);
            let reply = match self.terminals.get(&id) {
                Some(t) => self.finds[i].finder.step(&t.screen, remaining).map(|found| found_reply(found, count)),
                None => Some(Reply::Failed { reason: format!("no terminal {id}") }),
            };
            match reply {
                Some(reply) => {
                    self.finds.remove(i);
                    self.send(client, &reply);
                    self.serve_inbox(client);
                }
                None => {
                    i += 1;
                    if Instant::now() >= deadline {
                        break;
                    }
                }
            }
        }
    }

    /// Finishes any pending finds synchronously before handing off, so their
    /// replies travel in each client's outbox.
    fn finish_finds(&mut self) {
        for mut find in std::mem::take(&mut self.finds) {
            let reply = match self.terminals.get(&find.id) {
                Some(t) => {
                    let found = find.finder.step(&t.screen, Duration::MAX).unwrap_or(vt::FindCount { found: None, index: 0, total: 0 });
                    found_reply(found, find.count)
                }
                None => Reply::Failed { reason: format!("no terminal {}", find.id) },
            };
            self.send(find.client, &reply);
            self.serve_inbox(find.client);
        }
    }

    /// Starts a Handoff: checks that the binary now installed can take this
    /// Core over, then lets the Keeper go first. The Core follows once the
    /// Keeper runs the new version, and the new Core answers the client that
    /// asked; if anything fails, the client is told why and nothing changes.
    fn begin_handoff(&mut self, requester: RawFd) -> Option<Reply> {
        if self.handoff.is_some() {
            return Some(Reply::Failed { reason: "a handoff is already under way".into() });
        }
        self.open_gates();
        self.all_their_own();
        // Both states are checked before either process commits: a version
        // that refused only one would leave a new Keeper with an old Core.
        let state = self.state(Some(requester)).encode();
        if let Err(reason) = handoff::check(&self.runtime, &self.exe, "core", &state) {
            return Some(Reply::Failed { reason });
        }
        self.handoff = Some(Some(requester));
        self.send_keeper(&ToKeeper::Handoff);
        None
    }

    /// The Keeper runs the new version: the Core follows it there.
    fn follow_keeper(&mut self) {
        let Some(requester) = self.handoff.take() else { return };
        self.leave_gates();
        self.leave_set_up();
        self.stop_looking();
        self.finish_finds();
        self.leave_windows();
        self.list.settle();
        for (fd, _) in std::mem::take(&mut self.inboxes) {
            self.send(fd, &Reply::Done);
        }
        // Let idle Helpers reissue the long read on the next Core.
        for (_, fd) in std::mem::take(&mut self.listening) {
            self.send(fd, &Reply::Done);
        }
        self.hand_over_alerts();
        let far_ends = self.far_ends.clone();
        let none_begins = far_ends.none_begins();
        let state = self.state(requester).encode();
        let mut inherited = vec![self.listener.as_raw_fd(), self.keeper.stream.as_raw_fd()];
        inherited.extend(self.clients.keys());
        // The next Core has this one's number, which the hold follows: it
        // holds anew as it finds agents at work.
        self.keeping.end();
        let reason = handoff::hand_over(&self.runtime, &self.exe, "core", HANDOFF_VAR, &state, &inherited);
        drop(none_begins);
        // Still here: the hold is this Core's again.
        self.keeping.again();
        if let Some(fd) = requester {
            let reason = format!("the Keeper runs the new version, but the Core could not follow: {reason}");
            self.send(fd, &Reply::Failed { reason });
            self.serve_inbox(fd);
        }
        self.wake_next();
    }

    /// The Keeper stayed as it was, so the Core does too.
    fn handoff_failed(&mut self, reason: String) {
        if let Some(Some(fd)) = self.handoff.take() {
            self.send(fd, &Reply::Failed { reason });
            self.serve_inbox(fd);
        }
        self.wake_next();
    }

    fn state(&self, requester: Option<RawFd>) -> State {
        State {
            next_id: self.next_id,
            listener: self.listener.as_raw_fd(),
            keeper: self.keeper.stream.as_raw_fd(),
            keeper_inbox: self.keeper.inbox.as_slice().to_vec(),
            keeper_outbox: self.keeper.outbox.as_slice().to_vec(),
            requester,
            terminals: self
                .terminals
                .iter()
                .map(|(&id, t)| TerminalState {
                    id,
                    pid: t.pid,
                    cols: t.cols,
                    rows: t.rows,
                    exit_status: t.exit_status,
                    paused: t.paused,
                    ended: t.ended,
                    watchers: t.watchers.clone(),
                    waiters: t.waiters.clone(),
                    viewers: t.viewers.clone(),
                    stale: t.stale.clone(),
                    received: t.received,
                    checkpointed: t.checkpointed,
                    screen: t.screen.snapshot(),
                    history_start: t.screen.history_start(),
                    cell: t.screen.cell_pixels(),
                })
                .collect(),
            clients: self
                .clients
                .iter()
                .map(|(&fd, c)| ClientState { fd, inbox: c.inbox.as_slice().to_vec(), outbox: c.outbox.as_slice().to_vec(), screens: c.screens as u64 })
                .collect(),
            layout: self.layout_held(),
            followers: self.followers.keys().copied().collect(),
            windows: self.windows.clone(),
            far_ends: self.far_ends.all(),
        }
    }

    /// Starts this version from the state its previous version handed down
    /// through `fd`, adopting every open file the state names.
    fn restore(runtime: Runtime, fd: RawFd) -> io::Result<Self> {
        let bytes = handoff::read_state(fd)?;
        let state = State::decode(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let listener = UnixListener::from(sys::adopt(state.listener)?);
        let keeper = UnixStream::from(sys::adopt(state.keeper)?);
        sys::socket_buffers(keeper.as_raw_fd())?;
        let mut keeper = Peer::new(keeper);
        keeper.inbox = Queue::from(state.keeper_inbox);
        keeper.outbox = Queue::from(state.keeper_outbox);
        let mut core = Core::new(runtime, listener, keeper, state.next_id)?;
        core.windows = state.windows;
        core.far_ends.take_over(state.far_ends);
        core.pages.begun_anew(Instant::now());
        for t in state.terminals {
            let mut screen = vt::Screen::new(t.cols, t.rows);
            screen.feed(&t.screen);
            screen.number_history_from(t.history_start);
            screen.set_cell_pixels(t.cell);
            let terminal = Terminal {
                pid: t.pid,
                cols: t.cols,
                rows: t.rows,
                screen,
                repaint: None,
                received: t.received,
                checkpointed: t.checkpointed,
                exit_status: t.exit_status,
                watchers: t.watchers,
                waiters: t.waiters,
                viewers: t.viewers,
                stale: t.stale,
                paused: t.paused,
                ended: t.ended,
                last_checkpoint: 0,
                ticked: t.received,
                written: None,
                keyed: None,
                line_at: None,
                typed: Typed::default(),
                rest: sleep::Rest::default(),
                left: None,
                opened: None,
            };
            core.terminals.insert(t.id, terminal);
        }
        // This Keeper has handed off already: it is this version.
        core.take_sleepers(true);
        core.take_layout(&state.layout);
        core.take_turns();
        for c in state.clients {
            let mut peer = Peer::new(UnixStream::from(sys::adopt(c.fd)?));
            peer.inbox = Queue::from(c.inbox);
            peer.outbox = Queue::from(c.outbox);
            peer.screens = c.screens as usize;
            core.watch(c.fd, Source::Client)?;
            core.clients.insert(c.fd, peer);
            core.flush(c.fd);
        }
        for fd in state.followers {
            core.follow(fd);
        }
        core.flush_keeper();
        #[cfg(target_os = "macos")]
        crate::update::retire_old_downloads();
        if let Some(requester) = state.requester {
            core.send(requester, &Reply::Done);
        }
        core.read_keeper();
        let fds: Vec<RawFd> = core.clients.keys().copied().collect();
        for fd in fds {
            core.serve_inbox(fd);
        }
        Ok(core)
    }

    /// Asks the Keeper to hang up every Terminal, and leaves.
    fn stop(&mut self) {
        self.open_gates();
        self.keeping.end();
        self.keeper.outbox.push(&ToKeeper::Shutdown.encode());
        // Last words are written patiently, but never for ever.
        for peer in self.clients.values_mut().chain([&mut self.keeper]) {
            let _ = peer.stream.set_nonblocking(false);
            let _ = peer.stream.set_write_timeout(Some(Duration::from_secs(1)));
            let _ = peer.stream.write_all(peer.outbox.as_slice());
        }
        // Its Keeper killed, this one ends by itself, and the next one's may
        // be there by now.
        let file = self.runtime.pid_file();
        if std::fs::read_to_string(&file).is_ok_and(|pid| pid == std::process::id().to_string()) {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// What the Keeper keeps of a screen: its snapshot, which is terminal
/// output, preceded by a NUL, which never begins one, and the number of the
/// history's first row, which no terminal output can say. All its images
/// would make every checkpoint up to tens of megabytes: it has the last of
/// them, `IMAGES_KEPT` bytes at most, as those an agent shows small among its
/// lines, which it does not send again. A screen rebuilt has no others but
/// those sent since.
fn checkpoint(screen: &vt::Screen, hint: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(hint.saturating_add(4096));
    bytes.push(0);
    bytes.extend_from_slice(&screen.history_start().to_le_bytes());
    screen.append_snapshot_with_images_of(&mut bytes, IMAGES_KEPT);
    bytes
}

/// The most bytes of images a checkpoint carries: some twenty small ones.
const IMAGES_KEPT: usize = 1 << 20;

/// A Terminal's screen rebuilt exactly: the Keeper's checkpoint, then every
/// byte of output since.
fn rebuild(held: Held) -> Terminal {
    let mut screen = vt::Screen::new(held.cols, held.rows);
    match held.checkpoint.split_first() {
        // Earlier versions kept the snapshot alone.
        Some((0, rest)) if rest.len() >= 8 => {
            let (start, snapshot) = rest.split_at(8);
            screen.feed(snapshot);
            screen.number_history_from(u64::from_le_bytes(start.try_into().unwrap()));
        }
        _ => screen.feed(&held.checkpoint),
    }
    screen.feed(&held.since);
    // The program got its answers, its bells rang: once, when the bytes
    // first came.
    screen.take_events();
    if held.exit_status.is_some() {
        screen.program_exited();
    }
    let received = held.upto + held.since.len() as u64;
    Terminal {
        pid: held.pid,
        cols: held.cols,
        rows: held.rows,
        screen,
        repaint: None,
        received,
        checkpointed: held.upto,
        exit_status: held.exit_status,
        watchers: Vec::new(),
        viewers: Vec::new(),
        stale: Vec::new(),
        waiters: Vec::new(),
        paused: false,
        ended: held.ended,
        last_checkpoint: held.checkpoint.len() as u64,
        ticked: received,
        written: None,
        keyed: None,
        line_at: None,
        typed: Typed::default(),
        rest: sleep::Rest::default(),
        left: None,
        opened: None,
    }
}

/// The record that speaks for the Agent in a Terminal with these records,
/// if it is one: any record Blocked makes it Blocked; otherwise the root
/// record speaks for it, or else the record updated last.
fn speaking(records: &[vt::Record]) -> Option<&vt::Record> {
    records
        .iter()
        .rfind(|r| r.status == vt::Status::Blocked)
        .or_else(|| records.iter().find(|r| r.id.is_empty()))
        .or_else(|| records.last())
}

/// The same of Terminal `id`, for its own Agent alone: none while the
/// conversation of another Terminal stands there, which that one tells of.
fn speaks<'a>(id: u32, t: &'a Terminal, layout: &Layout) -> Option<&'a vt::Record> {
    speaking(t.screen.records()).filter(|_| layout.anothers(id).is_none())
}

/// How many commands the Agent of this record left running as it ended its
/// turn, though it reports that it works: Claude Code goes on saying so until
/// the last of them ends, and so does a chat.
fn leaves(record: &vt::Record) -> Option<usize> {
    let works = record.status == vt::Status::Working && matches!(record.app.as_deref(), Some("claude-code" | "claude" | "codex" | "pi" | "antigravity"));
    record.msg.as_deref().filter(|said| works && claude::left_running(said)).map(claude::left)
}

/// What the Agent of this record does. One that ended its turn while a command
/// goes on works still: it waits for that, as for a build or a test, and goes
/// on once it ends (0.53.1; from 0.50.1 on it was done). It is done where
/// nothing is left but servers, which nobody waits for.
fn does(record: &vt::Record, t: &Terminal) -> vt::Status {
    let serves = leaves(record).is_some_and(|told| t.left.is_some_and(|left| left.told == told && left.serve >= told));
    if serves { vt::Status::Done } else { record.status }
}

/// Whether the Agent of this record is in the middle of its turn.
fn in_turn(record: &vt::Record) -> bool {
    record.status == vt::Status::Working && leaves(record).is_none()
}

/// Of the commands an Agent left running: how many it told of, how many of
/// them serve others on a port, and how often that was looked at.
#[derive(Debug, Clone, Copy)]
struct Left {
    told: usize,
    serve: usize,
    tries: usize,
}

/// How many of the commands under process `top` serve others on a port, `most`
/// at most. Each has a session of its own, as an agent begins it: a shell, or
/// what that made of itself, as with `exec npx vite` (0.55), right under the
/// agent. A server of tools that the agent has for itself has none, and what
/// such a one begins so, as a browser, is no shell and not the agent's.
fn served(top: Pid, most: usize) -> usize {
    /// Where a process stands: before the agent, as the shell it was typed in
    /// and the program of a chat; right under it; or further below.
    #[derive(Clone, Copy, PartialEq)]
    enum Stands {
        Before,
        Under,
        Below,
    }
    let (mut found, mut seen, mut next) = (std::collections::HashSet::new(), std::collections::HashSet::new(), vec![(top, None, Stands::Before)]);
    while let Some((pid, command, stands)) = next.pop() {
        if pid <= 0 || !seen.insert(pid) || seen.len() > 2_000 {
            continue;
        }
        let name = sys::process(pid).map(|process| process.name).unwrap_or_default();
        let shell = SHELLS.contains(&name.trim_start_matches('-'));
        let command = command.or_else(|| (pid != top && (shell || stands == Stands::Under) && sys::session(pid) == Some(pid)).then_some(pid));
        if let Some(command) = command
            && !found.contains(&command)
            && sys::listens(pid)
        {
            found.insert(command);
            if found.len() >= most {
                break;
            }
        }
        let under = match stands {
            Stands::Before if shell || name.starts_with("moonship") => Stands::Before,
            Stands::Before => Stands::Under,
            _ => Stands::Below,
        };
        next.extend(sys::children(pid).into_iter().map(|child| (child, command, under)));
    }
    found.len()
}

/// Whether a title only repeats what every client knows of a Terminal: who
/// is at this computer, its name and the folder, "ada@studio: ~/orbit", as
/// the shells of most systems are set up to say. The same words of another
/// computer tell where a Terminal went.
fn only_tells_the_place(title: &str, user: &str, host: &str) -> bool {
    let short = host.split('.').next().unwrap_or_default();
    let Some((who, at)) = title.split_once('@') else { return false };
    let Some((there, folder)) = at.split_once(':') else { return false };
    !user.is_empty() && !short.is_empty() && who == user && (there.eq_ignore_ascii_case(short) || there.eq_ignore_ascii_case(host)) && folder.trim_start().starts_with(['~', '/'])
}

/// What the Sidebar shows of a Terminal.
fn facts(id: u32, t: &Terminal, layout: &Layout) -> wire::Facts {
    let agent = agent(id, t, layout).filter(|_| !left(id, t, layout));
    let (mut status, mut kind, mut app, mut message, mut inferred) =
        agent.map(|a| (a.status, a.kind, a.app, a.message, a.inferred)).unwrap_or_default();
    // Ctrl-Z stopped it: it does nothing and asks nothing until `fg`.
    if t.typed.stopped && t.exit_status.is_none() {
        (status, kind, message, inferred) = ("idle".into(), String::new(), STOPPED_JOB.into(), false);
    }
    if app.is_empty() && let Some(typed) = t.typed.agent.or(t.rest.sleeper.as_ref().map(|sleeper| sleeper.agent)) {
        app = typed.word().into();
    }
    let (mut title, program) = (t.screen.title().to_owned(), layout.program(id).to_owned());
    if title.contains('@') && only_tells_the_place(&title, &std::env::var("USER").unwrap_or_default(), &sys::host_name().unwrap_or_default()) {
        title.clear();
    }
    // The conversation of another Terminal stands there: the row is its own's.
    if let Some(own) = layout.anothers(id) {
        own.clone_into(&mut title);
    }
    let (folder, name) = (layout.folder(id).unwrap_or_default().to_owned(), layout.name(id).to_owned());
    if let Some(agent) = Agent::offered(if app.is_empty() { &program } else { &app }) {
        title = agent.conversation(&title, &folder).to_owned();
        // Antigravity says it nowhere but in its files.
        if title.is_empty() && app == antigravity::APP {
            layout.called(id).clone_into(&mut title);
        }
        // A chat's agent in Terminal form, whose title names no
        // conversation: the one the chat called it.
        if title.is_empty() && program == "moonship" {
            layout.chat_called(id).clone_into(&mut title);
        }
    }
    // This flag directs clients to Inbox controls requiring an opener.
    let conversation = !t.ended && t.exit_status.is_none() && layout.consultations.in_inbox(id);
    // At rest and marked as unread it is told of as an answer nobody read:
    // so every window and phone shows it, also one of before.
    if status == "idle" && !inferred && !t.typed.stopped && layout.unseen(id) && layout.questions.count(id) == 0 {
        status = "done".into();
    }
    let mut facts = wire::Facts { id, title, program, exited: t.exit_status, status, kind, app, message, marks: layout.marks(id), inferred, folder, name, conversation, questions: layout.questions.count(id), question_revision: layout.questions.revision(id), asks_for: String::new(), elsewhere: false, sleep: 0, sleep_says: String::new() };
    if let Some((says, in_chat)) = layout.questions.says(id) {
        says.says.clone_into(&mut facts.asks_for);
        facts.elsewhere = !in_chat;
    }
    if let Some(sleeper) = &t.rest.sleeper {
        sleeper.tell(&mut facts, layout.unseen(id));
    }
    facts
}

/// Whether what a Terminal's records tell is over for the user too: the
/// agent has left its shell, and what it came to was looked at or another
/// runs there by now.
fn left(id: u32, t: &Terminal, layout: &Layout) -> bool {
    layout.gone(id) && t.exit_status.is_none() && (t.typed.agent.is_some() || !layout.unseen(id))
}

/// Whether an agent that is so is cut off in something where its program ends:
/// not by that it only starts, as in a chat that came back.
fn at_work(phase: Option<Phase>, t: &Terminal) -> bool {
    matches!(phase, Some(Phase::Works | Phase::Asks)) && !speaking(t.screen.records()).is_some_and(|record| record.starts || leaves(record).is_some())
}

/// Seconds since 1970, by this computer's clock.
pub fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// What goes on in a Terminal's Agent, as `Facts::attention_status` tells it:
/// none where there is no Agent.
fn phase(id: u32, t: &Terminal, layout: &Layout) -> Option<Phase> {
    if let Some(sleeper) = t.asleep() {
        return Some(sleeper.phase());
    }
    let status = speaks(id, t, layout).map(|record| does(record, t)).or_else(|| layout.inferred(id).map(|(status, _)| status));
    let status = t.rest.unread_beside(status).map(|(unread, _)| *unread).or(status);
    let asks = layout.questions.count(id) > 0;
    if t.exit_status.is_some() {
        return (status.is_some() || asks).then_some(Phase::Ended);
    }
    if left(id, t, layout) && !t.typed.stopped {
        return None;
    }
    if asks {
        return Some(Phase::Asks);
    }
    if t.typed.stopped {
        return Some(Phase::Rests);
    }
    // One that woke is as it was until it tells.
    if let (None, Some(sleeper)) = (status, &t.rest.sleeper) {
        return Some(sleeper.phase());
    }
    Some(match status? {
        vt::Status::Idle | vt::Status::Done => Phase::Rests,
        vt::Status::Working => Phase::Works,
        vt::Status::Blocked => Phase::Asks,
        vt::Status::Error => Phase::Failed,
    })
}

fn status_word(status: vt::Status) -> &'static str {
    match status {
        vt::Status::Idle => "idle",
        vt::Status::Working => "working",
        vt::Status::Blocked => "blocked",
        vt::Status::Done => "done",
        vt::Status::Error => "error",
    }
}

/// The Status of the Agent in a Terminal, if it is one: what its records
/// report, or else what was guessed of it. One that woke is as it was before
/// it slept until it tells more than that it stands at its prompt.
fn agent(id: u32, t: &Terminal, layout: &Layout) -> Option<wire::Agent> {
    let told = reported(id, t, layout);
    let status = speaks(id, t, layout).map(|record| does(record, t));
    if t.exit_status.is_some() || told.is_some() && status != Some(vt::Status::Idle) {
        return told;
    }
    if let Some((status, said)) = t.rest.unread_beside(status) {
        let app = told.map(|told| told.app).or(t.rest.sleeper.as_ref().map(|sleeper| sleeper.agent.word().into())).unwrap_or_default();
        return Some(wire::Agent { id, status: status_word(*status).into(), kind: String::new(), app, message: said.clone(), inferred: false });
    }
    told.or_else(|| {
        let sleeper = t.rest.sleeper.as_ref()?;
        Some(wire::Agent { id, status: "idle".into(), kind: String::new(), app: sleeper.agent.word().into(), message: String::new(), inferred: false })
    })
}

fn reported(id: u32, t: &Terminal, layout: &Layout) -> Option<wire::Agent> {
    let records = t.screen.records();
    let Some(record) = speaks(id, t, layout) else {
        if layout.questions.count(id) != 0 && layout.inferred(id).is_none() {
            return Some(wire::Agent { id, status: "blocked".into(), kind: "question".into(), app: layout.program(id).into(), message: String::new(), inferred: false });
        }
        let (status, asked) = layout.inferred(id)?;
        let (status, message) = (status_word(status).into(), asked.to_owned());
        return Some(wire::Agent { id, status, kind: String::new(), app: String::new(), message, inferred: true });
    };
    let status = status_word(does(record, t));
    let kind = match record.kind {
        Some(vt::Kind::Permission) => "permission",
        Some(vt::Kind::Question) => "question",
        Some(vt::Kind::Auth) => "auth",
        None => "",
    };
    // A child record names its app only when it differs from its parent's.
    let app = record.app.clone().or_else(|| {
        let mut id = record.id.as_str();
        while let Some((parent, _)) = id.rsplit_once('/') {
            id = parent;
            if let Some(app) = records.iter().find(|r| r.id == id).and_then(|r| r.app.clone()) {
                return Some(app);
            }
        }
        records.iter().find(|r| r.id.is_empty() && !record.id.is_empty()).and_then(|r| r.app.clone())
    });
    let mut message = record.msg.clone().or_else(|| record.title.clone()).unwrap_or_default();
    if layout.consultations.latest(id).is_some() {
        let paused = layout.consultations.paused(id).count();
        let queued = layout.consultations.pending_for(id).filter(|t| t.state == crate::consult::State::Queued).count();
        if paused > 0 {
            message += &format!(" · {paused} paused");
        } else if queued > 0 && record.status == vt::Status::Working {
            message += &format!(" · {queued} queued");
        }
    }
    Some(wire::Agent {
        id,
        status: status.into(),
        kind: kind.into(),
        app: app.unwrap_or_default(),
        message,
        inferred: false,
    })
}

/// The environment a program starts with: that of the command that opened
/// it (the Core's own if it sent none), minus what would make the program
/// believe it runs inside another multiplexer or over SSH (Codex, for one,
/// then stops reporting its Status), plus what tells it where it is.
/// Whether the variable `name` belongs to another terminal, which neither
/// Moonship nor its programs carry.
pub fn foreign(name: &str) -> bool {
    const FOREIGN: [&str; 17] = [
        "TMUX", "TMUX_PANE", "STY", "SSH_TTY", "SSH_CONNECTION", "SSH_CLIENT", "WINDOWID", "TERM_SESSION_ID",
        // Another terminal's secret too: the protocol forbids passing it on.
        "OSC7577_TOKEN", "PROGRAM_RESUME_TOKEN",
        // Whose command opened it: what runs there is run for no one else,
        // and a server of Codex's that starts there would keep it for ever.
        codex::THREAD,
        // Said of one process alone, as whose connection it serves.
        crate::apart::ITSELF,
        crate::network::connection::PIN_VAR,
        crate::network::connection::FROM_VAR,
        crate::road::FROM_VAR,
        crate::road::PEER_VAR,
        crate::bridge::PROOF_VAR,
    ];
    // HC_ is herdr-core's: by HC_SCOPE it ends whatever carries it, once
    // the programs it started are gone.
    const FOREIGN_PREFIXES: [&str; 8] = ["ZELLIJ", "HERDR", "HC_", "REX_", "WEZTERM", "KITTY_", "GHOSTTY", "ITERM"];
    FOREIGN.contains(&name) || FOREIGN_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

fn program_env(runtime: &Runtime, exe: &Path, id: u32, opener: &[String], token: Option<&str>) -> Vec<(String, String)> {
    const OURS: [&str; 4] = ["TERM", "COLORTERM", "TERM_PROGRAM", "TERM_PROGRAM_VERSION"];
    let mut base: Vec<(String, String)> = if opener.is_empty() {
        std::env::vars().collect()
    } else {
        opener.iter().filter_map(|pair| pair.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
    };
    crate::projects::ports::take_out(&mut base);
    crate::projects::variables::take_out(&mut base);
    // What keeps the conversation of the Claude Code that asks for this one in
    // its own Terminal is that one's: a shell here may show the list.
    if base.iter().any(|(k, _)| k == "CLAUDECODE") {
        base.retain(|(k, _)| k != claude::background::OFF);
    }
    // What a profile gave the opener's Terminal is that Terminal's: a
    // Helper is given its own, or none.
    let theirs: Vec<String> = base.iter().find(|(k, _)| k == crate::profiles::KEEP).map(|(_, names)| names.split(',').map(str::to_owned).collect()).unwrap_or_default();
    let mut env: Vec<(String, String)> =
        base.into_iter().filter(|(k, _)| !foreign(k) && !OURS.contains(&k.as_str()) && !k.starts_with("MOONSHIP_") && !theirs.contains(k)).collect();
    env.push(("TERM".into(), "xterm-256color".into()));
    env.push(("COLORTERM".into(), "truecolor".into()));
    env.push(("TERM_PROGRAM".into(), "Moonship".into()));
    env.push(("TERM_PROGRAM_VERSION".into(), env!("CARGO_PKG_VERSION").into()));
    // Agents that draw pictures among their lines, where a terminal shows
    // them: Pi asks no terminal and knows those it does by their names;
    // Claude Code has them off here and there. What the person says goes
    // before.
    for (name, value) in [("PI_IMAGE_PROTOCOL", "kitty"), ("CLAUDE_CODE_IMAGE_THUMBNAILS", "1")] {
        if !env.iter().any(|(k, _)| k == name) {
            env.push((name.into(), value.into()));
        }
    }
    env.push(("MOONSHIP_RUNTIME_DIR".into(), runtime.dir.display().to_string()));
    env.push(("MOONSHIP_TERMINAL".into(), id.to_string()));
    env.push(("MOONSHIP_GUIDE".into(), "moonship capabilities --json".into()));
    // What an agent's hook runs to tell Moonship what the agent cannot.
    env.push(("MOONSHIP_EXE".into(), exe.display().to_string()));
    // As Ghostty does: its programs find `moonship` by name, the folder of
    // this binary last on their PATH, unless it is on it already.
    if let Some(dir) = exe.parent().and_then(Path::to_str) {
        match env.iter_mut().find(|(name, _)| name == "PATH") {
            Some((_, path)) if path.split(':').any(|entry| entry == dir) => {}
            Some((_, path)) if !path.is_empty() => *path = format!("{path}:{dir}"),
            Some((_, path)) => *path = dir.into(),
            None => env.push(("PATH".into(), dir.into())),
        }
    }
    if let Some(token) = token {
        env.push(("OSC7577_TOKEN".into(), token.to_owned()));
    }
    // A chat's own program keeps the computer awake as the settings this
    // Core reads say, where they are not the person's own file, as in a
    // test; with the stand-in tests give for what holds, and for the login
    // all this is of.
    for name in ["MOONSHIP_SETTINGS", crate::awake::TOOL, crate::login::STAND_IN] {
        if let Some(value) = std::env::var_os(name).and_then(|value| value.into_string().ok()) {
            env.push((name.into(), value));
        }
    }
    // And a start that waits in its Terminal finds what was ordered, where
    // this Core keeps that elsewhere than its programs would look.
    if let Some(value) = std::env::var_os("MOONSHIP_RESTORE").and_then(|value| value.into_string().ok()) {
        env.push((crate::projects::begin::BESIDE.into(), value));
    }
    env
}

/// Whether the agent in process `pid`, resumed by `argv`, speaks with a
/// server where others can join its conversation.
fn has_server(pid: Pid, argv: &[String]) -> bool {
    codex::resumes(argv) && codex::shares(pid) || antigravity::resumes(argv).is_some() && antigravity::server(pid).is_some()
}

/// How many parents up from process `pid` a Terminal's program `top` is:
/// the most there is if it is none of them.
fn depth_below(pid: Pid, top: Pid) -> u32 {
    let mut at = pid;
    for depth in 0..64 {
        if at == top {
            return depth;
        }
        match sys::process(at) {
            Some(process) if process.parent > 1 => at = process.parent,
            _ => break,
        }
    }
    u32::MAX
}

/// How long a program that told how to resume it is remembered once it
/// ends, as the protocol suggests: a reboot ends programs a moment before
/// it ends the Core, and their records must outlive them.
const GRACE: Duration = Duration::from_secs(2);

/// What an Agent asks before it starts in a folder that is new to it.
/// Nothing else tells that it waits there, with its first message unread.
pub const TRUST_QUESTION: &str = "Asks whether you trust this folder";

/// What an agent's row says of it while its shell holds it stopped.
pub const STOPPED_JOB: &str = "Stopped with Ctrl-Z · type fg";

impl Terminal {
    /// One the Keeper was just asked to open.
    fn opening() -> Terminal {
        Terminal {
            pid: 0,
            cols: COLS,
            rows: ROWS,
            screen: vt::Screen::new(COLS, ROWS),
            repaint: None,
            received: 0,
            checkpointed: 0,
            exit_status: None,
            watchers: Vec::new(),
            viewers: Vec::new(),
            stale: Vec::new(),
            waiters: Vec::new(),
            paused: false,
            ended: false,
            last_checkpoint: 0,
            ticked: 0,
            written: None,
            keyed: None,
            line_at: None,
            typed: Typed::default(),
            rest: sleep::Rest::default(),
            left: None,
            opened: None,
        }
    }

    /// Whether its program reports by itself, was written to, or has had
    /// the time to ask.
    fn began(&self) -> bool {
        !self.screen.records().is_empty() || self.written.is_some() || self.opened.is_none_or(|at| at.elapsed() > Duration::from_secs(60))
    }
}

/// As Claude Code, Codex, Antigravity and Gemini put it; and Claude Code of
/// each repository beside its folder that it is given, at every start.
pub fn asks_for_trust(screen: &vt::Screen) -> bool {
    const WORDS: [&str; 4] = ["trust this folder", "trust the contents of this ", "trust the files in this ", "adding a new directory:"];
    screen.rows().iter().any(|row| {
        let row = row.to_lowercase();
        WORDS.iter().any(|words| row.contains(words))
    })
}

/// The timer that asks the Terminals whether they have gone quiet: no
/// program's pid.
const SETTLE: usize = 0;

/// The timer after which what comes back after a reboot is written again
/// where the disk did not take it, above every process's number; and how
/// long that is.
const KEEP: usize = 1 << 38;
const KEEP_AGAIN: Duration = Duration::from_secs(5);

/// What stands behind a layout for the next Core while `Core::taken` holds. A
/// layout says how long it is, so nothing else can end like this.
const TAKEN: &[u8] = b"taken";

/// The timers that look for what a Terminal shows: the first is this, then
/// one for each Terminal, above every process's number.
const LOOK: usize = 1 << 40;

/// The timers that look whether what an agent left running serves others, one
/// for each Terminal, above all others; and how long after one another.
const SERVED: usize = 1 << 44;
const LISTENS: [Duration; 5] = [Duration::from_millis(700), Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(60)];

/// How long after a Terminal's title or Status changed it is looked for, and
/// again while it isn't found: a session just begun has its name later.
const LOOKS: [Duration; 4] = [Duration::from_millis(250), Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(10)];
/// Less output than this in the second before, and a Terminal is quiet:
/// a spinner or a clock is.
const QUIET: u64 = 4 << 10;
/// The least output owed since a checkpoint that a quiet Terminal is
/// checkpointed for.
pub const SETTLE_OWED: u64 = 64 << 10;

/// The shells, as the kernel names them: one in a Terminal's foreground
/// waits at its prompt, or runs what it was given itself.
pub const SHELLS: [&str; 13] = ["sh", "bash", "zsh", "fish", "dash", "ksh", "mksh", "tcsh", "csh", "nu", "elvish", "xonsh", "pwsh"];

/// Whether what is typed in the Terminal whose own program is `program`
/// reaches the agent whose conversation goes on in process `pid`, titled
/// `title`: the group its pty has in front is that process's. Where the
/// agent's program in the Terminal is known to have `shown` that one, one
/// of Claude Code's in the background, which 2.1.357 gives a terminal of
/// its own, or where that process has none, the group the agent's own
/// program in front leads will do; never where it only has another, as a
/// second `claude` started after Ctrl-Z would get the first one's words.
/// Not so while the agent is stopped, as Ctrl-Z stops it and gives its
/// shell the Terminal, nor while another program has it: words then land on
/// a shell's command line, or in that program.
fn agent_in_front(program: Pid, pid: Pid, title: &str, shown: bool) -> bool {
    let Some(front) = sys::front_group(program) else { return false };
    if sys::in_group(pid, front) {
        return true;
    }
    let elsewhere = shown || sys::process(pid).is_some_and(|process| process.tty.is_none());
    elsewhere && sys::in_group(front, front) && Agent::started_with(&sys::arguments(front)).is_some_and(|agent| agent.title() == title)
}

/// What a shell does that has its Terminal's terminal itself.
#[derive(Clone, Copy, PartialEq)]
enum Shell {
    /// It waits at its prompt.
    AtPrompt,
    /// It waits for this one, an agent that came back: that runs in the
    /// shell's own group, where what is typed to a shell has another.
    Runs(Pid),
}

impl Shell {
    /// Of `program`, process `pid`, a Terminal's own: none where that is no
    /// shell, or where what runs in front of it has the terminal.
    fn of(pid: Pid, program: &sys::Process) -> Option<Shell> {
        let has = program.foreground == pid && SHELLS.contains(&program.name.as_str());
        has.then(|| resume::waited_for(pid).map_or(Shell::AtPrompt, Shell::Runs))
    }
}

/// The program in the foreground of a Terminal whose program is `pid`, and
/// whether closing the Terminal would end work: whatever runs there but the
/// Terminal's own shell. Not knowing, it would.
fn foreground(pid: sys::Pid) -> (String, bool) {
    let Some(program) = sys::process(pid) else { return (String::new(), true) };
    let front = match Shell::of(pid, &program) {
        Some(Shell::AtPrompt) => return (program.name, false),
        Some(Shell::Runs(agent)) => agent,
        None => program.foreground,
    };
    let front = (front > 0).then(|| sys::process(front)).flatten();
    (front.map_or(program.name, |front| front.name), true)
}

/// Whether the program that a Restore brought back in `t` runs, or is about
/// to: the shell behind it takes its place once it ended.
fn goes_on(t: &Terminal) -> bool {
    t.exit_status.is_none() && (t.pid <= 0 || resume::waits(t.pid) || crate::who::is_keeper(t.pid))
}

/// The conversation that stood in Terminal `id` of before a restart and that
/// goes on in a folder which is not there now: its command, that folder, `own`
/// where its program told none, and what the program told.
fn waiting(saved: &Layout, id: u32, own: &str) -> Option<(Vec<String>, String, Resume)> {
    let told = saved.resumes(id).filter(|r| r.uid == sys::uid()).filter_map(|r| Some((r, resume::trusted(&r.argv)?)));
    let (told, command) = told.min_by_key(|(r, _)| (r.depth, std::cmp::Reverse(r.time)))?;
    let place = [&told.cwd, &told.folder].into_iter().find(|folder| !folder.is_empty()).map_or(own, String::as_str);
    (!Path::new(place).is_dir()).then(|| (command, place.to_owned(), told.clone()))
}

/// Resolves a command name the way a shell would, using the program's PATH.
fn find_program(name: &str, env: &[(String, String)]) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name));
    }
    let path = env.iter().find(|(k, _)| k == "PATH").map_or("/usr/bin:/bin", |(_, v)| v.as_str());
    path.split(':').map(|dir| Path::new(dir).join(name)).find(|p| {
        p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

fn found_reply(found: vt::FindCount, count: bool) -> Reply {
    let place = found.found.map(|f| ((f.first.0, f.first.1 as u32), (f.last.0, f.last.1 as u32)));
    Reply::Found { place, count: count.then_some((found.index, found.total)) }
}
