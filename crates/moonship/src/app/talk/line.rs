//! The line to a chat's program: its own socket on this computer, or the
//! Bridge's `Chat { id }` stream on another. One reader thread for each
//! chat a window shows; it wakes the window once for all the lines that
//! came while it slept, and connects again, with what the window holds,
//! when the line is lost.

use crate::app::connection::Connection;
use crate::chat::js::J;
use crate::wire::{self, Request};
use desktop::window::{View, Waker};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// What the reader heard.
#[derive(Debug)]
pub enum Heard {
    /// Connected, and hello said.
    Open,
    Line(J),
    /// The line is lost, or there is none; why, in words.
    Lost(String),
}

/// What a client tells the program it holds already, for it to tell only
/// what changed since.
#[derive(Debug, Clone, Default)]
pub struct Since {
    pub epoch: String,
    pub n: u64,
}

struct Shared {
    heard: Mutex<VecDeque<Heard>>,
    /// Where lines go out while there is a connection. Never locked while
    /// one is written: a slow Bridge takes its time for it, and the window
    /// asks here whether there is a connection.
    writer: Mutex<Option<Arc<UnixStream>>>,
    since: Mutex<Since>,
    alive: AtomicBool,
    /// The window it wakes: another, once the chat went there.
    waker: Mutex<Waker>,
    /// How many of its last items a hello asks for.
    last: usize,
}

impl Shared {
    fn wake(&self) {
        self.waker.lock().unwrap_or_else(PoisonError::into_inner).wake();
    }
}

/// A chat's line, for as long as a window shows the chat. What it says
/// goes out from a thread of its own, so that a long part of a file on a
/// slow Bridge never holds up the window.
pub struct Line {
    shared: Arc<Shared>,
    out: std::sync::mpsc::Sender<String>,
    /// It ends in this window: no connection is needed for what is said.
    within: bool,
}

/// The other end of a line to a conversation that lies in another: the chat of
/// that one is its program (`side`).
pub(super) struct Within {
    shared: Arc<Shared>,
    said: std::sync::mpsc::Receiver<String>,
}

impl Within {
    /// What was asked on it since this was asked last.
    pub fn said(&self) -> Vec<J> {
        self.said.try_iter().filter_map(|line| J::parse(line.trim_end())).collect()
    }

    /// Tells it something, for the chat there to take as it looks next.
    pub fn hears(&self, heard: Heard) {
        if let Ok(mut queue) = self.shared.heard.lock() {
            queue.push_back(heard);
        }
    }
}

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Line")
    }
}

/// How the window is named in what it answers.
pub fn signed() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| crate::sys::host_name().unwrap_or_else(|| "this computer".into())).clone()
}

impl Line {
    /// For tests: one that nobody is at the other end of.
    #[cfg(all(test, target_os = "linux"))]
    pub fn mute() -> Line {
        let shared = Shared { heard: Mutex::default(), writer: Mutex::default(), since: Mutex::default(), alive: AtomicBool::new(true), waker: Mutex::default(), last: super::model::LAST };
        Line { shared: Arc::new(shared), out: std::sync::mpsc::channel().0, within: false }
    }

    /// To the chat of Terminal `terminal`, or to one that follows the
    /// conversation that goes on there, started for it.
    pub fn open(view: View, route: &Connection, terminal: u32, follow: bool) -> Line {
        Self::with(view, route, terminal, follow, super::model::LAST)
    }

    /// The same for who only looks at what goes on there: the steps at work
    /// come, and one item of what was said.
    pub fn look(view: View, route: &Connection, terminal: u32, follow: bool) -> Line {
        Self::with(view, route, terminal, follow, 1)
    }

    /// The same for who only wants to know how it ended: its last few items.
    pub fn end(view: View, route: &Connection, terminal: u32, follow: bool) -> Line {
        Self::with(view, route, terminal, follow, 20)
    }

