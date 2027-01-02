//! What the `moonship` command and the Core say to each other. Every message
//! travels as one frame: a little-endian `u32` length, then the message.

use crate::layout::Sidebar;
use std::io::{self, Read, Write};

/// The largest frame a client and the Core accept from each other: room for
/// a paste of hundreds of megabytes, the largest request, and far more than
/// the largest reply, a Terminal's history as text (at most
/// `vt::HISTORY_BYTES`) with its screen at its widest, every cell holding
/// the longest cluster (`vt`'s `MAX_COLS`, `MAX_ROWS` and `CLUSTER_MAX`: 64
/// MiB). Larger frames are refused rather than buffered.
pub const MAX_FRAME: usize = 512 << 20;

/// Why a viewer presented a pane. An old client may still size a terminal
/// with Resize, so a follower must register without changing the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presentation {
    Offer = 0,
    Claim = 1,
    Follow = 2,
}

/// The natural grid of a window showing a Terminal, independent of the
/// size another computer may currently be using.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSize {
    pub cols: u16,
    pub rows: u16,
    pub cell: (u16, u16),
    pub colors: vt::Colors,
}

impl WindowSize {
    pub fn write(self, w: &mut Writer) {
        w.u32(u32::from(self.cols) << 16 | u32::from(self.rows));
        w.u32(u32::from(self.cell.0) << 16 | u32::from(self.cell.1));
        let vt::Colors {
            foreground,
            background,
            cursor,
        } = self.colors;
        for [r, g, b] in [foreground, background, cursor] {
            w.u32(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b));
        }
    }

    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let pair = |n: u32| ((n >> 16) as u16, n as u16);
        let (cols, rows) = pair(r.u32()?);
        let cell = pair(r.u32()?);
        let rgb = |n: u32| [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        let colors = vt::Colors {
            foreground: rgb(r.u32()?),
            background: rgb(r.u32()?),
            cursor: rgb(r.u32()?),
        };
        (cols != 0 && rows != 0 && cell.0 != 0 && cell.1 != 0).then_some(Self {
            cols: cols.min(vt::MAX_COLS),
            rows: rows.min(vt::MAX_ROWS),
            cell,
            colors,
        })
    }

    pub fn resize(self, id: u32) -> Request {
        Request::Resize {
            id,
            cols: self.cols,
            rows: self.rows,
            cell: Some(self.cell),
            colors: Some(self.colors),
        }
    }
}

/// How every refusal of a `WriteFor` whose agent is not in front ends.
pub const BEHIND: &str = " is stopped or behind another program: bring it to the front and try again.";

/// A `WriteFor` whose conversation is not the one the Terminal tells of.
pub const ELSEWHERE: &str = "The Terminal shows something else now.";

/// The `kind` of a Terminal's Status in `Reply::Talk` while its Claude Code
/// shows its list of sessions, or what comes after it is not known yet: the
/// conversation told is the one it goes back to, and its Status what that one
/// does in the background (0.49). What is typed for it brings it to the front
/// first.
pub const LISTED: &str = "listed";

/// A write of the connection that had a Terminal's gate shut, which the Core
/// opened by itself since (`Request::Gate`): it would land among what others
/// type.
pub const OPENED: &str = "The gate of the Terminal is open again.";

/// Why nobody can shut the gate of a Terminal right now: another has it shut,
/// what was kept by it still goes on, or what was typed last does not show
/// yet. It is asked again a moment later.
pub const TAKEN: &str = "Something else is typed in the Terminal now.";

/// Why words for `agent`, a title such as Claude Code, are not typed in
/// Terminal `id`: it is stopped, as Ctrl-Z stops it, or another program has
/// the Terminal in front.
pub fn behind(agent: &str, id: u32) -> String {
    format!("{agent} in Terminal {id}{BEHIND}")
}

/// What a message that waits for the agent in Terminal `id` to be in front
/// again says: it is tried again by itself, so the person is not asked to.
pub fn held(agent: &str, id: u32) -> String {
    format!("{agent} in Terminal {id} is stopped or behind another program. It is typed once {agent} is in front again.")
}

