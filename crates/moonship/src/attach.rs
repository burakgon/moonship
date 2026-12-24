//! `moonship attach`: a Terminal shown inside the terminal the command runs
//! in. The Core's screen is copied once and then kept in step with the
//! program's output; the copy is painted onto this terminal, and what is
//! typed goes to the program.

use crate::cli;
use crate::sys::{self, EV_ADD, EVFILT_READ, EVFILT_SIGNAL, Kevent, Kqueue};
use crate::wire::{self, Queue, Reply, Request};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::ManuallyDrop;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// Ctrl-\ detaches, as in dtach and abduco.
const DETACH: u8 = 0x1c;
/// The same key as the kitty keyboard protocol writes it.
const DETACH_KITTY: &[u8] = b"\x1b[92;5u";
/// Frames are painted at most this often.
const FRAME: Duration = Duration::from_millis(8);
/// How long painting waits for a program that is drawing a synchronized
/// frame before it paints anyway.
const SYNC_TIMEOUT: Duration = Duration::from_millis(150);

pub fn run(id: u32) -> Result<(), String> {
    let mut stream = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    cli::for_output(&stream);
    wire::send(&mut stream, &Request::Attach { id }.encode()).map_err(|e| e.to_string())?;
    let first = wire::receive(&mut stream, wire::MAX_FRAME).map_err(|e| e.to_string())?;
    let (screen, owed) = match Reply::decode(&first) {
        Some(Reply::Attached { cols, rows, len }) => (vt::Screen::new(cols, rows), len),
        Some(Reply::Done) => return Ok(()),
        Some(Reply::Failed { reason }) => return Err(reason),
        other => return Err(format!("unexpected reply: {other:?}")),
    };
    let writer = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    let raw = sys::RawMode::enter(0).map_err(|e| format!("this is not a terminal: {e}"))?;
    let mut session = Session {
        id,
        stream,
        inbox: Queue::default(),
        writer,
        pending: VecDeque::new(),
        screen,
        owed,
        painter: vt::Painter::default(),
        out: io::stdout().lock(),
        dirty: true,
        painted: Instant::now() - FRAME,
        synchronized: None,
    };
    let _ = session.out.write_all(b"\x1b[?1049h");
    let result = session.follow();
    let release = session.painter.release();
    let _ = session.out.write_all(&release);
    let _ = session.out.write_all(b"\x1b[?1049l");
    let _ = session.out.flush();
    drop(raw);
    result.map_err(|e| e.to_string())
}

struct Session {
    id: u32,
    /// The Attach: the screen's changes, in order.
    stream: UnixStream,
    inbox: Queue,
    /// Requests: what is typed, and resizes.
    writer: UnixStream,
    /// Those not answered yet, in order: whether each was typed.
    pending: VecDeque<bool>,
    screen: vt::Screen,
    /// Bytes of the screen the Core is still sending: nothing is painted
    /// until they have all come.
    owed: u64,
    painter: vt::Painter,
    out: io::StdoutLock<'static>,
    dirty: bool,
    painted: Instant,
    /// When the program began the synchronized frame it is drawing.
    synchronized: Option<Instant>,
}

impl Session {
    fn follow(&mut self) -> io::Result<()> {
        loop {
            match self.serve() {
                Err(e) if crate::bridge::selected().is_some() && interrupted(&e) => {
                    if !self.resume()? {
                        return Ok(());
                    }
                }
                result => return result,
            }
        }
    }

