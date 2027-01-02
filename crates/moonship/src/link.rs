//! What the Keeper and the Core say to each other over their socket pair,
//! framed like everything else (see `wire`).

use crate::runtime::Made;
use crate::wire::{Reader, Writer};

/// The largest message on the link. A screen can be far larger, at a
/// kilobyte a cell: it goes in `PIECE`s before the message it belongs to.
/// Both ends are this program; the limit only guards against a corrupted
/// length.
pub const MAX_FRAME: usize = 64 << 20;

/// The most of a screen one `Piece` carries.
pub const PIECE: usize = 1 << 20;

/// The version of this link a Keeper speaks, which it tells every Core it
/// starts in `VERSION_VAR`: from 1 it takes screens in pieces, from 2 the
/// size of a Terminal's cells in pixels with a resize, from 3 a request
/// to redraw a shell prompt, from 4 that a Core serves, that it listens anew
/// where the Keeper says so, and which messages go together. A Core that hands
/// off follows a Keeper that has, which speaks its own.
pub const VERSION: u32 = 4;
pub const VERSION_VAR: &str = "MOONSHIP_LINK";

/// How many Cores ended one after the other as soon as they had begun, as the
/// Keeper tells the next one: that one does without what may have ended them.
pub const FALLS: &str = "MOONSHIP_CORE_FALLS";

/// A Terminal with this much output since its last checkpoint is not read
/// again until the Core checkpoints it: the Keeper's memory stays bounded
/// even if a Core stops checkpointing. A Core checkpoints well before.
pub const SINCE_LIMIT: usize = 32 << 20;

#[derive(Debug, Clone)]
pub enum ToKeeper {
    /// Start a program in a new Terminal. The Core has already resolved the
    /// program's path and built its environment.
    Open { id: u32, program: String, argv: Vec<String>, env: Vec<String>, cwd: String, cols: u16, rows: u16 },
    Input { id: u32, bytes: Vec<u8> },
    /// Redraw only if the foreground shell is editing its own input.
    Redraw { id: u32 },
    /// The Core's screen as of output offset `upto`: the Keeper keeps it and
    /// may forget the raw output before `upto`.
    Checkpoint { id: u32, upto: u64, screen: Vec<u8> },
    /// Stop reading a Terminal until `Resume`: its watchers have fallen behind.
    Pause { id: u32 },
    Resume { id: u32 },
    /// Hang up every Terminal and leave.
    Shutdown,
    /// Hand over to the binary now installed. The Core has checked that it
    /// can follow, and does once the Keeper has.
    Handoff,
    /// A new size, with the Core's screen at that size as of output offset
    /// `upto`: one message, so that the Keeper never holds a size and a
    /// checkpoint that disagree, and the output after `upto` is replayed at
    /// the size it was drawn at.
    /// With the size of a cell in pixels, if a window told it, which the
    /// Terminal's program is told as its window's size in pixels: sent to
    /// a Keeper of version 2 or later alone.
    Resize { id: u32, cols: u16, rows: u16, upto: u64, screen: Vec<u8>, cell: Option<(u16, u16)> },
    /// Hang a Terminal up and forget it; collect its program when it exits.
    Close { id: u32 },
    /// Keep the layout, as `layout::Layout::encode` wrote it, for every
    /// Core that starts after this one.
    Layout { bytes: Vec<u8> },
    /// More of the screen that the next `Checkpoint` or `Resize` of Terminal
    /// `id` completes, in order: a screen larger than a `PIECE` goes in
    /// pieces right before it, all but its last.
    Piece { id: u32, bytes: Vec<u8> },
    /// Whoever connects is answered from now on: the first message of a Core
    /// that was begun, and what one that was handed off to says, or that stayed
    /// as it was where it could not follow its Keeper. The Keeper ends one that
    /// does not get there, and begins another.
    Serves,
    /// The answer to `Listen`: the socket it made, or none where it could not.
    Listens { made: Option<Made> },
    /// The next so many are obeyed once the last of them is there, or none of
    /// them: of the tabs that come back after a restart a Core that ends leaves
    /// all or none to the next one, and no Split without its other half.
    Together { count: u32 },
}

/// A Terminal as the Keeper holds it, sent to every Core that starts.
#[derive(Debug)]
pub struct Held {
    pub id: u32,
    pub pid: i32,
    pub cols: u16,
    pub rows: u16,
    pub exit_status: Option<i32>,
    pub ended: bool,
    /// The latest checkpoint, covering output up to `upto`...
    pub checkpoint: Vec<u8>,
    pub upto: u64,
    /// ...and every byte of output since.
    pub since: Vec<u8>,
}

