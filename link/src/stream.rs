//! One stream of a link, both ways. Whoever opens it says first what it is
//! for, and whether what the other side sends comes packed; the other side
//! answers with one byte, and from then on it is that channel's own.

use crate::pack::{PIECE, Packer, Unpacker};
use iroh::endpoint::{ReadError, RecvStream, SendStream, VarInt, WriteError};
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// How every stream begins. The 1 of Moonship Direct has no byte of flags
/// behind it.
const MARK: &[u8; 9] = b"MSDIRECT\x02";
/// What the other side sends comes packed.
const PACKED: u8 = 1;
/// Said with the end of a connection or of a stream: whoever came may not.
pub(crate) const REFUSED: u32 = 1;
/// The most that a channel's own opening may be.
pub const OPENING: usize = 8 << 10;

/// What a stream is for, by the numbers of Moonship Direct.
pub mod channel {
    pub const LATENCY: u8 = 2;
    pub const DISPLAYS: u8 = 4;
    pub const VIDEO: u8 = 5;
    pub const INPUT: u8 = 6;
    pub const FILES: u8 = 11;
    pub const REACH: u8 = 14;
    /// Simulators and emulators: what is seen of them and what a finger does
    /// there.
    pub const DEVICES: u8 = 17;
    /// Where the other side is found, now and from then on: `Road` has it for
    /// itself.
    pub const WAY: u8 = 16;
}

/// What stands before a channel's own opening.
pub fn preface(channel: u8, packed: bool) -> Vec<u8> {
    let mut all = MARK.to_vec();
    all.extend([if packed { PACKED } else { 0 }, channel]);
    all
}

/// Which goes first where the line is short of room: what a person does and
/// sees, then what is loaded, then whole files.
fn turn(channel: u8) -> i32 {
    match channel {
        channel::INPUT => 3,
        channel::VIDEO | channel::REACH | channel::DEVICES => 1,
        channel::FILES => 0,
        _ => 2,
    }
}

/// The side that sends. Dropped without `finish` it says that the rest is
/// missing.
#[derive(Debug)]
pub struct Giver {
    to: SendStream,
    packer: Option<Packer>,
    packed: Vec<u8>,
    finished: bool,
}

impl Drop for Giver {
    fn drop(&mut self) {
        if !self.finished {
            self.end();
        }
    }
}

impl Giver {
    pub(crate) fn new(to: SendStream, channel: u8, packs: bool) -> Self {
        // It cannot fail but where the stream is over, which the next write says.
        let _ = to.set_priority(turn(channel));
        Self { to, packer: packs.then(Packer::default), packed: Vec::new(), finished: false }
    }

    pub async fn give(&mut self, plain: &[u8]) -> io::Result<()> {
        for piece in plain.chunks(PIECE) {
            let piece = match &mut self.packer {
                Some(packer) => {
                    self.packed.clear();
                    packer.pack(piece, &mut self.packed)?;
                    &self.packed
                }
                None => piece,
            };
            self.to.write_all(piece).await.map_err(unsent)?;
        }
        Ok(())
    }

    /// Nothing more comes, and all that was given arrives.
    pub fn finish(&mut self) {
        self.finished = self.to.finish().is_ok();
    }

    /// Over, and what is still on its way counts no more.
    pub fn end(&mut self) {
        let _ = self.to.reset(VarInt::from_u32(0));
    }
}

/// The side that reads.
#[derive(Debug)]
pub struct Taker {
    from: RecvStream,
    unpacker: Option<Unpacker>,
    held: Vec<u8>,
    at: usize,
    /// It gave as much as it was asked for: there may be more in it.
    full: bool,
}

impl Taker {
    pub(crate) fn new(from: RecvStream, packed: bool) -> Self {
        Self { from, unpacker: packed.then(Unpacker::default), held: Vec::new(), at: 0, full: false }
    }