/// One that has more answers than one, or lets the other end ask something over
/// its connection as well, is to be named in `bridge::mux` too (`Kind`). Any
/// other is handed on between two answers where a link gives its place to the
/// next, and what the other end kept of it is gone then.
#[derive(Debug, PartialEq)]
pub enum Request {
    /// The App checks the kernel-reported peer of its browser socket
    /// against the live program that owns this Terminal.
    Owner { pid: u32 },
    /// Open a Terminal running `argv` in `cwd`.
    /// `env` is the opening command's environment, as `KEY=value`.
    Open { argv: Vec<String>, cwd: String, env: Vec<String> },
    /// Independent tab at a selected workspace. The folder is a guard
    /// against a stale selection, never a fallback launch location.
    WorkspaceProgram { workspace: String, argv: Vec<String>, cwd: String, env: Vec<String> },
    /// Open under a specific Terminal. The App asks to see it at once,
    /// in its opener's folder. A command keeps its folder and the focus.
    Helper { parent: u32, argv: Vec<String>, cwd: String, env: Vec<String>, focus: bool },
    /// The visible rows of a Terminal's screen, after every row that has
    /// scrolled off its top if `history` is set.
    Read { id: u32, history: bool },
    /// Input for a Terminal's program, as if typed.
    Write { id: u32, bytes: Vec<u8> },
    /// End every Terminal and the Core.
    Shutdown,
    /// Hand every Terminal over to the binary now at the Core's path.
    Handoff,
    /// Every byte the Terminal's program writes from now on, until it is
    /// done writing.
    Watch { id: u32 },
    /// The way the Terminal's program exits, once it has.
    Wait { id: u32 },
    /// A new size for a Terminal, in columns and rows; from a window, the
    /// size of its cells in pixels, width and height, and the colors it
    /// draws with, which the command line does not know: it keeps those
    /// known.
    Resize { id: u32, cols: u16, rows: u16, cell: Option<(u16, u16)>, colors: Option<vt::Colors> },
    /// On the window's persistent request stream. Claim on interaction,
    /// offer on reconnect, withdraw when the Pane leaves the window.
    Present {
        id: u32,
        size: Option<WindowSize>,
        intent: Presentation,
    },
    /// The Terminal's screen as it is, then every byte its program writes
    /// and every resize, in order, until it is done writing.
    Attach { id: u32 },
    /// Live Agents only, without the text of any Terminal.
    Directory,
    /// The calling program's local hook. Never forwarded by a Bridge.
    QuestionEvent { id: u32, event: crate::questions::Event },
    /// Dismiss a particular set of reminders without sending any input.
    DismissQuestions { id: u32, revision: u64 },
    /// A directory including supplemental questions for interactive agents.
    Activity,
    /// Query the running binary and the authority of this socket's peer.
    Capabilities,
    /// Local stdio clients must remain in the exact turn that launched
    /// them. Tool requests never cross a remote Bridge.
    ToolContext { turn: String },
    ToolFolder { terminal: u32, turn: String },
    AgentTab(crate::launch::Tab),
    ToolCall { terminal: u32, turn: String, call: crate::consult::Call },
    Programs,
    /// A dedicated stream answered by the Bridge host, outside the Core.
    Models { agent: String },
    /// One Git review operation. Only the host resolves paths.
    Review(crate::review::Call),
    /// A worktree listing or a launch, scoped to the selected terminal.
    Workspace(crate::review::workspaces::Call),
    /// Projects on the host, one operation per connection.
    Projects(crate::projects::Call),
    /// Project-relative files for a Terminal. Served only on a fresh stream.
    Document(Box<crate::review::files::Call>),
    /// Two-phase commit of the staged Git index, handled only by the host.
    Record(Box<crate::review::record::Call>),
    /// Bridge-only. The viewer can select a previously listed service, never an address.
    DevelopmentServers,
    Preview { service: [u8; 16] },
    /// Bridge-only, on a fresh stream: the chat of Terminal `id`, its own
    /// socket's lines passed through both ways from here on.
    /// `inside`: the caller speaks for a program in one of its computer's
    /// Terminals, as the first hop found; the chat then lets it read, send
    /// and stop only.
    Chat { id: u32, inside: bool },
    /// Go on with the conversation of the agent in Terminal `id` as a chat:
    /// a new Tab in its place, from the resume command the agent reported,
    /// once the agent there is gone. Answered `Opened`.
    AsChat { id: u32 },
    /// The Claude Code conversation in Terminal `id` and the Terminal's
    /// Status, for a follower that shows it as a chat. Answered `Talk`.
    Talk { id: u32 },
    /// The agents as they were set up on this computer, as JSON; `words`
    /// change one first, as the command `moonship profiles` takes them.
    Profiles { words: Vec<String> },
    /// What runs a profile's agent here: its agent, its program and what
    /// its environment adds, a line each. For this computer's own clients.
    Runs { profile: String },
    /// What the plan of a profile's account has left, as JSON with the time
    /// it was read: `fresh` reads it anew whatever is kept.
    Usage { profile: String, fresh: bool },
    /// The version of a profile's agent installed, the newest the way it
    /// was installed brings and what brings it, as JSON with the time it
    /// was read: `fresh` reads it anew whatever is kept. Sent only to a
    /// computer that tells `profiles::VERSIONS`: one of before ends the
    /// talk at it.
    Versions { profile: String, fresh: bool },
    /// parity (0.29): what program `pid` in Terminal `id`, the agent its
    /// chat runs there in its own form, last told of how to resume it,
    /// asked by that chat's own program alone. Answered `Text`: when it told
    /// it, in seconds since 1970 by its own clock, then its command, a line
    /// each; "clear" where it took that back; nothing where it told
    /// nothing, or to any other caller; "waiting" while the chat's report
    /// with `mark` (not 0) was not heard yet. With `pid` 0 (0.42.2) for how
    /// long nobody typed in that Terminal, as far back as this Core knows:
    /// "still" and the milliseconds; one of before answers nothing. A Core
    /// of before 0.29 answers `Failed`.
    Held { id: u32, pid: u32, mark: u64 },
    /// Input for the agent of the conversation in Terminal `id`, process
    /// `pid`, as if typed: written only while its process group has the
    /// Terminal in front, as a follower types words for it. Refused
    /// otherwise, with words that end in `BEHIND`: what would be typed then
    /// lands on its shell's command line, or in another program.
    WriteFor { id: u32, pid: i32, bytes: Vec<u8> },
    /// The gate of Terminal `id`, whose agent is process `pid`, `shut` by
    /// this connection or opened by it again. While it is shut only what
    /// this connection writes goes in: what anyone else writes is taken,
    /// kept in its order and passed on once the gate is open. Refused as a
    /// `WriteFor` is, and while another connection has it shut. The Core
    /// opens it by itself (`core::gate`), and writes nothing more for this
    /// connection then until it has said that it is open. A Core of before
    /// answers `Failed`.
    Gate { id: u32, pid: i32, shut: bool },
    /// The Codex in process `pid` of Terminal `id` shows conversation
    /// `session` now, which works in `folder`: its chat had it open that
    /// one, and knows it from Codex's server. Codex itself tells it only
    /// once something was said there, or not at all, where it was started
    /// with options of its own. Or the Pi there does, from its extension:
    /// it, too, tells of one once something was said. A Core of before
    /// answers `Failed`.
    Shows { id: u32, pid: i32, session: String, folder: String },
    /// Who process `pid` is, as this computer's Core places it: asked by
    /// a Bridge of this computer for the peer of its own socket, before a
    /// request only a person makes goes to another computer. Answered
    /// `Text`, as `who::Who::word` says it; never over a Bridge. A Core of
    /// before 0.29 answers `Failed`.
    Who { pid: u32 },
    /// The version of Moonship this Core runs, answered `Text`: asked by
    /// this computer's App as it starts, which hands the Core off to its
    /// own file where the Core is older (`forward`). A Core of before 0.29
    /// answers `Failed`.
    CoreVersion,
    /// Talking, heard on this computer for another (0.30): `offers` (who
    /// hears here, as JSON), `hear SERVICE MODEL LANGUAGE` with a WAV,
    /// `models SERVICE`, `key set SERVICE` with the key, `key remove
    /// SERVICE`; answered `Text`. The bridge at this end answers it, beside
    /// the Core; a Moonship of before 0.30 answers `Failed`.
    Voice { words: Vec<String>, payload: Vec<u8> },
    /// This computer's browser (ADR-0073). A program in a Terminal
    /// asks `do TERMINAL ARGS…`, the words of `moonship browser`, and is
    /// answered in `Output` with `Exited` after them, or `Failed`. A window
    /// keeps one connection, begun with `window RUN DEVICE NAME`, and tells on
    /// it what the browser of this computer has there; it is asked on it by
    /// `Reply::Browser` (`core::pages`). A Core of before answers `Failed`.
    Browser { words: Vec<String>, payload: Vec<u8> },
    Consult(crate::consult::Call),
    LegacyConsult(crate::consult::Call),
    /// The Status of every Agent.
    Status,
    /// The rows of a Terminal from row `top` on, as many as its screen
    /// has, history rows numbered as `vt::Screen::history_total` says.
    Scrollback { id: u32, top: u64 },
    /// What the program in Terminal `id`, which scrolls by itself, would
    /// show on a screen of `rows` rows: what is on its own, and what is above
    /// that (0.54, `core::above`). Answered `Above`; or `Failed`, by one of
    /// before too, and what is above comes as the wheel is turned.
    Above { id: u32, rows: u16 },
    /// Where every Terminal sits.
    Layout,
    /// Make Terminal `id` a Pane on a side of `target`: 0 left, 1 right,
    /// 2 up, 3 down.
    Join { id: u32, target: u32, side: u32 },
    /// Make Terminal `id` a Tab at position `at` of the Sidebar, counted
    /// from 1, or with 0 right after the Split it leaves.
    Tab { id: u32, at: u32 },
    /// Move the Tab or the Split Terminal `id` is in to position `at`.
    Move { id: u32, at: u32 },
    Pin { id: u32, pinned: bool },
    /// Close Terminal `id`, hanging its program up, and with `helpers`
    /// the Terminals it opened too.
    Close { id: u32, helpers: bool },
    /// Close only Helpers the user agreed to close, still under this Terminal.
    CloseWith { id: u32, helpers: Vec<u32> },
    /// The Main area shows Terminal `id`, and the user looks at it.
    Focus { id: u32 },
    /// Put the divider on a side of Terminal `id`'s Pane (0 left, 1 right,
    /// 2 up, 3 down) `at` millionths of the way across the row or column it
    /// divides.
    Divide { id: u32, side: u32, at: u32 },
    /// Tell Terminal `id`'s program that keys go to it, or no longer do, if
    /// it asked to be told (mode 1004).
    Focused { id: u32, focused: bool },
    /// The program in the foreground of Terminal `id`, and whether closing
    /// the Terminal would end work.
    Foreground { id: u32 },
    /// What the Sidebar shows, then each change as it comes: a `Sidebar`,
    /// then `Facts` for each Terminal, then either again whenever it
    /// changes. A follower that falls behind hears the latest, not every
    /// change it missed.
    Sidebar,
    /// Bring back the Terminals of before a reboot, each running `argv` in
    /// its folder, or in `cwd` if that is gone, with `env`, the asking
    /// command's environment: once, the first time anyone asks.
    Restore { argv: Vec<String>, cwd: String, env: Vec<String> },
    /// What a program in Terminal `id` would tell it by OSC 7577, from a
    /// program that cannot write to it: the body, signature and all.
    Report { id: u32, body: Vec<u8> },
    /// Where `text` is written in Terminal `id`'s history and the screen it
    /// shows nearest row `row`, column `col`, rows numbered as `Scrollback`
    /// numbers them: the last place that starts before it if `backwards`,
    /// else the first that starts at or after it (`vt::Screen::find`).
    /// With `count`, also counts every matching place and numbers this one
    /// from the newest.
    Find { id: u32, text: String, row: u64, col: u32, backwards: bool, count: bool },
    /// Forget Terminal `id`'s history, as ⌘K asks, and blank the rows above
    /// its cursor: a shell at its prompt is told to draw its screen anew.
    Clear { id: u32 },
    /// Open a Terminal running `argv` in the folder Terminal `id`'s program
    /// works in, or in `cwd` if that is not known, as a Pane on a side of
    /// it (as `Join` numbers sides), and look at it if `focus` is set:
    /// answered `Opened`. One not looked at has its side's number and 4,
    /// which a Core of before 0.42 refuses as no side.
    Beside { id: u32, side: u32, argv: Vec<String>, cwd: String, env: Vec<String>, focus: bool },
    /// The text of Terminal `id`'s history and screen, as Select All copies
    /// it (`vt::Screen::all_text`): answered `Text`.
    Text { id: u32 },
    /// Name Terminal `id` in the Sidebar, in place of its title; an empty
    /// name gives the title back: answered `Done`.
    Rename { id: u32, name: String },
    /// Give every part of each row and column of Terminal `id`'s Split the
    /// same share, as Ghostty's Equalize Splits: answered `Done`.
    Balance { id: u32 },
    /// Move the cursor from (row, column) as many times as `count` says.
    /// Rows are numbered as Scrollback numbers them. Only a jump to a
    /// character uses `text`. Answered `Moved`.
    CopyMove { id: u32, from: (u64, u32), motion: vt::Motion, count: u32, text: String },
    /// What lies between the ends of a selection in Terminal `id`, both
    /// ends included, in the shape selected. Answered `Text`.
    CopyText { id: u32, a: (u64, u32), b: (u64, u32), shape: vt::Shape },
    /// Find `text` past the cursor on the active screen and in its history,
    /// going round once from the other end. Answered `Found`.
    CopyFind { id: u32, from: (u64, u32), text: String, backwards: bool },
    /// What a person does to the rows of the list and to the
    /// notifications, in the words of `moonship list` (0.29): `done ROW
    /// WHY`, `snooze ROW UNTIL`, `archive ROW`, `restore ROW`, `mute
    /// WORKSPACE on|off`, `notify KIND TITLE …`, `notifications`, `read
    /// NUMBER|all`, `unread NUMBER`, `rows`, and `seen TERMINAL` (0.40), of
    /// a window `seen TERMINAL alone` (0.41.1). Answered `Text`, JSON, or
    /// `Failed`; a Core before 0.29 does not read it and answers `Failed`, as
    /// one before does to each of the later words. `worked MILLISECONDS` asks
    /// which agents worked in a Terminal since then, and where, for a chat
    /// whose turn ends. `wrote TERMINAL` (0.50) says that a person wrote in
    /// that chat: its own program does, for its own Terminal.
    List(Vec<String>),
    /// The updates and installs of agents this computer keeps (ADR 0069), in
    /// words: `list`; `start ENTRY…`, each as `updates::Entry::asked` writes
    /// it; of one by its number `now`, `out`, `show`, `again` and `away`,
    /// the last without a number of all that are over; and from the program
    /// that runs one, `told`, `mode` and `ended`. Answered `Text`, JSON,
    /// `Opened` where a Terminal is shown, or `Failed`, as by a Core that
    /// does not read it.
    Updates(Vec<String>),
    /// How Moonship is set up in the agents of this computer, and what a
    /// person says of it (ADR 0072), in words: `status`; `yes`, `yes later`
    /// and `no`; `joins`, a yes that was said for whichever computer comes;
    /// `put ID`; `keep PATH` and `use PATH` of a file that was changed;
    /// `away`; `heard ID`, of an account of Codex whose chat said that it
    /// asks; `others …`, what this computer's windows are to say to the
    /// others; and `look`, which only has it looked at anew. Answered
    /// `Text`, JSON, once it is done, or `Failed`. One of before does not
    /// read it and ends the talk.
    Setup(Vec<String>),
    /// Speech heard with a Whisper model on the computer asked (0.30):
    /// `models`, `download ID`, `stop ID`, `delete ID`, `unload`, answered
    /// `Text` (JSON) or `Failed`; or `listen ID LANGUAGE TRANSLATE`, which
    /// makes the stream a hearing (`HearSound`). Served by a bridge's host,
    /// never by a Core; one before 0.30 answers `Failed`.
    Hear(Vec<String>),
    /// Sound for a hearing: float32 little-endian samples at 16 kHz, one
    /// channel, at most 1 MiB; none is the stop.
    HearSound(Vec<u8>),
    /// The simulators and emulators of the computer asked (0.61). With `look`,
    /// what there is of them by a look at files, answered `Text`, JSON
    /// (`devices::glance`). Else `Done`, and from there on the stream is that
    /// of `moonship devices keep` there; or `Failed`. Served by a bridge's
    /// host, never by a Core.
    Devices { look: bool },
    /// What the Core knows of the conversation in Terminal `id` that its
    /// agent does not tell in it (0.52), for the program that shows it as a
    /// chat: with no words, `Text` with `{"waits":[…]}`, what the person is to
    /// do elsewhere; `stands ID`, how that signal stands (`open`, `done`,
    /// `resolved`, `unknown`); `done ID`, that they did it.
    Around { id: u32, words: Vec<String> },
    /// Begin the far end of a Bridge on this very connection, in the login
    /// this Core is of (0.41.1, ADR-0067): asked by the one that began in the
    /// background of a Mac, which carries bytes from then on. `told` is what
    /// it knows of who connects, as `NAME=value` (`bridge::carry::told`).
    /// Answered by that far end's greeting, or `Failed`, as by a Core before
    /// 0.41.1. A person's alone.
    FarEnd { told: Vec<String> },
    /// The computers and phones that are connected with this one (ADR 0071).
    /// `through ID NAME [WHAT [PORT]]` makes this very connection the way of
    /// phone ID to the computer saved as NAME, as `FarEnd` does with a far
    /// end: asked by the one that sshd began in the background of a Mac, and
    /// answered in that way's own words (`bridge::through`), or `Failed`. A
    /// person's alone.
    Network(Vec<String>),
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    Opened { id: u32 },
    /// The live Terminal whose program is the process or an ancestor.
    Owner { id: u32 },
    Screen { rows: Vec<String> },
    Done,
    Failed { reason: String },
    /// A Watch has begun: no byte written from here on will be missed.
    Watching,
    Output { bytes: Vec<u8> },
    /// The program has exited; `status` is its wait status, as `waitpid`
    /// reports it.
    Exited { status: i32 },
    /// An Attach starts, or starts over: a new screen of this size, brought
    /// to the Terminal's by the `len` bytes of the `Output` that follow.
    Attached { cols: u16, rows: u16, len: u64 },
    Directory(Vec<crate::directory::Live>),
    Activity(Vec<crate::directory::Live>),
    Capabilities(crate::capabilities::Context),
    Turns(Vec<crate::consult::Turn>),
    /// Private Core to host. A Bridge receives only the completed JSON.
    ProjectSnapshot(crate::projects::Snapshot),
    /// Every Agent, by Terminal id.
    Agents { agents: Vec<Agent> },
    /// Rows from `top` on (`top` kept between the oldest row the history
    /// keeps, `start`, and the screen's first, `end`), as bytes that draw
    /// them on a fresh screen of the Terminal's size.
    Scrollback { top: u64, start: u64, end: u64, bytes: Vec<u8> },
    /// The rows a program shows on a screen of this size, as bytes that draw
    /// them on a fresh one.
    Above { cols: u16, rows: u16, bytes: Vec<u8> },
    /// Follows `Attached`: the number the screen's first row has, as the
    /// history counts rows. Viewers that do not know it ignore it.
    Numbered { first: u64 },
    /// What the Sidebar shows. Its fields only ever grow at its end, so
    /// that a reader on an older version reads what it knows.
    Sidebar(Box<Sidebar>),
    /// What the Sidebar shows of a Terminal, grown the same way.
    Facts(Facts),
    /// The program in a Terminal's foreground, by name (empty once the
    /// Terminal's program has exited); and whether closing the Terminal
    /// would end work: anything but its shell waiting at its prompt.
    Foreground { name: String, busy: bool },
    /// The Terminals brought back, in the order the Sidebar shows them.
    Restored { ids: Vec<u32> },
    /// Where text asked for is, by its first and last cells as (row,
    /// column); none if it is nowhere further. With `count`, which match
    /// it is (from 1, the newest, or 0 when `place` is None) and how many
    /// matches there are in all.
    Found { place: Option<((u64, u32), (u64, u32))>, count: Option<(u32, u32)> },
    Text { text: String },
    /// Copy mode's cursor, and the oldest row still kept.
    Moved { at: (u64, u32), start: u64 },
    /// A Terminal's Claude Code conversation: its session, folder and
    /// process, and the Terminal's Status, its kind and message.
    /// `reports`: how many Status reports the Terminal has made, so that
    /// one ask is told from the next. `keys`: how often something was typed
    /// into it, so that its prompt is looked at only then. `cut`: the agent was
    /// at work as every program here ended, and has not gone on since. Of an
    /// agent asleep the process is 0,
    /// the Status one of `asleep::TALK_ASLEEP` and its like, `kind` the file
    /// its whole conversation is kept in, and `message` why it did not wake.
    Talk { session: String, folder: String, pid: i32, status: String, kind: String, message: String, reports: u64, agent: String, keys: u64, cut: bool },
    /// To a window that keeps a connection with `Request::Browser`: what an
    /// agent here asks of a page it shows, and which pages others show.
    Browser { words: Vec<String>, payload: Vec<u8> },
}

