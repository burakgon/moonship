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
    pub lock: RawFd,
    /// The client that asked for the Handoff: the new version answers it.
    pub requester: RawFd,
    pub terminals: Vec<TerminalState>,
    pub clients: Vec<ClientState>,
}

#[derive(Debug)]
pub struct TerminalState {
    pub id: u32,
    pub pid: i32,
    pub master: RawFd,
    pub cols: u16,
    pub rows: u16,
    pub exit_status: Option<i32>,
    /// Reading stopped until its watchers catch up.
    pub paused: bool,
    /// Its program and every process it started have closed the terminal.
    pub ended: bool,
    pub watchers: Vec<RawFd>,
    pub input: Vec<u8>,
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
        w.tag(TAG).u32(VERSION).u32(self.next_id);
        w.u32(self.listener as u32).u32(self.lock as u32).u32(self.requester as u32);
        w.u32(self.terminals.len() as u32);
        for t in &self.terminals {
            w.u32(t.id).u32(t.pid as u32).u32(t.master as u32);
            w.u32(u32::from(t.cols) << 16 | u32::from(t.rows));
            match t.exit_status {
                Some(status) => w.u32(1).u32(status as u32),
                None => w.u32(0),
            };
            w.u32(u32::from(t.paused) | u32::from(t.ended) << 1);
            w.u32(t.watchers.len() as u32);
            for &fd in &t.watchers {
                w.u32(fd as u32);
            }
            w.bytes(&t.input).bytes(&t.screen);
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
        let next_id = r.u32()?;
        let (listener, lock, requester) = (r.u32()? as RawFd, r.u32()? as RawFd, r.u32()? as RawFd);
        let mut terminals = Vec::new();
        for _ in 0..r.u32()? {
            let (id, pid, master) = (r.u32()?, r.u32()? as i32, r.u32()? as RawFd);
            let size = r.u32()?;
            let exit_status = match r.u32()? {
                0 => None,
                1 => Some(r.u32()? as i32),
                _ => return None,
            };
            let flags = r.u32()?;
            let (paused, ended) = (flags & 1 != 0, flags & 2 != 0);
            let mut watchers = Vec::new();
            for _ in 0..r.u32()? {
                watchers.push(r.u32()? as RawFd);
            }
            let input = r.bytes()?.to_vec();
            let screen = r.bytes()?.to_vec();
            let (cols, rows) = ((size >> 16) as u16, size as u16);
            terminals.push(TerminalState {
                id,
                pid,
                master,
                cols,
                rows,
                exit_status,
                paused,
                ended,
                watchers,
                input,
                screen,
            });
        }
        let mut clients = Vec::new();
        for _ in 0..r.u32()? {
            let fd = r.u32()? as RawFd;
            let inbox = r.bytes()?.to_vec();
            let outbox = r.bytes()?.to_vec();
            clients.push(ClientState { fd, inbox, outbox });
        }
        Some(State { next_id, listener, lock, requester, terminals, clients })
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