    /// Reads some of what the other side sent: at least one byte, or none
    /// where it said that nothing more comes.
    pub async fn take(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if into.is_empty() {
            return Ok(0);
        }
        loop {
            if self.at < self.held.len() || self.full {
                let held = &self.held[self.at..];
                let (took, gave) = match &mut self.unpacker {
                    Some(unpacker) => unpacker.unpack(held, into)?,
                    None => {
                        let count = held.len().min(into.len());
                        into[..count].copy_from_slice(&held[..count]);
                        (count, count)
                    }
                };
                self.at += took;
                self.full = self.unpacker.is_some() && gave == into.len();
                if gave > 0 {
                    return Ok(gave);
                }
                if took == 0 && self.at < self.held.len() {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "what came cannot be unpacked"));
                }
                continue;
            }
            if !self.fetch().await? {
                return Ok(0);
            }
        }
    }

    /// Waits until something of the other side is there: an error where it
    /// ends without a word.
    pub(crate) async fn ready(&mut self) -> io::Result<()> {
        if self.at == self.held.len() && !self.fetch().await? {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }

    /// Takes the next piece off the stream: false where it has ended. Where
    /// this is not waited for to its end nothing is lost.
    async fn fetch(&mut self) -> io::Result<bool> {
        let Some(piece) = self.from.read_chunk(PIECE).await.map_err(unread)? else { return Ok(false) };
        self.held.clear();
        self.held.extend_from_slice(&piece);
        self.at = 0;
        Ok(true)
    }

    /// Exactly this much: an error where it ends before.
    pub async fn exactly(&mut self, mut into: &mut [u8]) -> io::Result<()> {
        while !into.is_empty() {
            match self.take(into).await? {
                0 => return Err(io::ErrorKind::UnexpectedEof.into()),
                count => into = &mut into[count..],
            }
        }
        Ok(())
    }

    /// Wants nothing more of it.
    pub fn end(&mut self) {
        let _ = self.from.stop(VarInt::from_u32(0));
    }

    /// Reads what stands before the channel's own opening: the channel, and
    /// whether what goes back is packed.
    pub async fn preface(&mut self) -> io::Result<(u8, bool)> {
        let mut begun = [0; MARK.len() + 2];
        self.exactly(&mut begun).await?;
        let (mark, rest) = begun.split_at(MARK.len());
        if mark != MARK {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "not a stream of Moonship's"));
        }
        Ok((rest[1], rest[0] & PACKED != 0))
    }

    /// A message with its length before it, as it came.
    pub async fn message(&mut self, most: usize) -> io::Result<Vec<u8>> {
        let mut size = [0; 4];
        self.exactly(&mut size).await?;
        let count = u32::from_be_bytes(size) as usize;
        if count == 0 || count > most {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a message of no size there is"));
        }
        let mut message = vec![0; count];
        self.exactly(&mut message).await?;
        Ok(message)
    }
}

/// Hands on all that the other side sends, to its end.
pub async fn pour(from: &mut Taker, to: &mut (impl AsyncWrite + Unpin)) -> io::Result<()> {
    let mut piece = vec![0; PIECE];
    loop {
        match from.take(&mut piece).await? {
            0 => return Ok(()),
            count => to.write_all(&piece[..count]).await?,
        }
        to.flush().await?;
    }
}

/// Sends all that comes from here, to its end.
pub async fn draw(from: &mut (impl AsyncRead + Unpin), to: &mut Giver) -> io::Result<()> {
    let mut piece = vec![0; PIECE];
    loop {
        match from.read(&mut piece).await? {
            0 => return Ok(()),
            count => to.give(&piece[..count]).await?,
        }
    }
}

/// Joins a stream with something of this computer, until both directions
/// have ended. Each may end before the other; where what comes is broken
/// off, nothing goes back any more either.
pub async fn join(
    (mut giver, mut taker): (Giver, Taker),
    mut read: impl AsyncRead + Unpin,
    mut write: impl AsyncWrite + Unpin,
) {
    let out = async move {
        // It may want no more and still send what it has.
        if draw(&mut read, &mut giver).await.is_ok() {
            giver.finish();
        }
        read
    };
    let back = async move {
        let whole = pour(&mut taker, &mut write).await.is_ok();
        let _ = write.shutdown().await;
        whole
    };
    tokio::pin!(out, back);
    tokio::select! {
        whole = &mut back => if whole { out.await; },
        _read = &mut out => { back.await; }
    }
}

/// A message with its length before it.
pub fn framed(message: &[u8]) -> Vec<u8> {
    let mut all = (message.len() as u32).to_be_bytes().to_vec();
    all.extend_from_slice(message);
    all
}

fn unsent(why: WriteError) -> io::Error {
    match why {
        // It wants nothing more: as a pipe that nobody reads.
        WriteError::Stopped(_) => io::ErrorKind::BrokenPipe.into(),
        other => io::Error::new(io::ErrorKind::ConnectionAborted, other.to_string()),
    }
}

fn unread(why: ReadError) -> io::Error {
    match why {
        ReadError::Reset(code) if code == VarInt::from_u32(REFUSED) => io::ErrorKind::PermissionDenied.into(),
        ReadError::Reset(_) => io::ErrorKind::ConnectionReset.into(),
        other => io::Error::new(io::ErrorKind::ConnectionAborted, other.to_string()),
    }
}