/// What the Sidebar shows of a Terminal: its title, the program it was
/// opened to run, how that exited, what its Agent reports, as words, and how
/// many times the Agent came to need the user.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Facts {
    pub id: u32,
    pub title: String,
    /// Names the Terminal until its program gives it a title; empty if not
    /// known.
    pub program: String,
    /// The program's wait status, once it has exited.
    pub exited: Option<i32>,
    /// idle, working, blocked, done or error; empty for a program that is
    /// no Agent.
    pub status: String,
    /// What a Blocked Agent waits for: permission, question or auth; or empty.
    pub kind: String,
    pub app: String,
    pub message: String,
    /// It only rises: the App sounds whenever it does.
    pub marks: u64,
    /// The Status was guessed, not reported.
    pub inferred: bool,
    /// The folder the Terminal's program was last seen working in, a path
    /// from the root; empty if not known.
    pub folder: String,
    /// The name the user gave the Terminal, shown in place of its title;
    /// empty if none.
    pub name: String,
    pub conversation: bool,
    /// Outstanding non-blocking prompts. Distinct from the OSC 7501 state.
    pub questions: u32,
    pub question_revision: u64,
    /// What the newest of them says that it is for, where it says so; and
    /// whether the person is to do that elsewhere, not to answer it here.
    pub asks_for: String,
    pub elsewhere: bool,
    /// How its agent stands with sleep: 0 where there is no such thing, or
    /// one of `asleep::CAN` and those after it.
    pub sleep: u32,
    /// What is said with that: what a sleeper said last, or why one did not
    /// wake or is not to be put to sleep now.
    pub sleep_says: String,
}

impl Facts {
    /// Interactive programs can wait for input while continuing to work.
    /// Keep their own status intact for clients that track both signals.
    pub fn attention_status(&self) -> &str {
        if self.questions > 0 && self.exited.is_none() { "blocked" } else { &self.status }
    }

    pub fn attention_kind(&self) -> &str {
        if self.status == "blocked" && matches!(self.kind.as_str(), "permission" | "auth") {
            &self.kind
        } else if self.questions > 0 && self.exited.is_none() {
            if self.elsewhere { "waits" } else { "question" }
        } else { &self.kind }
    }

    /// What is said of the attention it needs: what its question says that it
    /// is for, else what its agent last said.
    pub fn attention_message(&self) -> &str {
        let of_a_question = matches!(self.attention_kind(), "waits" | "question") && !self.asks_for.is_empty();
        if of_a_question && self.status != "blocked" { &self.asks_for } else { &self.message }
    }

    /// What the Agent here calls itself, by the name of its program: Claude
    /// Code tells a longer one. Empty if it tells none.
    pub fn app(&self) -> &str {
        if self.app == "claude-code" { "claude" } else { &self.app }
    }

    /// The same, or else what the Terminal was opened to run, which may be
    /// no agent.
    pub fn agent(&self) -> &str {
        if self.app.is_empty() { &self.program } else { self.app() }
    }

    /// A phone of before refuses a `questions` of none, and the connection
    /// with it, so nothing can stand behind it. How its agent stands with
    /// sleep is told where every reader of before passes by: as the exit
    /// status of a program that has not exited, and its words as the `kind`,
    /// which is read of a Blocked Agent alone. That one is awake because it
    /// asks, and needs no words.
    fn write(&self, w: &mut Writer) {
        w.u32(self.id).str(&self.title).str(&self.program);
        w.u32(u32::from(self.exited.is_some())).u32(self.exited.map_or(self.sleep, |status| status as u32));
        let kind = if self.sleep > 0 && self.status != "blocked" { &self.sleep_says } else { &self.kind };
        w.str(&self.status).str(kind).str(&self.app).str(&self.message).u64(self.marks);
        w.u32(u32::from(self.inferred));
        w.str(&self.folder);
        w.str(&self.name);
        if self.conversation || self.questions > 0 { w.u32(self.conversation.into()); }
        if self.questions > 0 { w.u32(self.questions).u64(self.question_revision); }
        // Every reader of before leaves what stands behind those unread.
        if self.questions > 0 && !self.asks_for.is_empty() { w.u32(self.elsewhere.into()).str(&self.asks_for); }
    }

    /// Reads the fields this version knows, and leaves the rest unread.
    fn read(r: &mut Reader) -> Option<Facts> {
        let (id, title, program) = (r.u32()?, r.str()?, r.str()?);
        let (exited, code) = (r.u32()? != 0, r.u32()?);
        let (status, mut kind) = (r.str()?, r.str()?);
        let sleep = if exited { 0 } else { code };
        let sleep_says = match sleep {
            0 => String::new(),
            _ if status == "blocked" => crate::asleep::ASKS.to_owned(),
            _ => std::mem::take(&mut kind),
        };
        Some(Facts {
            id,
            title,
            program,
            exited: exited.then_some(code as i32),
            status,
            kind,
            app: r.str()?,
            message: r.str()?,
            marks: r.u64()?,
            // An older Core guessed nothing, told no folder, and names
            // nothing.
            inferred: r.u32().is_some_and(|inferred| inferred != 0),
            folder: r.str().unwrap_or_default(),
            name: r.str().unwrap_or_default(),
            conversation: r.u32() == Some(1),
            questions: r.u32().unwrap_or_default(),
            question_revision: r.u64().unwrap_or_default(),
            elsewhere: r.u32() == Some(1),
            asks_for: r.str().unwrap_or_default(),
            sleep,
            sleep_says,
        })
    }

    /// Whether its agent is a job its shell holds stopped, as Ctrl-Z leaves
    /// one, until `fg` brings it back (0.29): it is there, and takes no words.
    pub fn stopped(&self) -> bool {
        self.exited.is_none() && self.status == "idle" && self.message == crate::core::STOPPED_JOB
    }
}

/// What an Agent reports, as words, so that an older command reads what a
/// newer Core says.
#[derive(Debug, PartialEq)]
pub struct Agent {
    pub id: u32,
    /// idle, working, blocked, done or error.
    pub status: String,
    /// What a Blocked Agent waits for: permission, question or auth; or empty.
    pub kind: String,
    pub app: String,
    pub message: String,
    /// The Status was guessed, not reported.
    pub inferred: bool,
}

// Positions in these lists are wire tags. Add new ones only at the end.
const MOTIONS: &[vt::Motion] = {
    use vt::Motion::*;
    &[
        Stay, Left, Right, Up, Down, WordForward, WordBackward, WordEnd, BigWordForward, BigWordBackward, BigWordEnd,
        LineStart, FirstNonBlank, LineEnd, HistoryTop, HistoryBottom, ParagraphBackward, ParagraphForward,
        Char { forward: true, till: false }, Char { forward: false, till: false }, Char { forward: true, till: true }, Char { forward: false, till: true },
    ]
};
const SHAPES: &[vt::Shape] = &[vt::Shape::Cells, vt::Shape::Rows, vt::Shape::Block];