    fn with(view: View, route: &Connection, terminal: u32, follow: bool, last: usize) -> Line {
        let shared = Arc::new(Shared {
            heard: Mutex::default(),
            writer: Mutex::default(),
            since: Mutex::default(),
            alive: AtomicBool::new(true),
            waker: Mutex::new(view.waker()),
            last,
        });
        let out = outward(&shared);
        let (inner, route) = (shared.clone(), route.clone());
        let _ = std::thread::Builder::new().name("moonship-chat".into()).spawn(move || {
            let wake = || inner.wake();
            let mut delay = Duration::from_millis(100);
            let mut told = false;
            while inner.alive.load(Ordering::Acquire) {
                let lost = match connect(&route, terminal, follow) {
                    Ok(stream) => {
                        delay = Duration::from_millis(100);
                        told = false;
                        serve(&inner, stream, &wake)
                    }
                    Err(why) => why,
                };
                if !inner.alive.load(Ordering::Acquire) {
                    break;
                }
                if !told {
                    told = true;
                    hear(&inner, Heard::Lost(lost), &wake);
                }
                std::thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_secs(2));
            }
        });
        Line { shared, out, within: false }
    }

    /// To a conversation that lies in one of this window's, and the end that
    /// the chat of that one has.
    pub(super) fn within(waker: Waker) -> (Line, Within) {
        let shared = Arc::new(Shared { heard: Mutex::default(), writer: Mutex::default(), since: Mutex::default(), alive: AtomicBool::new(true), waker: Mutex::new(waker), last: super::model::LAST });
        let (out, said) = std::sync::mpsc::channel();
        (Line { shared: shared.clone(), out, within: true }, Within { shared, said })
    }

    /// Another window has the chat from now on. What was heard already waits
    /// for that one.
    pub fn wakes(&self, waker: Waker) {
        *self.shared.waker.lock().unwrap_or_else(PoisonError::into_inner) = waker;
        self.shared.wake();
    }

    /// What was heard since last asked.
    pub fn take(&self) -> Vec<Heard> {
        self.shared.heard.lock().map(|mut heard| heard.drain(..).collect()).unwrap_or_default()
    }

    /// Says a line to the program, unless there is no connection: then
    /// false, and the window says it again once there is one.
    pub fn say(&self, line: &J) -> bool {
        let connected = self.within || self.shared.writer.lock().is_ok_and(|w| w.is_some());
        connected && self.out.send(format!("{}\n", line.text())).is_ok()
    }

    /// What the window holds now, for the next connection's hello.
    pub fn hold(&self, epoch: &str, n: u64) {
        if let Ok(mut since) = self.shared.since.lock() {
            *since = Since { epoch: epoch.to_owned(), n };
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.shared.alive.store(false, Ordering::Release);
        if let Ok(mut writer) = self.shared.writer.lock()
            && let Some(stream) = writer.take()
        {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// The thread that writes the lines said, one after another.
fn outward(shared: &Arc<Shared>) -> std::sync::mpsc::Sender<String> {
    let (out, lines) = std::sync::mpsc::channel::<String>();
    let shared = shared.clone();
    let _ = std::thread::Builder::new().name("moonship-chat-out".into()).spawn(move || {
        for line in lines {
            write(&shared, &line);
        }
    });
    out
}

/// Writes a line on the connection there is. One that ends while it is
/// written, or that the window closes, is given up.
fn write(shared: &Shared, text: &str) {
    let Some(stream) = shared.writer.lock().ok().and_then(|writer| writer.clone()) else { return };
    if (&*stream).write_all(text.as_bytes()).is_err() {
        let _ = stream.shutdown(std::net::Shutdown::Both);
        if let Ok(mut writer) = shared.writer.lock() {
            // Not the one that came in its place meanwhile.
            writer.take_if(|now| Arc::ptr_eq(now, &stream));
        }
    }
}

/// The longest line the program says, and a byte more.
const LINE_MAX: u64 = (4 << 20) + 1;

fn hear(shared: &Shared, heard: Heard, wake: &dyn Fn()) {
    let Ok(mut queue) = shared.heard.lock() else { return };
    let asleep = queue.is_empty();
    queue.push_back(heard);
    drop(queue);
    if asleep {
        wake();
    }
}

/// The socket of a Terminal's chat on this computer; or, through the Bridge
/// of the computer the window shows, its stream.
fn connect(route: &Connection, terminal: u32, follow: bool) -> Result<UnixStream, String> {
    if route.remote() {
        let mut stream = route.stream(false).map_err(|_| "This computer is not connected.".to_owned())?;
        wire::send(&mut stream, &Request::Chat { id: terminal, inside: false }.encode()).map_err(|_| "This computer is not connected.".to_owned())?;
        Ok(stream)
    } else if follow {
        crate::chat::reach(terminal)
    } else {
        let path = crate::runtime::Runtime::locate().dir.join("chat").join(format!("{terminal}.sock"));
        UnixStream::connect(path).map_err(|_| "The chat’s program does not answer.".to_owned())
    }
}

/// Says hello, then reads lines until the line is lost; why it was.
fn serve(shared: &Shared, stream: UnixStream, wake: &dyn Fn()) -> String {
    let Ok(writer) = stream.try_clone() else { return "The chat could not be read.".into() };
    let since = shared.since.lock().map(|s| s.clone()).unwrap_or_default();
    let mut hello = J::obj()
        .with("hello", 1u64)
        .with("app", format!("{} {}", if cfg!(target_os = "linux") { "linux" } else { "mac" }, env!("CARGO_PKG_VERSION")))
        .with("by", signed())
        .with("last", shared.last as u64)
        .with("around", true)
        .with("folded", true);
    if !since.epoch.is_empty() {
        hello.set("since", J::obj().with("epoch", since.epoch.as_str()).with("n", since.n));
    }
    // Hello goes first, before anything the window asks.
    let mut writer = writer;
    if writer.write_all(format!("{}\n", hello.text()).as_bytes()).is_err() {
        return "The chat could not be reached.".into();
    }
    if let Ok(mut held) = shared.writer.lock() {
        *held = Some(Arc::new(writer));
    }
    // Closed while it connected: nothing would end it after this.
    if !shared.alive.load(Ordering::Acquire) {
        return String::new();
    }
    hear(shared, Heard::Open, wake);
    let mut reader = BufReader::with_capacity(64 << 10, stream);
    let mut text = Vec::new();
    loop {
        text.clear();
        match (&mut reader).take(LINE_MAX).read_until(b'\n', &mut text) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(line) = std::str::from_utf8(&text) else { continue };
        let Some(value) = J::parse(line.trim_end()) else { continue };
        if let Some(error) = value.str("error").filter(|_| value.get("re").is_none()) {
            let error = error.to_owned();
            if let Ok(mut held) = shared.writer.lock() {
                held.take();
            }
            return error;
        }
        hear(shared, Heard::Line(value), wake);
    }
    if let Ok(mut held) = shared.writer.lock() {
        held.take();
    }
    "The connection to the chat was lost.".into()
}

use std::io::Read as _;

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(writer: Option<UnixStream>, alive: bool) -> Arc<Shared> {
        Arc::new(Shared { heard: Mutex::default(), writer: Mutex::new(writer.map(Arc::new)), since: Mutex::default(), alive: AtomicBool::new(alive), waker: Mutex::default(), last: super::super::model::LAST })
    }

    /// A part of a file on its way to a program that reads nothing for now,
    /// as over a slow connection: what is said beside it, and closing the
    /// chat, waited until it was written, and the window stood still.
    #[test]
    fn what_is_said_beside_a_long_part_and_closing_the_line_wait_for_nothing() {
        let (here, mut there) = UnixStream::pair().unwrap();
        let shared = shared(Some(here), true);
        let line = Line { out: outward(&shared), shared, within: false };
        assert!(line.say(&J::obj().with("data", "x".repeat(8 << 20))));
        there.read_exact(&mut [0]).unwrap();
        let (told, over) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let said = line.say(&J::obj().with("do", "draft"));
            drop(line);
            let _ = told.send(said);
        });
        assert_eq!(over.recv_timeout(crate::patience::PATIENCE), Ok(true));
    }

    /// A chat closed at the moment its line connects: the line went on
    /// unseen for as long as the chat did, and kept all it was told.
    #[test]
    fn a_line_closed_as_it_connects_ends_there() {
        let (here, there) = UnixStream::pair().unwrap();
        let shared = shared(None, false);
        let (told, over) = std::sync::mpsc::channel();
        std::thread::spawn(move || told.send(serve(&shared, here, &|| {})));
        assert!(over.recv_timeout(crate::patience::PATIENCE).is_ok());
        drop(there);
    }
}