    // Keep the last screen. While the route is down, drain input (including
    // detach) but never queue it for later execution on the host.
    fn resume(&mut self) -> io::Result<bool> {
        let host = crate::bridge::selected().unwrap();
        self.out.write_all(&self.painter.release())?;
        self.out.write_all(b"\x1b[H\x1b[2K\x1b[7m Offline  |  Ctrl-\\ detaches \x1b[0m")?;
        self.out.flush()?;
        let q = Kqueue::new()?;
        q.change(0, EVFILT_READ, EV_ADD, 0)?;
        let mut events = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 2];
        let mut pause = Duration::from_millis(20);
        loop {
            if q.wait(&mut events, Some(pause))? > 0 {
                if !self.typed(false)? {
                    return Ok(false);
                }
                continue;
            }
            if host.state() == "restarted" {
                return Err(io::Error::other("remote computer restarted, choose the Terminal again"));
            }
            if let Ok(mut stream) = host.stream()
                && let Ok(writer) = host.stream()
            {
                cli::for_output(&stream);
                if wire::send(&mut stream, &Request::Attach { id: self.id }.encode()).is_ok() {
                    self.writer = writer;
                    self.pending.clear();
                    self.stream = stream;
                    self.inbox = Queue::default();
                    self.owed = u64::MAX;
                    self.dirty = false;
                    self.synchronized = None;
                    return Ok(true);
                }
            }
            pause = (pause * 2).min(Duration::from_millis(400));
        }
    }

    fn serve(&mut self) -> io::Result<()> {
        let kq = Kqueue::new()?;
        let socket = self.stream.as_raw_fd();
        sys::set_nonblocking(socket)?;
        kq.change(0, EVFILT_READ, EV_ADD, 0)?;
        kq.change(socket as usize, EVFILT_READ, EV_ADD, 0)?;
        kq.change(sys::SIGWINCH as usize, EVFILT_SIGNAL, EV_ADD, 0)?;
        if crate::bridge::selected().is_some() {
            kq.change(self.writer.as_raw_fd() as usize, EVFILT_READ, EV_ADD, 0)?;
        }
        self.fit()?;
        let mut events = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 8];
        loop {
            self.paint_if_due()?;
            let timeout = (self.dirty && self.owed == 0).then(|| self.wait_for_paint());
            let n = kq.wait(&mut events, timeout)?;
            for event in &events[..n] {
                let more = match (event.filter, event.ident) {
                    (EVFILT_READ, 0) => self.typed(self.owed != u64::MAX)?,
                    (EVFILT_READ, fd) if fd == self.writer.as_raw_fd() as usize => {
                        self.ack()?;
                        true
                    }
                    (EVFILT_READ, _) => self.changed()?,
                    _ => {
                        self.fit()?;
                        true
                    }
                };
                if !more {
                    return Ok(());
                }
            }
        }
    }

    /// How long until the next frame may be painted.
    fn wait_for_paint(&self) -> Duration {
        let frame = FRAME.saturating_sub(self.painted.elapsed());
        match self.synchronized {
            Some(since) => frame.max(SYNC_TIMEOUT.saturating_sub(since.elapsed())),
            None => frame,
        }
    }

    fn paint_if_due(&mut self) -> io::Result<()> {
        let synchronized = self.screen.modes().synchronized;
        self.synchronized = match (synchronized, self.synchronized) {
            (true, None) => Some(Instant::now()),
            (true, since) => since,
            (false, _) => None,
        };
        let waiting = self.synchronized.is_some_and(|since| since.elapsed() < SYNC_TIMEOUT);
        if self.dirty && self.owed == 0 && !waiting && self.painted.elapsed() >= FRAME {
            let frame = self.painter.paint(&self.screen);
            self.out.write_all(&frame)?;
            self.out.flush()?;
            self.dirty = false;
            self.painted = Instant::now();
        }
        Ok(())
    }

    /// Sends what was typed to the program; `false` once detached.
    fn typed(&mut self, online: bool) -> io::Result<bool> {
        let mut buf = [0; 64 * 1024];
        // Standard input, unbuffered and left open.
        let mut stdin = ManuallyDrop::new(stdin_file());
        let n = stdin.read(&mut buf)?;
        if n == 0 {
            return Ok(false);
        }
        let typed = &buf[..n];
        let detach = typed.iter().position(|&b| b == DETACH).into_iter().chain(find(typed, DETACH_KITTY)).min();
        let send = &typed[..detach.unwrap_or(n)];
        if online && !send.is_empty() {
            self.ask(&Request::Write { id: self.id, bytes: send.to_vec() })?;
        }
        Ok(detach.is_none())
    }

    /// Takes in the screen's changes; `false` once its program is done.
    fn changed(&mut self) -> io::Result<bool> {
        let mut buf = [0; 64 * 1024];
        let mut closed = false;
        for _ in 0..8 {
            match self.stream.read(&mut buf) {
                Ok(0) => {
                    closed = true;
                    break;
                }
                Ok(n) => self.inbox.push(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        loop {
            let frame =
                self.inbox.take_frame(wire::MAX_FRAME).map_err(|()| io::Error::new(io::ErrorKind::InvalidData, "frame too large"))?;
            let Some(frame) = frame else {
                if closed && crate::bridge::selected().is_some() {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                return Ok(!closed);
            };
            match Reply::decode(&frame) {
                Some(Reply::Output { bytes }) => {
                    self.screen.feed(&bytes);
                    // Answers to the program's queries come from the Core,
                    // never from here.
                    self.screen.take_events();
                    self.owed = self.owed.saturating_sub(bytes.len() as u64);
                }
                // The Core starts over: after a resize, or when this fell
                // behind.
                Some(Reply::Attached { cols, rows, len }) => {
                    self.screen = vt::Screen::new(cols, rows);
                    self.owed = len;
                    self.painter.forget_rows();
                }
                Some(Reply::Done) => return Ok(false),
                Some(Reply::Failed { reason }) => return Err(io::Error::other(reason)),
                _ => {}
            }
            self.dirty = true;
        }
    }

    /// Gives the Terminal this terminal's size.
    fn fit(&mut self) -> io::Result<()> {
        let size = sys::window_size(1)?;
        if size.ws_col > 0 && size.ws_row > 0 && (size.ws_col, size.ws_row) != self.screen.size() {
            // The size of a cell in pixels, if this terminal tells its own.
            let cell = (size.ws_xpixel > 0 && size.ws_ypixel > 0).then(|| (size.ws_xpixel / size.ws_col, size.ws_ypixel / size.ws_row));
            self.ask(&Request::Resize { id: self.id, cols: size.ws_col, rows: size.ws_row, cell, colors: None })?;
        }
        Ok(())
    }

    /// Asks the Core on the request connection.
    fn ask(&mut self, request: &Request) -> io::Result<()> {
        wire::send(&mut self.writer, &request.encode())?;
        self.pending.push_back(matches!(request, Request::Write { .. }));
        // Keep typing independent of network latency. Bound the number
        // of outstanding acknowledgements even during a large paste.
        if crate::bridge::selected().is_some() && self.pending.len() < 64 {
            return Ok(());
        }
        self.ack()
    }

    /// Hears how what was asked first went. Where nobody has what was typed,
    /// as words for an agent asleep, why stands over the screen until that
    /// changes. A Terminal that is gone says so itself, as its screen ends.
    fn ack(&mut self) -> io::Result<()> {
        let reply = wire::receive(&mut self.writer, wire::MAX_FRAME)?;
        if self.pending.pop_front() == Some(true)
            && let Some(Reply::Failed { reason }) = Reply::decode(&reply)
        {
            self.out.write_all(format!("\x1b7\x1b[H\x1b[0;7m\x1b[2K {reason}  |  Ctrl-\\ detaches \x1b[0m\x1b8").as_bytes())?;
            self.out.flush()?;
            self.painter.forget_rows();
        }
        Ok(())
    }
}

fn interrupted(e: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(e.kind(), UnexpectedEof | BrokenPipe | ConnectionReset | ConnectionAborted | NotConnected | TimedOut)
}

/// Where `needle` first occurs in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Standard input as a file, read without std's buffering.
fn stdin_file() -> File {
    #[allow(unsafe_code)]
    // SAFETY: descriptor 0 stays open for the whole process; the caller
    // never drops the file, so it is never closed.
    unsafe {
        File::from_raw_fd(0)
    }
}