impl Request {
    pub const WRITE_TAG: u8 = 4;
    pub const WATCH_TAG: u8 = 6;
    pub const ATTACH_TAG: u8 = 9;
    pub const SIDEBAR_TAG: u8 = 19;
    pub const PRESENT_TAG: u8 = 42;
    pub const SERVERS_TAG: u8 = 43;
    pub const PREVIEW_TAG: u8 = 44;
    pub const REVIEW_TAG: u8 = 45;
    pub const WORKSPACE_TAG: u8 = 46;
    pub const DOCUMENT_TAG: u8 = 47;
    pub const PROJECTS_TAG: u8 = 56;
    pub const RECORD_TAG: u8 = 57;
    pub const CHAT_TAG: u8 = 59;
    pub const AS_CHAT_TAG: u8 = 60;
    pub const TALK_TAG: u8 = 61;
    pub const PROFILES_TAG: u8 = 62;
    pub const RUNS_TAG: u8 = 63;
    pub const USAGE_TAG: u8 = 64;
    pub const VERSIONS_TAG: u8 = 65;
    pub const HELD_TAG: u8 = 66;
    pub const LIST_TAG: u8 = 130;
    pub const UPDATES_TAG: u8 = 131;
    pub const SETUP_TAG: u8 = 132;
    pub const WRITE_FOR_TAG: u8 = 67;
    pub const WHO_TAG: u8 = 68;
    pub const CORE_VERSION_TAG: u8 = 69;
    pub const GATE_TAG: u8 = 70;
    pub const SHOWS_TAG: u8 = 71;
    pub const FAR_END_TAG: u8 = 72;
    pub const NETWORK_TAG: u8 = 73;
    pub const VOICE_TAG: u8 = 75;
    pub const BROWSER_TAG: u8 = 76;
    pub const ABOVE_TAG: u8 = 77;
    pub const DEVICES_TAG: u8 = 78;
    pub const HEAR_TAG: u8 = 140;
    pub const HEAR_SOUND_TAG: u8 = 141;
    pub const AROUND_TAG: u8 = 150;

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            Request::Helper { parent, argv, cwd, env, focus } => w.tag(34).u32(*parent).strs(argv).str(cwd).strs(env).u32(u32::from(*focus)),
            Request::Open { argv, cwd, env } => w.tag(1).strs(argv).str(cwd).strs(env),
            Request::WorkspaceProgram { workspace, argv, cwd, env } => w.tag(58).str(workspace).strs(argv).str(cwd).strs(env),
            Request::Read { id, history } => w.tag(2).u32(*id).u32(u32::from(*history)),
            Request::Shutdown => w.tag(3),
            Request::Write { id, bytes } => w.tag(Self::WRITE_TAG).u32(*id).bytes(bytes),
            Request::Handoff => w.tag(5),
            Request::Owner { pid } => w.tag(36).u32(*pid),
            Request::Watch { id } => w.tag(Self::WATCH_TAG).u32(*id),
            Request::Wait { id } => w.tag(7).u32(*id),
            Request::Resize { id, cols, rows, cell, colors } => {
                w.tag(8).u32(*id).u32(u32::from(*cols) << 16 | u32::from(*rows));
                // Last, and only when told, so that a Core of before reads a
                // resize from the command line; the colors only after a size
                // of cells.
                if let Some((width, height)) = cell {
                    w.u32(u32::from(*width) << 16 | u32::from(*height));
                    if let Some(vt::Colors { foreground, background, cursor }) = colors {
                        for [r, g, b] in [foreground, background, cursor] {
                            w.u32(u32::from(*r) << 16 | u32::from(*g) << 8 | u32::from(*b));
                        }
                    }
                }
                &mut w
            }
            Request::Attach { id } => w.tag(Self::ATTACH_TAG).u32(*id),
            Request::Directory => w.tag(37),
            Request::QuestionEvent { id, event } => { event.write(w.tag(48).u32(*id)); &mut w }
            Request::DismissQuestions { id, revision } => w.tag(49).u32(*id).u64(*revision),
            Request::Activity => w.tag(50),
            Request::Capabilities => w.tag(51),
            Request::ToolContext { turn } => w.tag(52).str(turn),
            Request::ToolFolder { terminal, turn } => w.tag(55).u32(*terminal).str(turn),
            Request::AgentTab(tab) => { tab.write(w.tag(54)); &mut w }
            Request::ToolCall { terminal, turn, call } => { call.write(w.tag(53).u32(*terminal).str(turn)); &mut w }
            Request::LegacyConsult(call) => { call.write(w.tag(38)); &mut w }
            Request::Programs => w.tag(39),
            Request::Models { agent } => w.tag(41).str(agent),
            Request::Review(call) => { call.write(w.tag(Self::REVIEW_TAG)); &mut w }
            Request::Projects(call) => w.tag(Self::PROJECTS_TAG).strs(&call.0),
            Request::Workspace(call) => { call.write(w.tag(Self::WORKSPACE_TAG)); &mut w }
            Request::Record(call) => { call.write(w.tag(Self::RECORD_TAG)); &mut w }
            Request::Document(call) => { call.write(w.tag(Self::DOCUMENT_TAG)); &mut w }
            Request::DevelopmentServers => w.tag(Self::SERVERS_TAG),
            Request::Preview { service } => w.tag(Self::PREVIEW_TAG).bytes(service),
            Request::Chat { id, inside } => w.tag(Self::CHAT_TAG).u32(*id).u32(u32::from(*inside)),
            Request::AsChat { id } => w.tag(Self::AS_CHAT_TAG).u32(*id),
            Request::Talk { id } => w.tag(Self::TALK_TAG).u32(*id),
            Request::Profiles { words } => w.tag(Self::PROFILES_TAG).strs(words),
            Request::Runs { profile } => w.tag(Self::RUNS_TAG).str(profile),
            Request::Usage { profile, fresh } => w.tag(Self::USAGE_TAG).str(profile).u32(u32::from(*fresh)),
            Request::Versions { profile, fresh } => w.tag(Self::VERSIONS_TAG).str(profile).u32(u32::from(*fresh)),
            Request::Held { id, pid, mark } => w.tag(Self::HELD_TAG).u32(*id).u32(*pid).u64(*mark),
            Request::List(words) => w.tag(Self::LIST_TAG).strs(words),
            Request::Updates(words) => w.tag(Self::UPDATES_TAG).strs(words),
            Request::Setup(words) => w.tag(Self::SETUP_TAG).strs(words),
            Request::WriteFor { id, pid, bytes } => w.tag(Self::WRITE_FOR_TAG).u32(*id).u32(*pid as u32).bytes(bytes),
            Request::Gate { id, pid, shut } => w.tag(Self::GATE_TAG).u32(*id).u32(*pid as u32).u32(u32::from(*shut)),
            Request::Shows { id, pid, session, folder } => w.tag(Self::SHOWS_TAG).u32(*id).u32(*pid as u32).str(session).str(folder),
            Request::FarEnd { told } => w.tag(Self::FAR_END_TAG).strs(told),
            Request::Network(words) => w.tag(Self::NETWORK_TAG).strs(words),
            Request::Who { pid } => w.tag(Self::WHO_TAG).u32(*pid),
            Request::CoreVersion => w.tag(Self::CORE_VERSION_TAG),
            Request::Voice { words, payload } => w.tag(Self::VOICE_TAG).strs(words).bytes(payload),
            Request::Browser { words, payload } => w.tag(Self::BROWSER_TAG).strs(words).bytes(payload),
            Request::Hear(words) => w.tag(Self::HEAR_TAG).strs(words),
            Request::HearSound(bytes) => w.tag(Self::HEAR_SOUND_TAG).bytes(bytes),
            Request::Devices { look } => w.tag(Self::DEVICES_TAG).u32(u32::from(*look)),
            Request::Around { id, words } => w.tag(Self::AROUND_TAG).u32(*id).strs(words),
            Request::Present { id, size, intent } => {
                w.tag(Self::PRESENT_TAG).u32(*id);
                if let Some(size) = size {
                    size.write(w.u32(*intent as u32));
                }
                &mut w
            }
            Request::Consult(call) => { call.write(w.tag(40)); &mut w }
            Request::Status => w.tag(10),
            Request::Scrollback { id, top } => w.tag(11).u32(*id).u64(*top),
            Request::Above { id, rows } => w.tag(Self::ABOVE_TAG).u32(*id).u32(u32::from(*rows)),
            Request::Layout => w.tag(12),
            Request::Join { id, target, side } => w.tag(13).u32(*id).u32(*target).u32(*side),
            Request::Tab { id, at } => w.tag(14).u32(*id).u32(*at),
            Request::Move { id, at } => w.tag(15).u32(*id).u32(*at),
            Request::Pin { id, pinned } => w.tag(16).u32(*id).u32(u32::from(*pinned)),
            Request::Close { id, helpers } => w.tag(17).u32(*id).u32(u32::from(*helpers)),
            Request::CloseWith { id, helpers } => {
                w.tag(35).u32(*id);
                for &helper in helpers {
                    w.u32(helper);
                }
                &mut w
            }
            Request::Focus { id } => w.tag(18).u32(*id),
            Request::Sidebar => w.tag(Self::SIDEBAR_TAG),
            Request::Divide { id, side, at } => w.tag(20).u32(*id).u32(*side).u32(*at),
            Request::Focused { id, focused } => w.tag(21).u32(*id).u32(u32::from(*focused)),
            Request::Foreground { id } => w.tag(22).u32(*id),
            Request::Restore { argv, cwd, env } => w.tag(23).strs(argv).str(cwd).strs(env),
            Request::Report { id, body } => w.tag(24).u32(*id).bytes(body),
            Request::Find { id, text, row, col, backwards, count } => {
                w.tag(25).u32(*id).str(text).u64(*row).u32(*col).u32(u32::from(*backwards));
                // Last, and only when asked, so that a Core of before counts
                // still answers a plain find and an older App is answered
                // without trailing fields it would reject.
                if *count {
                    w.u32(1);
                }
                &mut w
            }
            Request::Clear { id } => w.tag(26).u32(*id),
            Request::Beside { id, side, argv, cwd, env, focus } => w.tag(27).u32(*id).u32(side + if *focus { 0 } else { 4 }).strs(argv).str(cwd).strs(env),
            Request::Text { id } => w.tag(28).u32(*id),
            Request::Rename { id, name } => w.tag(29).u32(*id).str(name),
            Request::Balance { id } => w.tag(30).u32(*id),
            Request::CopyMove { id, from, motion, count, text } => {
                let tag = MOTIONS.iter().position(|m| m == motion).expect("motion has a wire tag") as u32;
                w.tag(31).u32(*id).u64(from.0).u32(from.1).u32(tag).u32(*count).str(text)
            }
            Request::CopyText { id, a, b, shape } => {
                let tag = SHAPES.iter().position(|s| s == shape).expect("shape has a wire tag") as u32;
                w.tag(32).u32(*id).u64(a.0).u32(a.1).u64(b.0).u32(b.1).u32(tag)
            }
            Request::CopyFind { id, from, text, backwards } => w.tag(33).u32(*id).u64(from.0).u32(from.1).str(text).u32(u32::from(*backwards)),
        };
        w.finish()
    }

    pub fn decode(message: &[u8]) -> Option<Self> {
        let mut r = Reader(message);
        let request = match r.u8()? {
            // A command from before the environment was sent sends none.
            1 => Request::Open { argv: r.strs()?, cwd: r.str()?, env: r.strs().unwrap_or_default() },
            58 => Request::WorkspaceProgram { workspace: r.str()?, argv: r.strs()?, cwd: r.str()?, env: r.strs()? },
            2 => Request::Read { id: r.u32()?, history: r.u32()? != 0 },
            3 => Request::Shutdown,
            Self::WRITE_TAG => Request::Write {
                id: r.u32()?,
                bytes: r.bytes()?.to_vec(),
            },
            5 => Request::Handoff,
            Self::WATCH_TAG => Request::Watch { id: r.u32()? },
            7 => Request::Wait { id: r.u32()? },
            8 => {
                let (id, size) = (r.u32()?, r.u32()?);
                let cell = r.u32().map(|cell| ((cell >> 16) as u16, cell as u16)).filter(|&(w, h)| w > 0 && h > 0);
                let rgb = |n: u32| [(n >> 16) as u8, (n >> 8) as u8, n as u8];
                let colors = match (r.u32(), r.u32(), r.u32()) {
                    (Some(foreground), Some(background), Some(cursor)) => Some(vt::Colors { foreground: rgb(foreground), background: rgb(background), cursor: rgb(cursor) }),
                    _ => None,
                };
                Request::Resize { id, cols: (size >> 16) as u16, rows: size as u16, cell, colors }
            }
            Self::ATTACH_TAG => Request::Attach { id: r.u32()? },
            10 => Request::Status,
            11 => Request::Scrollback { id: r.u32()?, top: r.u64()? },
            Self::ABOVE_TAG => Request::Above { id: r.u32()?, rows: u16::try_from(r.u32()?).ok()? },
            12 => Request::Layout,
            13 => Request::Join { id: r.u32()?, target: r.u32()?, side: r.u32()? },
            14 => Request::Tab { id: r.u32()?, at: r.u32()? },
            15 => Request::Move { id: r.u32()?, at: r.u32()? },
            16 => Request::Pin { id: r.u32()?, pinned: r.u32()? != 0 },
            17 => Request::Close { id: r.u32()?, helpers: r.u32()? != 0 },
            18 => Request::Focus { id: r.u32()? },
            Self::SIDEBAR_TAG => Request::Sidebar,
            20 => Request::Divide { id: r.u32()?, side: r.u32()?, at: r.u32()? },
            21 => Request::Focused { id: r.u32()?, focused: r.u32()? != 0 },
            22 => Request::Foreground { id: r.u32()? },
            23 => Request::Restore { argv: r.strs()?, cwd: r.str()?, env: r.strs()? },
            24 => Request::Report { id: r.u32()?, body: r.bytes()?.to_vec() },
            25 => Request::Find {
                id: r.u32()?,
                text: r.str()?,
                row: r.u64()?,
                col: r.u32()?,
                backwards: r.u32()? != 0,
                // An older App or command asks for no count.
                count: r.u32().is_some_and(|count| count != 0),
            },
            26 => Request::Clear { id: r.u32()? },
            27 => {
                let (id, side) = (r.u32()?, r.u32()?);
                let focus = !(4..8).contains(&side);
                Request::Beside { id, side: if focus { side } else { side - 4 }, argv: r.strs()?, cwd: r.str()?, env: r.strs()?, focus }
            }
            28 => Request::Text { id: r.u32()? },
            29 => Request::Rename { id: r.u32()?, name: r.str()? },
            30 => Request::Balance { id: r.u32()? },
            31 => Request::CopyMove {
                id: r.u32()?, from: (r.u64()?, r.u32()?), motion: *MOTIONS.get(r.u32()? as usize)?, count: r.u32()?, text: r.str()?,
            },
            32 => Request::CopyText {
                id: r.u32()?, a: (r.u64()?, r.u32()?), b: (r.u64()?, r.u32()?), shape: *SHAPES.get(r.u32()? as usize)?,
            },
            33 => Request::CopyFind { id: r.u32()?, from: (r.u64()?, r.u32()?), text: r.str()?, backwards: r.u32()? != 0 },
            34 => Request::Helper { parent: r.u32()?, argv: r.strs()?, cwd: r.str()?, env: r.strs()?, focus: r.u32()? != 0 },
            35 => Request::CloseWith { id: r.u32()?, helpers: (0..r.0.len() / 4).map(|_| r.u32()).collect::<Option<_>>()? },
            36 => Request::Owner { pid: r.u32()? },
            37 => Request::Directory,
            48 => Request::QuestionEvent { id: r.u32()?, event: crate::questions::Event::read(&mut r)? },
            49 => Request::DismissQuestions { id: r.u32()?, revision: r.u64()? },
            50 => Request::Activity,
            51 => Request::Capabilities,
            52 => Request::ToolContext { turn: r.str()? },
            55 => Request::ToolFolder { terminal: r.u32()?, turn: r.str()? },
            54 => Request::AgentTab(crate::launch::Tab::read(&mut r)?),
            53 => Request::ToolCall { terminal: r.u32()?, turn: r.str()?, call: crate::consult::Call::read(&mut r)? },
            38 => Request::LegacyConsult(crate::consult::Call::read(&mut r)?),
            39 => Request::Programs,
            41 => Request::Models { agent: r.str()? },
            Self::SERVERS_TAG => Request::DevelopmentServers,
            Self::REVIEW_TAG => Request::Review(crate::review::Call::read(&mut r)?),
            Self::PROJECTS_TAG if r.0.len() < crate::projects::FILES_LIMIT => Request::Projects(crate::projects::Call::read(&mut r)?),
            Self::WORKSPACE_TAG => Request::Workspace(crate::review::workspaces::Call::read(&mut r)?),
            Self::RECORD_TAG if r.0.len() < crate::review::record::REQUEST_LIMIT => Request::Record(Box::new(crate::review::record::Call::read(&mut r)?)),
            Self::DOCUMENT_TAG => Request::Document(Box::new(crate::review::files::Call::read(&mut r)?)),
            Self::PREVIEW_TAG => Request::Preview { service: r.bytes()?.try_into().ok()? },
            Self::CHAT_TAG => Request::Chat { id: r.u32()?, inside: r.u32()? != 0 },
            Self::AS_CHAT_TAG => Request::AsChat { id: r.u32()? },
            Self::TALK_TAG => Request::Talk { id: r.u32()? },
            Self::PROFILES_TAG => Request::Profiles { words: r.strs()? },
            Self::RUNS_TAG => Request::Runs { profile: r.str()? },
            Self::USAGE_TAG => Request::Usage { profile: r.str()?, fresh: r.u32()? != 0 },
            Self::VERSIONS_TAG => Request::Versions { profile: r.str()?, fresh: r.u32()? != 0 },
            Self::HELD_TAG => Request::Held { id: r.u32()?, pid: r.u32()?, mark: r.u64()? },
            Self::LIST_TAG => Request::List(r.strs()?),
            Self::UPDATES_TAG => Request::Updates(r.strs()?),
            Self::SETUP_TAG => Request::Setup(r.strs()?),
            Self::WRITE_FOR_TAG => Request::WriteFor { id: r.u32()?, pid: r.u32()? as i32, bytes: r.bytes()?.to_vec() },
            Self::GATE_TAG => Request::Gate { id: r.u32()?, pid: r.u32()? as i32, shut: r.u32()? != 0 },
            Self::SHOWS_TAG => Request::Shows { id: r.u32()?, pid: r.u32()? as i32, session: r.str()?, folder: r.str()? },
            Self::FAR_END_TAG => Request::FarEnd { told: r.strs()? },
            Self::NETWORK_TAG => Request::Network(r.strs()?),
            Self::WHO_TAG => Request::Who { pid: r.u32()? },
            Self::CORE_VERSION_TAG => Request::CoreVersion,
            Self::VOICE_TAG => Request::Voice { words: r.strs()?, payload: r.bytes()?.to_vec() },
            Self::BROWSER_TAG => Request::Browser { words: r.strs()?, payload: r.bytes()?.to_vec() },
            Self::HEAR_TAG => Request::Hear(r.strs()?),
            Self::HEAR_SOUND_TAG => Request::HearSound(r.bytes()?.to_vec()),
            Self::DEVICES_TAG => Request::Devices { look: r.u32()? == 1 },
            Self::AROUND_TAG => Request::Around { id: r.u32()?, words: r.strs()? },
            Self::PRESENT_TAG => {
                let id = r.u32()?;
                if r.0.is_empty() {
                    Request::Present {
                        id,
                        size: None,
                        intent: Presentation::Offer,
                    }
                } else {
                    let intent = match r.u32()? {
                        0 => Presentation::Offer,
                        1 => Presentation::Claim,
                        2 => Presentation::Follow,
                        _ => return None,
                    };
                    Request::Present {
                        id,
                        size: Some(WindowSize::read(&mut r)?),
                        intent,
                    }
                }
            }
            40 => Request::Consult(crate::consult::Call::read(&mut r)?),
            _ => return None,
        };
        r.end(request)
    }
}

