//! The line to a chat's program: its own socket on this computer, or the
//! Bridge's `Chat { id }` stream on another. One reader thread for each
//! chat a window shows; it wakes the window once for all the lines that
//! came while it slept, and connects again, with what the window holds,
//! when the line is lost.

use crate::app::connection::Connection;
use crate::chat::js::J;
use crate::wire::{self, Request};
use desktop::window::View;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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
    writer: Mutex<Option<UnixStream>>,
    since: Mutex<Since>,
    alive: AtomicBool,
}

/// A chat's line, for as long as a window shows the chat. What it says
/// goes out from a thread of its own, so that a long part of a file on a
/// slow Bridge never holds up the window.
pub struct Line {
    shared: Arc<Shared>,
    out: std::sync::mpsc::Sender<String>,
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
    /// To the chat of Terminal `terminal`, or to one that follows the
    /// conversation that goes on there, started for it.
    pub fn open(view: View, route: &Connection, terminal: u32, follow: bool) -> Line {
        let shared = Arc::new(Shared {
            heard: Mutex::default(),
            writer: Mutex::default(),
            since: Mutex::default(),
            alive: AtomicBool::new(true),
        });
        let (out, lines) = std::sync::mpsc::channel::<String>();
        let writer = shared.clone();
        let _ = std::thread::Builder::new().name("moonship-chat-out".into()).spawn(move || {
            for line in lines {
                write(&writer, &line);
            }
        });
        let (inner, route, waker) = (shared.clone(), route.clone(), view.waker());
        let _ = std::thread::Builder::new().name("moonship-chat".into()).spawn(move || {
            let mut delay = Duration::from_millis(100);
            let mut told = false;
            while inner.alive.load(Ordering::Acquire) {
                let lost = match connect(&route, terminal, follow) {
                    Ok(stream) => {
                        delay = Duration::from_millis(100);
                        told = false;
                        serve(&inner, stream, &waker)
                    }
                    Err(why) => why,
                };
                if !inner.alive.load(Ordering::Acquire) {
                    break;
                }
                if !told {
                    told = true;
                    hear(&inner, Heard::Lost(lost), &waker);
                }
                std::thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_secs(2));
            }
        });
        Line { shared, out }
    }

    /// What was heard since last asked.
    pub fn take(&self) -> Vec<Heard> {
        self.shared.heard.lock().map(|mut heard| heard.drain(..).collect()).unwrap_or_default()
    }

    /// Says a line to the program, unless there is no connection: then
    /// false, and the window says it again once there is one.
    pub fn say(&self, line: &J) -> bool {
        let connected = self.shared.writer.lock().is_ok_and(|w| w.is_some());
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

fn write(shared: &Shared, text: &str) -> bool {
    let Ok(mut writer) = shared.writer.lock() else { return false };
    let Some(stream) = writer.as_mut() else { return false };
    if stream.write_all(text.as_bytes()).is_err() {
        let _ = stream.shutdown(std::net::Shutdown::Both);
        *writer = None;
        return false;
    }
    true
}

/// The longest line the program says, and a byte more.
const LINE_MAX: u64 = (4 << 20) + 1;

fn hear(shared: &Shared, heard: Heard, waker: &desktop::window::Waker) {
    let Ok(mut queue) = shared.heard.lock() else { return };
    let asleep = queue.is_empty();
    queue.push_back(heard);
    drop(queue);
    if asleep {
        waker.wake();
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
fn serve(shared: &Shared, stream: UnixStream, waker: &desktop::window::Waker) -> String {
    let Ok(writer) = stream.try_clone() else { return "The chat could not be read.".into() };
    let since = shared.since.lock().map(|s| s.clone()).unwrap_or_default();
    let mut hello = J::obj()
        .with("hello", 1u64)
        .with("app", format!("{} {}", if cfg!(target_os = "linux") { "linux" } else { "mac" }, env!("CARGO_PKG_VERSION")))
        .with("by", signed())
        .with("last", 60u64);
    if !since.epoch.is_empty() {
        hello.set("since", J::obj().with("epoch", since.epoch.as_str()).with("n", since.n));
    }
    // Hello goes first, before anything the window asks.
    let mut writer = writer;
    if writer.write_all(format!("{}\n", hello.text()).as_bytes()).is_err() {
        return "The chat could not be reached.".into();
    }
    if let Ok(mut held) = shared.writer.lock() {
        *held = Some(writer);
    }
    hear(shared, Heard::Open, waker);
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
        hear(shared, Heard::Line(value), waker);
    }
    if let Ok(mut held) = shared.writer.lock() {
        held.take();
    }
    "The connection to the chat was lost.".into()
}

use std::io::Read as _;