#[derive(Debug)]
pub enum ToCore {
    /// The first message to every Core, followed by one `Held` for each of
    /// `terminals`: all it needs to rebuild every screen exactly. One message
    /// per Terminal, so that no message grows with their number. A Keeper
    /// that keeps the layout sends it, perhaps empty; an older one does not.
    Hello { next_id: u32, terminals: u32, layout: Option<Vec<u8>> },
    /// More of the checkpoint of Terminal `id`, in order, which the `Held`
    /// that follows completes: sent only when the checkpoint and the output
    /// since would not fit in one message, so that versions before pieces
    /// still start whenever they could.
    Piece { id: u32, bytes: Vec<u8> },
    Held(Held),
    Opened { id: u32, pid: i32 },
    OpenFailed { id: u32, reason: String },
    Output { id: u32, bytes: Vec<u8> },
    /// No process holds the Terminal open any more.
    Ended { id: u32 },
    Exited { id: u32, status: i32 },
    /// The Keeper runs the new version now: the Core's turn.
    HandedOff,
    /// The Keeper did not hand over, for this reason, and runs on as it was.
    HandoffFailed { reason: String },
    /// The socket by which the Core is found is gone: it is to make another
    /// there. One of before 0.62 does not know this, and is ended after a
    /// while.
    Listen,
}

impl ToKeeper {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            ToKeeper::Open { id, program, argv, env, cwd, cols, rows } => {
                w.tag(1).u32(*id).str(program).strs(argv).strs(env).str(cwd).u32(size(*cols, *rows))
            }
            ToKeeper::Input { id, bytes } => w.tag(2).u32(*id).bytes(bytes),
            ToKeeper::Checkpoint { id, upto, screen } => w.tag(3).u32(*id).u64(*upto).bytes(screen),
            ToKeeper::Pause { id } => w.tag(4).u32(*id),
            ToKeeper::Resume { id } => w.tag(5).u32(*id),
            ToKeeper::Shutdown => w.tag(6),
            ToKeeper::Handoff => w.tag(7),
            ToKeeper::Resize { id, cols, rows, upto, screen, cell } => {
                w.tag(8).u32(*id).u32(size(*cols, *rows)).u64(*upto).bytes(screen);
                if let Some((width, height)) = cell {
                    w.u32(size(*width, *height));
                }
                &mut w
            }
            ToKeeper::Close { id } => w.tag(9).u32(*id),
            ToKeeper::Layout { bytes } => w.tag(10).bytes(bytes),
            ToKeeper::Piece { id, bytes } => w.tag(11).u32(*id).bytes(bytes),
            ToKeeper::Redraw { id } => w.tag(12).u32(*id),
            ToKeeper::Serves => w.tag(13),
            ToKeeper::Listens { made } => {
                w.tag(14);
                if let Some((device, number)) = made {
                    w.u64(*device).u64(*number);
                }
                &mut w
            }
            ToKeeper::Together { count } => w.tag(15).u32(*count),
        };
        w.finish()
    }

    pub fn decode(message: &[u8]) -> Option<Self> {
        let mut r = Reader(message);
        let m = match r.u8()? {
            1 => {
                let (id, program, argv, env, cwd) = (r.u32()?, r.str()?, r.strs()?, r.strs()?, r.str()?);
                let (cols, rows) = unsize(r.u32()?);
                ToKeeper::Open { id, program, argv, env, cwd, cols, rows }
            }
            2 => ToKeeper::Input { id: r.u32()?, bytes: r.bytes()?.to_vec() },
            3 => ToKeeper::Checkpoint { id: r.u32()?, upto: r.u64()?, screen: r.bytes()?.to_vec() },
            4 => ToKeeper::Pause { id: r.u32()? },
            5 => ToKeeper::Resume { id: r.u32()? },
            6 => ToKeeper::Shutdown,
            7 => ToKeeper::Handoff,
            8 => {
                let (id, (cols, rows)) = (r.u32()?, unsize(r.u32()?));
                let (upto, screen) = (r.u64()?, r.bytes()?.to_vec());
                let cell = r.u32().map(unsize).filter(|&(w, h)| w > 0 && h > 0);
                ToKeeper::Resize { id, cols, rows, upto, screen, cell }
            }
            9 => ToKeeper::Close { id: r.u32()? },
            10 => ToKeeper::Layout { bytes: r.bytes()?.to_vec() },
            11 => ToKeeper::Piece { id: r.u32()?, bytes: r.bytes()?.to_vec() },
            12 => ToKeeper::Redraw { id: r.u32()? },
            13 => ToKeeper::Serves,
            14 => ToKeeper::Listens { made: r.u64().zip(r.u64()) },
            15 => ToKeeper::Together { count: r.u32()? },
            _ => return None,
        };
        r.end(m)
    }
}