impl Reply {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            Reply::Opened { id } => w.tag(1).u32(*id),
            Reply::Owner { id } => w.tag(20).u32(*id),
            Reply::Capabilities(context) => { context.write(w.tag(24)); &mut w }
            Reply::Turns(turns) => { crate::consult::Turn::write_all(w.tag(22), turns); &mut w }
            Reply::Directory(entries) | Reply::Activity(entries) => {
                let activity = matches!(self, Reply::Activity(_));
                w.tag(if activity { 23 } else { 21 }).u32(entries.len() as u32);
                for e in entries {
                    w.u32(e.terminal).str(&e.app).str(&e.status).u32(e.inferred.into()).u32(e.accepting.into()).u32(e.parent);
                    if activity { w.str(&e.kind).u32(e.questions); }
                }
                &mut w
            }
            Reply::Screen { rows } => w.tag(2).strs(rows),
            Reply::Done => w.tag(3),
            Reply::Failed { reason } => w.tag(4).str(reason),
            Reply::Watching => w.tag(5),
            Reply::Output { bytes } => w.tag(6).bytes(bytes),
            Reply::Exited { status } => w.tag(7).u32(*status as u32),
            Reply::Attached { cols, rows, len } => w.tag(8).u32(u32::from(*cols) << 16 | u32::from(*rows)).u64(*len),
            // Tag 9 is retired: it told viewers of a resize, which now sends
            // them a new screen.
            Reply::Agents { agents } => {
                w.tag(10).u32(agents.len() as u32);
                for a in agents {
                    w.u32(a.id).str(&a.status).str(&a.kind).str(&a.app).str(&a.message);
                }
                // After them, where an older command leaves it unread: the
                // Agents whose Status was guessed.
                let inferred: Vec<u32> = agents.iter().filter(|a| a.inferred).map(|a| a.id).collect();
                w.u32(inferred.len() as u32);
                for id in inferred {
                    w.u32(id);
                }
                &mut w
            }
            Reply::Scrollback { top, start, end, bytes } => w.tag(11).u64(*top).u64(*start).u64(*end).bytes(bytes),
            Reply::Above { cols, rows, bytes } => w.tag(28).u32(u32::from(*cols) << 16 | u32::from(*rows)).bytes(bytes),
            Reply::Numbered { first } => w.tag(12).u64(*first),
            Reply::Sidebar(sidebar) => {
                w.tag(13);
                sidebar.write(&mut w);
                &mut w
            }
            Reply::Facts(facts) => {
                w.tag(14);
                facts.write(&mut w);
                &mut w
            }
            Reply::Foreground { name, busy } => w.tag(15).str(name).u32(u32::from(*busy)),
            Reply::Restored { ids } => {
                w.tag(16).u32(ids.len() as u32);
                for &id in ids {
                    w.u32(id);
                }
                &mut w
            }
            Reply::Found { place, count } => {
                match place {
                    None => w.tag(17).u32(0),
                    Some(((row, col), (last_row, last_col))) => w.tag(17).u32(1).u64(*row).u32(*col).u64(*last_row).u32(*last_col),
                };
                if let Some((index, total)) = count {
                    w.u32(*index).u32(*total);
                }
                &mut w
            }
            Reply::Text { text } => w.tag(18).str(text),
            Reply::ProjectSnapshot(snapshot) => { snapshot.write(w.tag(25)); &mut w }
            Reply::Moved { at, start } => w.tag(19).u64(at.0).u32(at.1).u64(*start),
            Reply::Talk { session, folder, pid, status, kind, message, reports, agent, keys, cut } => {
                w.tag(26).str(session).str(folder).u32(*pid as u32).str(status).str(kind).str(message).u64(*reports).str(agent).u64(*keys).u32(u32::from(*cut))
            }
            Reply::Browser { words, payload } => w.tag(27).strs(words).bytes(payload),
        };
        w.finish()
    }

    pub fn decode(message: &[u8]) -> Option<Self> {
        let mut r = Reader(message);
        let reply = match r.u8()? {
            1 => Reply::Opened { id: r.u32()? },
            20 => Reply::Owner { id: r.u32()? },
            25 => Reply::ProjectSnapshot(crate::projects::Snapshot::read(&mut r)?),
            24 => Reply::Capabilities(crate::capabilities::Context::read(&mut r)?),
            22 => Reply::Turns(crate::consult::Turn::read_all(&mut r)?),
            tag @ (21 | 23) => {
                let mut entries = Vec::new();
                for _ in 0..r.u32()? {
                    entries.push(crate::directory::Live {
                        terminal: r.u32()?, app: r.str()?, status: r.str()?, inferred: r.u32()? != 0, accepting: r.u32()? != 0, parent: r.u32()?,
                        kind: if tag == 23 { r.str()? } else { String::new() },
                        questions: if tag == 23 { r.u32()? } else { 0 },
                    });
                }
                if tag == 23 { Reply::Activity(entries) } else { Reply::Directory(entries) }
            }
            2 => Reply::Screen { rows: r.strs()? },
            3 => Reply::Done,
            4 => Reply::Failed { reason: r.str()? },
            5 => Reply::Watching,
            6 => Reply::Output { bytes: r.bytes()?.to_vec() },
            7 => Reply::Exited { status: r.u32()? as i32 },
            8 => {
                let size = r.u32()?;
                Reply::Attached { cols: (size >> 16) as u16, rows: size as u16, len: r.u64()? }
            }
            10 => {
                let n = r.u32()? as usize;
                // Each Agent takes at least 20 bytes: never trust a count further.
                if n > r.0.len() / 20 {
                    return None;
                }
                let agents = (0..n).map(|_| {
                    let (id, status, kind, app, message) = (r.u32()?, r.str()?, r.str()?, r.str()?, r.str()?);
                    Some(Agent { id, status, kind, app, message, inferred: false })
                });
                let mut agents: Vec<Agent> = agents.collect::<Option<_>>()?;
                // An older Core guessed nothing.
                if !r.0.is_empty() {
                    for _ in 0..r.u32()? {
                        let id = r.u32()?;
                        agents.iter_mut().filter(|a| a.id == id).for_each(|a| a.inferred = true);
                    }
                }
                Reply::Agents { agents }
            }
            11 => Reply::Scrollback { top: r.u64()?, start: r.u64()?, end: r.u64()?, bytes: r.bytes()?.to_vec() },
            28 => {
                let size = r.u32()?;
                Reply::Above { cols: (size >> 16) as u16, rows: size as u16, bytes: r.bytes()?.to_vec() }
            }
            12 => Reply::Numbered { first: r.u64()? },
            // What a newer Core adds at their end is left unread.
            13 => return Sidebar::read(&mut r).map(Box::new).map(Reply::Sidebar),
            14 => return Facts::read(&mut r).map(Reply::Facts),
            15 => Reply::Foreground { name: r.str()?, busy: r.u32()? != 0 },
            16 => {
                let n = r.u32()? as usize;
                if n > r.0.len() / 4 {
                    return None;
                }
                Reply::Restored { ids: (0..n).map(|_| r.u32()).collect::<Option<_>>()? }
            }
            // What a newer Core adds at its end is left unread.
            17 => {
                let place = match r.u32()? {
                    0 => None,
                    _ => Some(((r.u64()?, r.u32()?), (r.u64()?, r.u32()?))),
                };
                // An older Core sends no count.
                let count = match (r.u32(), r.u32()) {
                    (Some(index), Some(total)) => Some((index, total)),
                    _ => None,
                };
                return Some(Reply::Found { place, count });
            }
            18 => Reply::Text { text: r.str()? },
            19 => Reply::Moved { at: (r.u64()?, r.u32()?), start: r.u64()? },
            // What a newer Core adds at its end is left unread.
            26 => return Some(Reply::Talk { session: r.str()?, folder: r.str()?, pid: r.u32()? as i32, status: r.str()?, kind: r.str()?, message: r.str()?, reports: r.u64()?, agent: r.str().unwrap_or_else(|| "claude".into()), keys: r.u64().unwrap_or_default(), cut: r.u32().unwrap_or_default() != 0 }),
            27 => Reply::Browser { words: r.strs()?, payload: r.bytes()?.to_vec() },
            _ => return None,
        };
        r.end(reply)
    }

    /// The bytes of an `Output` reply, without copying them; None for any
    /// other reply, or a malformed one.
    pub fn output(message: &[u8]) -> Option<&[u8]> {
        let mut r = Reader(message);
        if r.u8()? != 6 {
            return None;
        }
        let bytes = r.bytes()?;
        r.end(bytes)
    }
}

