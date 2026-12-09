//! What a Core hands to its next version: the number of every open file the
//! next version must adopt, and everything the Core knows. It travels as one
//! frame in an unlinked file, so the next version can read all of it before
//! the running one commits to exec (ADR-0005).

use crate::wire::{self, Reader, Writer};
use std::io::Read;
use std::os::fd::RawFd;

/// Bumped whenever the encoding changes. A version reads every format it
/// was released to accept, and refuses the rest before anything is lost.
pub const VERSION: u32 = 1;
const TAG: u8 = b'H';

#[derive(Debug)]
pub struct State {
    pub next_id: u32,
    pub listener: RawFd,
    /// The socket pair to the Keeper, with what was half read or unsent.
    pub keeper: RawFd,
    pub keeper_inbox: Vec<u8>,
    pub keeper_outbox: Vec<u8>,
    /// The client that asked for the Handoff: the new version answers it.
    pub requester: RawFd,
    pub terminals: Vec<TerminalState>,
    pub clients: Vec<ClientState>,
}

#[derive(Debug)]
pub struct TerminalState {
    pub id: u32,
    pub pid: i32,
    pub cols: u16,
    pub rows: u16,
    pub exit_status: Option<i32>,
    pub paused: bool,
    pub ended: bool,
    pub watchers: Vec<RawFd>,
    /// Clients waiting for the program to exit.
    pub waiters: Vec<RawFd>,
    /// Bytes of output received so far, and how many the Keeper's
    /// checkpoint covers.
    pub received: u64,
    pub checkpointed: u64,
    /// The screen as terminal output; see `vt::Screen::snapshot`.
    pub screen: Vec<u8>,
}

#[derive(Debug)]
pub struct ClientState {
    pub fd: RawFd,
    pub inbox: Vec<u8>,
    pub outbox: Vec<u8>,
}

impl State {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(TAG).u32(VERSION).u32(self.next_id).u32(self.listener as u32);
        w.u32(self.keeper as u32).bytes(&self.keeper_inbox).bytes(&self.keeper_outbox);
        w.u32(self.requester as u32).u32(self.terminals.len() as u32);
        for t in &self.terminals {
            w.u32(t.id).u32(t.pid as u32).u32(u32::from(t.cols) << 16 | u32::from(t.rows));
            w.u32(t.exit_status.is_some() as u32 | (t.paused as u32) << 1 | (t.ended as u32) << 2);
            w.u32(t.exit_status.unwrap_or(0) as u32);
            w.u32(t.watchers.len() as u32);
            for &fd in &t.watchers {
                w.u32(fd as u32);
            }
            w.u32(t.waiters.len() as u32);
            for &fd in &t.waiters {
                w.u32(fd as u32);
            }
            w.u64(t.received).u64(t.checkpointed).bytes(&t.screen);
        }
        w.u32(self.clients.len() as u32);
        for c in &self.clients {
            w.u32(c.fd as u32).bytes(&c.inbox).bytes(&c.outbox);
        }
        w.finish()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut buf = bytes.to_vec();
        let message = match wire::take_frame(&mut buf) {
            Ok(Some(message)) if buf.is_empty() => message,
            _ => return Err("the handoff state is not one whole frame".into()),
        };
        let mut r = Reader(&message);
        if r.u8() != Some(TAG) {
            return Err("this is not a handoff state".into());
        }
        match r.u32() {
            Some(VERSION) => {}
            Some(v) => return Err(format!("handoff state version {v} is not supported (this version reads {VERSION})")),
            None => return Err("the handoff state is truncated".into()),
        }
        Self::fields(&mut r).and_then(|state| r.end(state)).ok_or_else(|| "the handoff state is malformed".into())
    }

    fn fields(r: &mut Reader) -> Option<Self> {
        let (next_id, listener) = (r.u32()?, r.u32()? as RawFd);
        let (keeper, keeper_inbox, keeper_outbox) = (r.u32()? as RawFd, r.bytes()?.to_vec(), r.bytes()?.to_vec());
        let requester = r.u32()? as RawFd;
        let mut terminals = Vec::new();
        for _ in 0..r.u32()? {
            let (id, pid, size) = (r.u32()?, r.u32()? as i32, r.u32()?);
            let (flags, status) = (r.u32()?, r.u32()? as i32);
            let mut watchers = Vec::new();
            for _ in 0..r.u32()? {
                watchers.push(r.u32()? as RawFd);
            }
            let mut waiters = Vec::new();
            for _ in 0..r.u32()? {
                waiters.push(r.u32()? as RawFd);
            }
            let (received, checkpointed, screen) = (r.u64()?, r.u64()?, r.bytes()?.to_vec());
            terminals.push(TerminalState {
                id,
                pid,
                cols: (size >> 16) as u16,
                rows: size as u16,
                exit_status: (flags & 1 != 0).then_some(status),
                paused: flags & 2 != 0,
                ended: flags & 4 != 0,
                watchers,
                waiters,
                received,
                checkpointed,
                screen,
            });
        }
        let mut clients = Vec::new();
        for _ in 0..r.u32()? {
            let (fd, inbox, outbox) = (r.u32()? as RawFd, r.bytes()?.to_vec(), r.bytes()?.to_vec());
            clients.push(ClientState { fd, inbox, outbox });
        }
        Some(State { next_id, listener, keeper, keeper_inbox, keeper_outbox, requester, terminals, clients })
    }
}

/// `moonship core --check-handoff`: run by the version being handed to,
/// before the running version commits. Reads the state from standard input
/// and succeeds only if this version can take it over.
pub fn check() -> Result<(), String> {
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    State::decode(&bytes).map(drop)
}