impl ToCore {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            ToCore::Hello { next_id, terminals, layout } => {
                w.tag(1).u32(*next_id).u32(*terminals);
                if let Some(layout) = layout {
                    w.bytes(layout);
                }
                &mut w
            }
            ToCore::Held(t) => {
                w.tag(9).u32(t.id).u32(t.pid as u32).u32(size(t.cols, t.rows));
                w.u32(t.exit_status.is_some() as u32 | (t.ended as u32) << 1);
                w.u32(t.exit_status.unwrap_or(0) as u32);
                w.bytes(&t.checkpoint).u64(t.upto).bytes(&t.since)
            }
            ToCore::Opened { id, pid } => w.tag(2).u32(*id).u32(*pid as u32),
            ToCore::OpenFailed { id, reason } => w.tag(3).u32(*id).str(reason),
            ToCore::Output { id, bytes } => w.tag(4).u32(*id).bytes(bytes),
            ToCore::Ended { id } => w.tag(5).u32(*id),
            ToCore::Exited { id, status } => w.tag(6).u32(*id).u32(*status as u32),
            ToCore::HandedOff => w.tag(7),
            ToCore::HandoffFailed { reason } => w.tag(8).str(reason),
            ToCore::Piece { id, bytes } => w.tag(10).u32(*id).bytes(bytes),
            ToCore::Listen => w.tag(11),
        };
        w.finish()
    }

    /// The Terminal id and bytes of an `Output` message without copying them,
    /// if `message` is one.
    pub fn output(message: &[u8]) -> Option<(u32, &[u8])> {
        let mut r = Reader(message);
        if r.u8()? != 4 {
            return None;
        }
        let pair = (r.u32()?, r.bytes()?);
        r.end(pair)
    }

    pub fn decode(message: &[u8]) -> Option<Self> {
        let mut r = Reader(message);
        let m = match r.u8()? {
            1 => {
                let (next_id, terminals) = (r.u32()?, r.u32()?);
                let layout = if r.0.is_empty() { None } else { Some(r.bytes()?.to_vec()) };
                ToCore::Hello { next_id, terminals, layout }
            }
            9 => {
                let (id, pid, (cols, rows)) = (r.u32()?, r.u32()? as i32, unsize(r.u32()?));
                let (flags, status) = (r.u32()?, r.u32()? as i32);
                let exit_status = (flags & 1 != 0).then_some(status);
                let (checkpoint, upto, since) = (r.bytes()?.to_vec(), r.u64()?, r.bytes()?.to_vec());
                let ended = flags & 2 != 0;
                ToCore::Held(Held { id, pid, cols, rows, exit_status, ended, checkpoint, upto, since })
            }
            2 => ToCore::Opened { id: r.u32()?, pid: r.u32()? as i32 },
            3 => ToCore::OpenFailed { id: r.u32()?, reason: r.str()? },
            4 => ToCore::Output { id: r.u32()?, bytes: r.bytes()?.to_vec() },
            5 => ToCore::Ended { id: r.u32()? },
            6 => ToCore::Exited { id: r.u32()?, status: r.u32()? as i32 },
            7 => ToCore::HandedOff,
            8 => ToCore::HandoffFailed { reason: r.str()? },
            10 => ToCore::Piece { id: r.u32()?, bytes: r.bytes()?.to_vec() },
            11 => ToCore::Listen,
            _ => return None,
        };
        r.end(m)
    }
}

fn size(cols: u16, rows: u16) -> u32 {
    u32::from(cols) << 16 | u32::from(rows)
}

fn unsize(v: u32) -> (u16, u16) {
    ((v >> 16) as u16, v as u16)
}

/// How long the head of a `ToCore::Output` is: what comes before its bytes.
pub const OUTPUT_HEAD: usize = 13;

/// The head of a `ToCore::Output` of `len` bytes from Terminal `id`, framed
/// as `ToCore::encode` frames one: output read in just after it goes to the
/// Core as it was read, with no copy of it on the way.
pub fn output_head(id: u32, len: usize) -> [u8; OUTPUT_HEAD] {
    let len = len as u32;
    let mut head = [0; OUTPUT_HEAD];
    head[..4].copy_from_slice(&(len + 9).to_le_bytes());
    head[4] = 4;
    head[5..9].copy_from_slice(&id.to_le_bytes());
    head[9..].copy_from_slice(&len.to_le_bytes());
    head
}

/// Queues a `ToKeeper::Piece` of `bytes`, framed as `ToKeeper::encode`
/// frames one, with no copy of them on the way: a large screen goes to the
/// Keeper in pieces of a mebibyte.
pub fn queue_piece(queue: &mut crate::wire::Queue, id: u32, bytes: &[u8]) {
    let len = bytes.len() as u32;
    queue.push(&(len + 9).to_le_bytes());
    queue.push(&[11]);
    queue.push(&id.to_le_bytes());
    queue.push(&len.to_le_bytes());
    queue.push(bytes);
}