/// Bytes received and not yet taken, or owed and not yet sent: added at the
/// back, taken from the front. Taking moves nothing until more than half of
/// what is held has been taken, so that each byte moves at most once more
/// however large the queue grows.
#[derive(Debug, Default)]
pub struct Queue {
    bytes: Vec<u8>,
    start: usize,
}

/// A spent queue that held more than this gives its memory back.
const SPENT: usize = 1 << 20;

impl Queue {
    pub fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Makes room for `more` bytes, so that pushing them moves nothing
    /// held.
    pub fn reserve(&mut self, more: usize) {
        self.bytes.reserve(more);
    }

    /// Queues an `Output` reply of `bytes`, framed as `Reply::encode`
    /// frames one, with no copy of them on the way.
    pub fn push_output(&mut self, bytes: &[u8]) {
        self.push(&output_head(bytes.len()));
        self.push(bytes);
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[self.start..]
    }

    pub fn len(&self) -> usize {
        self.bytes.len() - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.bytes.len()
    }

    /// Forgets the first `n` bytes.
    pub fn take(&mut self, n: usize) {
        self.start += n;
        if self.start == self.bytes.len() {
            self.start = 0;
            if self.bytes.capacity() > SPENT {
                self.bytes = Vec::new();
            } else {
                self.bytes.clear();
            }
        } else if self.start > self.bytes.len() / 2 {
            self.bytes.drain(..self.start);
            self.start = 0;
        }
    }

    pub fn clear(&mut self) {
        self.take(self.len());
    }

    /// Views the first whole frame on the front without copying it, if there
    /// is one. `Err` means the peer sent a frame larger than `max`.
    pub fn peek_frame(&self, max: usize) -> Result<Option<&[u8]>, ()> {
        let held = self.as_slice();
        let Some(len) = held.first_chunk::<4>().map(|b| u32::from_le_bytes(*b) as usize) else {
            return Ok(None);
        };
        if len > max {
            return Err(());
        }
        Ok(held.get(4..4 + len))
    }

    /// Whether the first so many frames are there, each whole. One larger than
    /// `max` is none, and is met as they are taken.
    pub fn holds(&self, frames: usize, max: usize) -> bool {
        let mut held = self.as_slice();
        for _ in 0..frames {
            let Some((len, rest)) = held.split_first_chunk::<4>() else { return false };
            let len = u32::from_le_bytes(*len) as usize;
            if len > max {
                return true;
            }
            let Some(rest) = rest.get(len..) else { return false };
            held = rest;
        }
        true
    }

    /// Forgets the frame [`Queue::peek_frame`] viewed, whose message took
    /// `len` bytes.
    pub fn consume_frame(&mut self, len: usize) {
        self.take(4 + len);
    }

    /// Takes the first whole frame off the front, if there is one. `Err`
    /// means the peer sent a frame larger than `max`.
    pub fn take_frame(&mut self, max: usize) -> Result<Option<Vec<u8>>, ()> {
        let Some(message) = self.peek_frame(max)?.map(<[u8]>::to_vec) else { return Ok(None) };
        self.consume_frame(message.len());
        Ok(Some(message))
    }
}

impl From<Vec<u8>> for Queue {
    fn from(bytes: Vec<u8>) -> Self {
        Queue { bytes, start: 0 }
    }
}

/// How long the head of an `Output` reply is: what comes before its bytes.
pub const OUTPUT_HEAD: usize = 9;

/// The head of a `Reply::Output` of `len` bytes, framed as `Reply::encode`
/// frames one: sent ahead of its bytes with `write_vectored` when a client's
/// outbox is empty, with no copy of them on the way.
pub fn output_head(len: usize) -> [u8; OUTPUT_HEAD] {
    let len = len as u32;
    let mut head = [0; OUTPUT_HEAD];
    head[..4].copy_from_slice(&(len + 5).to_le_bytes());
    head[4] = 6;
    head[5..].copy_from_slice(&len.to_le_bytes());
    head
}

/// Writes one frame to a blocking stream.
pub fn send(stream: &mut impl Write, frame: &[u8]) -> io::Result<()> {
    stream.write_all(frame)
}

/// Reads one frame of at most `max` bytes from a blocking stream.
pub fn receive(stream: &mut impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut message = vec![0; len];
    stream.read_exact(&mut message)?;
    Ok(message)
}

/// Builds one frame: `tag` first, then fields, then `finish`.
#[derive(Default)]
pub struct Writer(Vec<u8>);

impl Writer {
    pub fn tag(&mut self, tag: u8) -> &mut Self {
        self.0.extend_from_slice(&[0; 4]); // the length, filled in by `finish`
        self.0.push(tag);
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
        self
    }
    pub fn str(&mut self, s: &str) -> &mut Self {
        self.bytes(s.as_bytes())
    }
    pub fn strs(&mut self, list: &[String]) -> &mut Self {
        self.u32(list.len() as u32);
        for s in list {
            self.str(s);
        }
        self
    }
    pub fn finish(&mut self) -> Vec<u8> {
        let len = (self.0.len() - 4) as u32;
        self.0[..4].copy_from_slice(&len.to_le_bytes());
        std::mem::take(&mut self.0)
    }
}

/// Reads the fields of one message, in the order they were written.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Some(head)
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Option<u64> {
        self.take(8).map(|b| u64::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }
    pub fn str(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }
    /// A text that is kept for a person: one letter that is none costs itself.
    pub fn text(&mut self) -> Option<String> {
        Some(String::from_utf8_lossy(self.bytes()?).into_owned())
    }
    pub fn strs(&mut self) -> Option<Vec<String>> {
        (0..self.count(4)?).map(|_| self.str()).collect()
    }
    /// Many of [`Reader::text`].
    pub fn texts(&mut self) -> Option<Vec<String>> {
        (0..self.count(4)?).map(|_| self.text()).collect()
    }
    /// How many follow that take `least` bytes each. Never trust a count to
    /// size an allocation: one beyond what is left is a lie.
    pub fn count(&mut self, least: usize) -> Option<usize> {
        Some(self.u32()? as usize).filter(|&n| n <= self.0.len() / least)
    }
    /// The message must have been read to its last byte.
    pub fn end<T>(self, value: T) -> Option<T> {
        self.0.is_empty().then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_and_desktops_share_a_presentation_stream() {
        let colors = vt::Colors {
            foreground: [255; 3],
            background: [0; 3],
            cursor: [1, 2, 3],
        };
        let size = WindowSize {
            cols: 45,
            rows: 27,
            cell: (9, 18),
            colors,
        };
        for (flag, intent) in [
            (0, Presentation::Offer),
            (1, Presentation::Claim),
            (2, Presentation::Follow),
        ] {
            let request = Request::Present {
                id: 7,
                size: Some(size),
                intent,
            };
            let bytes = request.encode();
            let frame = &bytes[4..];
            assert_eq!(&frame[..9], &[42, 7, 0, 0, 0, flag, 0, 0, 0]);
            assert_eq!(Request::decode(frame), Some(request));
            for end in 6..frame.len() {
                assert_eq!(Request::decode(&frame[..end]), None);
            }
            for field in [9, 11, 13, 15] {
                let mut broken = frame.to_vec();
                broken[field..field + 2].fill(0);
                assert_eq!(Request::decode(&broken), None);
            }
            let mut reserved = frame.to_vec();
            reserved[5] = 3;
            assert_eq!(Request::decode(&reserved), None);
        }
        let oversized = WindowSize {
            cols: u16::MAX,
            rows: u16::MAX,
            ..size
        };
        let request = Request::Present {
            id: 7,
            size: Some(oversized),
            intent: Presentation::Claim,
        };
        let clamped = WindowSize {
            cols: vt::MAX_COLS,
            rows: vt::MAX_ROWS,
            ..size
        };
        assert_eq!(
            Request::decode(&request.encode()[4..]),
            Some(Request::Present {
                id: 7,
                size: Some(clamped),
                intent: Presentation::Claim
            })
        );
        let gone = Request::Present {
            id: 7,
            size: None,
            intent: Presentation::Offer,
        };
        assert_eq!(Request::decode(&[42, 7, 0, 0, 0]), Some(gone));
    }

    #[test]
    fn old_helpers_and_bridge_discovery_keep_their_request_numbers() {
        use crate::consult::Call;
        for (tag, request) in [
            (38, Request::LegacyConsult(Call::Next)),
            (39, Request::Programs),
            (40, Request::Consult(Call::Inbox { parent: 3 })),
            (41, Request::Models { agent: "agy".into() }),
            (43, Request::DevelopmentServers),
            (44, Request::Preview { service: [7; 16] }),
            (59, Request::Chat { id: 7, inside: true }),
            (60, Request::AsChat { id: 7 }),
            (61, Request::Talk { id: 7 }),
            (62, Request::Profiles { words: vec!["set".into(), "claude@work".into(), "arguments".into(), "--chrome".into()] }),
            (63, Request::Runs { profile: "claude@work".into() }),
            (64, Request::Usage { profile: "claude@work".into(), fresh: true }),
            (65, Request::Versions { profile: "codex@work".into(), fresh: false }),
            (66, Request::Held { id: 7, pid: 4242, mark: 99 }),
            (130, Request::List(vec!["snooze".into(), "0123456789abcdef0123456789abcdef".into(), "1766400000".into()])),
            (67, Request::WriteFor { id: 7, pid: 4242, bytes: b"\x1b[200~hi\x1b[201~".to_vec() }),
            (70, Request::Gate { id: 7, pid: 4242, shut: true }),
            (71, Request::Shows { id: 7, pid: 4242, session: "0194".into(), folder: "/p".into() }),
            (72, Request::FarEnd { told: vec!["MOONSHIP_BRIDGE_GATES=2".into(), "MOONSHIP_BRIDGE_FROM=192.0.2.7".into()] }),
            (73, Request::Network(vec!["through".into(), "ab".repeat(16), "studio".into(), "web".into(), "5173".into()])),
            (69, Request::CoreVersion),
            (75, Request::Voice { words: vec!["hear".into(), "openai".into(), "gpt-transcribe".into(), "tr".into()], payload: b"RIFF".to_vec() }),
            (76, Request::Browser { words: vec!["answer".into(), "3".into(), "0".into()], payload: b"\x89PNG".to_vec() }),
            (140, Request::Hear(vec!["listen".into(), "large-v3-turbo".into(), "auto".into(), "0".into()])),
            (141, Request::HearSound(vec![0, 0, 128, 63])),
            (78, Request::Devices { look: true }),
            (150, Request::Around { id: 7, words: vec!["done".into(), "form-742".into()] }),
            (49, Request::DismissQuestions { id: 8, revision: 0x1_ffff_ffff }),
            (50, Request::Activity),
            (51, Request::Capabilities),
            (52, Request::ToolContext { turn: "abc".into() }),
            (55, Request::ToolFolder { terminal: 3, turn: "abc".into() }),
            (54, Request::AgentTab(crate::launch::Tab { parent: 5, folder: "/home/A B".into(), agent: crate::agents::Agent::Claude,
                options: crate::launch::Options { browser: true, questions: true, review: true }, key: "ab".repeat(16) })),
            (53, Request::ToolCall { terminal: 3, turn: String::new(), call: Call::Inbox { parent: 3 } }),
        ] {
            let frame = request.encode();
            assert_eq!(frame[4], tag);
            assert_eq!(Request::decode(&frame[4..]), Some(request));
        }
    }

    #[test]
    fn output_borrows_bytes_from_the_message_and_rejects_other_or_malformed_ones() {
        let encoded = Reply::Output { bytes: b"hello".to_vec() }.encode();
        let message = &encoded[4..];
        let borrowed = Reply::output(message).unwrap();
        assert_eq!(borrowed, b"hello");
        assert_eq!(borrowed.as_ptr(), message[5..].as_ptr());

        let empty = Reply::Output { bytes: Vec::new() }.encode();
        assert_eq!(Reply::output(&empty[4..]), Some(&[][..]));

        // Empty message, other reply tags, truncated fields and trailing bytes.
        assert_eq!(Reply::output(&[]), None);
        assert_eq!(Reply::output(&Reply::Done.encode()[4..]), None);
        assert_eq!(Reply::output(&Reply::Attached { cols: 80, rows: 24, len: 0 }.encode()[4..]), None);
        assert_eq!(Reply::output(&[6, 1, 0]), None);
        assert_eq!(Reply::output(&[6, 5, 0, 0, 0, b'a', b'b']), None);
        let mut extra = message.to_vec();
        extra.push(0);
        assert_eq!(Reply::output(&extra), None);
    }

    #[test]
    fn facts_tell_the_folder_and_name_of_a_terminal_and_an_older_cores_tell_neither() {
        let facts = Facts {
            id: 3,
            title: "notes".into(),
            program: "sh".into(),
            exited: None,
            status: "working".into(),
            kind: String::new(),
            app: "claude".into(),
            message: "Reading".into(),
            marks: 2,
            inferred: false,
            folder: "/Users/someone/moonship".into(),
            name: "api server".into(),
            conversation: false,
            questions: 0,
            question_revision: 0,
            asks_for: String::new(),
            elsewhere: false,
            sleep: 0,
            sleep_says: String::new(),
        };
        let encoded = Reply::Facts(facts.clone()).encode();
        assert_eq!(Reply::decode(&encoded[4..]), Some(Reply::Facts(facts.clone())));
        let questions = Facts { questions: 2, question_revision: 0x1_ffff_ffff, ..facts.clone() };
        let now = Reply::Facts(questions.clone()).encode();
        assert_eq!(&now[4..encoded.len()], &encoded[4..]);
        assert_eq!(Reply::decode(&now[4..]), Some(Reply::Facts(questions.clone())));
        // What one says that it is for stands behind that, for the readers
        // that know it.
        let words = Facts { asks_for: "Sign in at App Store Connect".into(), elsewhere: true, ..questions };
        let told = Reply::Facts(words.clone()).encode();
        assert_eq!(&told[4..now.len()], &now[4..]);
        assert_eq!(Reply::decode(&told[4..]), Some(Reply::Facts(words.clone())));
        assert_eq!((words.attention_kind(), words.attention_message()), ("waits", "Sign in at App Store Connect"));
        assert_eq!(as_a_phone_of_before(&told), Some(("working".into(), String::new(), "Reading".into())));
        let asked = Facts { elsewhere: false, ..words.clone() };
        assert_eq!((asked.attention_kind(), asked.attention_message()), ("question", "Sign in at App Store Connect"));
        // What blocks the agent itself comes first.
        let blocked = Facts { status: "blocked".into(), kind: "permission".into(), message: "Run ls?".into(), ..words };
        assert_eq!((blocked.attention_kind(), blocked.attention_message()), ("permission", "Run ls?"));
        // An older Core's Facts end where `folder` does: read the same,
        // with no name; one older still ends where `inferred` does, and
        // tells no folder either.
        let mut older = encoded[4..].to_vec();
        older.truncate(older.len() - 4 - facts.name.len());
        assert_eq!(Reply::decode(&older), Some(Reply::Facts(Facts { name: String::new(), ..facts.clone() })));
        older.truncate(older.len() - 4 - facts.folder.len());
        assert_eq!(Reply::decode(&older), Some(Reply::Facts(Facts { folder: String::new(), name: String::new(), ..facts })));
    }

    /// The Status, kind and message in a frame of `Facts` as the phones of
    /// before read it (`Protocol.swift`, `Reply.kt`). None where they refuse
    /// it, and the whole connection with it: a flag that is neither yes nor
    /// no, or questions that are told of and are none.
    fn as_a_phone_of_before(frame: &[u8]) -> Option<(String, String, String)> {
        let mut r = Reader(&frame[5..]);
        let flag = |r: &mut Reader| r.u32().filter(|flag| *flag < 2);
        let (_id, _title, _program) = (r.u32()?, r.str()?, r.str()?);
        let (exited, _code) = (flag(&mut r)?, r.u32()?);
        assert_eq!(exited, 0);
        let (status, kind, _app, message, _marks) = (r.str()?, r.str()?, r.str()?, r.str()?, r.u64()?);
        let (_inferred, _folder, _name) = (flag(&mut r)?, r.str()?, r.str()?);
        if !r.0.is_empty() {
            flag(&mut r)?;
        }
        if !r.0.is_empty() && (!(1..=128).contains(&r.u32()?) || r.u64()? == 0) {
            return None;
        }
        Some((status, kind, message))
    }

    #[test]
    fn how_an_agent_stands_with_sleep_is_read_as_told_and_passed_by_by_every_reader_of_before() {
        use crate::asleep::{ASKS, ASLEEP, CAN, FOLDER_GONE, NOT_NOW, NOT_WOKEN, PRESS_RETURN, WAKING, WORKING};
        let idle = Facts { id: 7, program: "claude".into(), app: "claude".into(), status: "idle".into(), message: "Fixed the login test".into(), folder: "/code/orbit".into(), ..Facts::default() };
        let told = |status: &str, message: &str, sleep, says: &str| Facts { status: status.into(), message: message.into(), sleep, sleep_says: says.into(), ..idle.clone() };
        for facts in [
            told("idle", "Fixed the login test", CAN, ""),
            told("idle", PRESS_RETURN, ASLEEP, "Fixed the login test"),
            told("done", PRESS_RETURN, ASLEEP, "Fixed the login test"),
            told("idle", PRESS_RETURN, WAKING, ""),
            told("error", FOLDER_GONE, NOT_WOKEN, FOLDER_GONE),
            told("working", "Reading", NOT_NOW, WORKING),
            Facts { kind: "permission".into(), ..told("blocked", "approve Bash: ls", NOT_NOW, ASKS) },
            Facts { questions: 2, question_revision: 9, ..told("idle", "Reading", NOT_NOW, ASKS) },
            Facts { conversation: true, ..told("idle", "Reading", CAN, "") },
        ] {
            let frame = Reply::Facts(facts.clone()).encode();
            assert_eq!(Reply::decode(&frame[4..]), Some(Reply::Facts(facts.clone())));
            let (status, kind, message) = as_a_phone_of_before(&frame).unwrap_or_else(|| panic!("refused: {facts:?}"));
            assert_eq!((status.as_str(), message), (facts.status.as_str(), facts.message.clone()));
            // Nothing that tells what an agent waits for, but of one that asks.
            assert_eq!(matches!(kind.as_str(), "permission" | "question" | "auth"), facts.status == "blocked");
        }
        // An exit status stays one, and a program that ended does not sleep.
        let ended = Facts { exited: Some(256), ..told("", "", ASLEEP, "Fixed the login test") };
        let read = Reply::decode(&Reply::Facts(ended).encode()[4..]);
        assert!(matches!(read, Some(Reply::Facts(Facts { exited: Some(256), sleep: 0, .. }))), "{read:?}");
    }

    #[test]
    fn queue_peeks_and_consumes_whole_frames_and_rejects_oversized_ones() {
        let first = Reply::Output { bytes: b"one".to_vec() }.encode();
        let second = Reply::Done.encode();
        let mut queue = Queue::default();

        // Fewer than four bytes of length header.
        queue.push(&first[..3]);
        assert_eq!(queue.peek_frame(100), Ok(None));

        // Length arrived, body incomplete.
        queue.push(&first[3..first.len() - 1]);
        assert_eq!(queue.peek_frame(100), Ok(None));
        assert_eq!(queue.peek_frame(first.len() - 5), Err(()));

        // Complete first frame plus second frame; exact max succeeds.
        assert!(queue.holds(0, 100) && !queue.holds(1, 100));
        queue.push(&first[first.len() - 1..]);
        assert!(queue.holds(1, 100) && !queue.holds(2, 100));
        queue.push(&second);
        assert!(queue.holds(2, 100) && !queue.holds(3, 100));
        // None of those is waited for that is larger than any.
        assert!(queue.holds(3, first.len() - 5));
        let msg = queue.peek_frame(first.len() - 4).unwrap().unwrap();
        assert_eq!(msg, &first[4..]);
        let len = msg.len();
        // Peeking twice without consuming returns the same frame.
        assert_eq!(queue.peek_frame(100), Ok(Some(&first[4..])));
        queue.consume_frame(len);

        assert_eq!(queue.peek_frame(100), Ok(Some(&second[4..])));
        assert_eq!(queue.take_frame(100), Ok(Some(second[4..].to_vec())));
        assert!(queue.is_empty());
        assert_eq!(queue.take_frame(100), Ok(None));
    }

    #[test]
    fn copy_mode_keeps_row_numbers_counts_and_characters_on_the_wire() {
        use vt::Motion::*;
        let from = (u64::from(u32::MAX) + 19, 23);
        let check = |request: Request| {
            let frame = request.encode();
            let message = &frame[4..];
            assert_eq!(Request::decode(message), Some(request));
            for end in 0..message.len() {
                assert_eq!(Request::decode(&message[..end]), None);
            }
            let mut future = message.to_vec();
            future.push(1);
            assert_eq!(Request::decode(&future), None);
        };
        for motion in [
            Stay, Left, Right, Up, Down, WordForward, WordBackward, WordEnd, BigWordForward, BigWordBackward, BigWordEnd,
            LineStart, FirstNonBlank, LineEnd, HistoryTop, HistoryBottom, ParagraphBackward, ParagraphForward,
            Char { forward: true, till: true }, Char { forward: true, till: false }, Char { forward: false, till: true }, Char { forward: false, till: false },
        ] {
            check(Request::CopyMove { id: 3, from, motion, count: u32::MAX, text: "日".into() });
        }
        for shape in [vt::Shape::Cells, vt::Shape::Rows, vt::Shape::Block] {
            check(Request::CopyText { id: 3, a: from, b: (42, 8), shape });
        }
        for backwards in [true, false] {
            check(Request::CopyFind { id: 3, from, text: "word".into(), backwards });
        }
        let talk = Reply::Talk { session: "8f0c".into(), folder: "/tmp/orbit".into(), pid: 4242, status: "blocked".into(), kind: "permission".into(), message: "approve Bash: ls".into(), reports: 7, agent: "codex".into(), keys: 3, cut: true };
        let bytes = talk.encode();
        assert_eq!(Reply::decode(&bytes[4..]), Some(talk));
        // A Core of before did not say what was cut off; one before that
        // counted no keys; and one before that knew Claude Code's alone, and
        // named nobody.
        let older = |without: usize| Reply::decode(&bytes[4..bytes.len() - without]);
        assert!(matches!(older(4), Some(Reply::Talk { agent, reports: 7, keys: 3, cut: false, .. }) if agent == "codex"));
        assert!(matches!(older(4 + 8), Some(Reply::Talk { agent, reports: 7, keys: 0, .. }) if agent == "codex"));
        assert!(matches!(older(4 + 8 + 4 + 5), Some(Reply::Talk { agent, reports: 7, keys: 0, .. }) if agent == "claude"));
        let reply = Reply::Moved { at: from, start: from.0 - 8 };
        assert_eq!(Reply::decode(&reply.encode()[4..]), Some(reply));
        let asks = Reply::Browser { words: vec!["asks".into(), "1".into(), "7".into(), "text".into(), "4".into()], payload: vec![0, 255] };
        assert_eq!(asks.encode()[4], 27);
        assert_eq!(Reply::decode(&asks.encode()[4..]), Some(asks));
        let invalid = Writer::default().tag(31).u32(3).u64(2).u32(5).u32(255).u32(1).str("").finish();
        assert_eq!(Request::decode(&invalid[4..]), None);
        let invalid = Writer::default().tag(32).u32(3).u64(2).u32(5).u64(3).u32(8).u32(255).finish();
        assert_eq!(Request::decode(&invalid[4..]), None);
    }

    #[test]
    fn find_request_and_reply_stay_compatible_both_ways() {
        // Older App -> newer Core: a Find request without the trailing count
        // field decodes with count = false, and encoding count = false omits it.
        let legacy_req = Writer::default().tag(25).u32(7).str("apple").u64(42).u32(3).u32(1).finish();
        let req = Request::Find { id: 7, text: "apple".into(), row: 42, col: 3, backwards: true, count: false };
        assert_eq!(req.encode(), legacy_req);
        assert_eq!(Request::decode(&legacy_req[4..]), Some(req));

        // Newer App -> newer Core: count = true adds one u32 at the end.
        let counted_req = Request::Find { id: 7, text: "apple".into(), row: 42, col: 3, backwards: true, count: true };
        let encoded_req = counted_req.encode();
        assert_eq!(encoded_req.len(), legacy_req.len() + 4);
        assert_eq!(Request::decode(&encoded_req[4..]), Some(counted_req));

        // Older App <- newer Core: Found without count has no trailing bytes,
        // matching the exact format an older App's `r.end` expects.
        let place = ((10, 2), (10, 6));
        let legacy_found = Writer::default().tag(17).u32(1).u64(10).u32(2).u64(10).u32(6).finish();
        let reply = Reply::Found { place: Some(place), count: None };
        assert_eq!(reply.encode(), legacy_found);
        assert_eq!(Reply::decode(&legacy_found[4..]), Some(reply));

        let legacy_none = Writer::default().tag(17).u32(0).finish();
        let reply_none = Reply::Found { place: None, count: None };
        assert_eq!(reply_none.encode(), legacy_none);
        assert_eq!(Reply::decode(&legacy_none[4..]), Some(reply_none));

        // Newer App <- newer Core: count is appended at the end for both Some and None.
        let counted_found = Reply::Found { place: Some(place), count: Some((3, 14)) };
        let encoded = counted_found.encode();
        assert_eq!(&encoded[4..legacy_found.len()], &legacy_found[4..]);
        assert_eq!(Reply::decode(&encoded[4..]), Some(counted_found));

        let counted_none = Reply::Found { place: None, count: Some((0, 14)) };
        let encoded_none = counted_none.encode();
        assert_eq!(Reply::decode(&encoded_none[4..]), Some(counted_none));

        // Future Core: extra trailing bytes after count are left unread.
        let mut future = encoded[4..].to_vec();
        future.extend_from_slice(&99u32.to_le_bytes());
        assert_eq!(Reply::decode(&future), Some(Reply::Found { place: Some(place), count: Some((3, 14)) }));
    }
}
