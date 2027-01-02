//! The first message of a chat started on the New Work page, when
//! pictures or files go with it: sent once the chat is there, over its own
//! line as its composer sends one, the files first, in parts, then the
//! words with them. Over a Bridge the files go to the other computer so.

use crate::app::{
    attached::File,
    connection::Connection,
    talk::keyed::{self, Key},
};
use crate::chat::js::J;
use crate::sys::Waits as _;
use crate::wire::{self, Request};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// How long the chat's program may take to be there: a setup runs in it
/// first, and an agent can be slow to start.
const COMING: Duration = Duration::from_secs(90);
/// How long one answer may take: a part of a file over a slow Bridge.
const ANSWER: Duration = Duration::from_secs(60);

struct Line {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    asked: u64,
}

impl Line {
    /// The chat of Terminal `terminal`, once its program listens and has
    /// said all it says first. Over a Bridge the stream is there at once:
    /// only the chat's answer tells it is.
    fn open(route: &Connection, terminal: u32) -> Result<Line, String> {
        let until = Instant::now() + COMING;
        loop {
            match connect(route, terminal).and_then(Line::hello) {
                Ok(line) => return Ok(line),
                Err(why) if Instant::now() > until => return Err(why),
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }

    /// Says hello, and reads until the chat is ready.
    fn hello(stream: UnixStream) -> Result<Line, String> {
        stream.reads_within(Some(ANSWER)).map_err(|e| e.to_string())?;
        let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
        let hello = J::obj().with("hello", 1u64).with("app", format!("{} {}", if cfg!(target_os = "linux") { "linux" } else { "mac" }, version!())).with("by", crate::sys::host_name().unwrap_or_else(|| "this computer".into())).with("last", 0u64);
        writer.write_all(format!("{}\n", hello.text()).as_bytes()).map_err(|_| "The chat could not be reached.".to_owned())?;
        let mut line = Line { reader: BufReader::new(stream), writer, asked: 0 };
        let mut text = String::new();
        loop {
            text.clear();
            match line.reader.read_line(&mut text) {
                Ok(0) | Err(_) => return Err("The chat could not be reached.".into()),
                Ok(_) => {}
            }
            let Some(value) = J::parse(text.trim_end()) else { continue };
            if let Some(error) = value.str("error") {
                return Err(error.to_owned());
            }
            if value.flag("ready") {
                return Ok(line);
            }
        }
    }

    /// Asks, and waits for the answer to this very request.
    fn ask(&mut self, mut request: J) -> Result<J, String> {
        self.asked += 1;
        let key = format!("first-{}-{}", std::process::id(), self.asked);
        request.set("key", key.as_str());
        self.writer.write_all(format!("{}\n", request.text()).as_bytes()).map_err(|_| "The connection to the chat was lost.".to_owned())?;
        let until = Instant::now() + ANSWER;
        let mut text = String::new();
        while Instant::now() < until {
            text.clear();
            match self.reader.read_line(&mut text) {
                Ok(0) => return Err("The connection to the chat was lost.".into()),
                Ok(_) => {}
                Err(_) => return Err("The chat did not answer.".into()),
            }
            let Some(value) = J::parse(text.trim_end()) else { continue };
            match (value.str("re"), value.str("error")) {
                (Some(re), Some(error)) if re == key => return Err(error.to_owned()),
                (Some(re), None) if re == key => return Ok(value),
                (None, Some(error)) => return Err(error.to_owned()),
                _ => {}
            }
        }
        Err("The chat did not answer.".into())
    }
}

/// The chat's socket on this computer, or its stream through the Bridge.
fn connect(route: &Connection, terminal: u32) -> Result<UnixStream, String> {
    if route.remote() {
        let mut stream = route.stream(false).map_err(|_| "This computer is not connected.".to_owned())?;
        wire::send(&mut stream, &Request::Chat { id: terminal, inside: false }.encode()).map_err(|_| "This computer is not connected.".to_owned())?;
        Ok(stream)
    } else {
        let path = crate::runtime::Runtime::locate().dir.join("chat").join(format!("{terminal}.sock"));
        UnixStream::connect(path).map_err(|_| "The chat’s program does not answer.".to_owned())
    }
}

/// Sends the words with the files at `paths` and the keys that have a place in
/// them to the chat in Terminal `terminal`.
pub fn send(route: &Connection, terminal: u32, words: &str, paths: &[String], keys: &[Key]) -> Result<(), String> {
    let mut line = Line::open(route, terminal)?;
    let mut ids = vec![];
    for path in paths {
        let mut file = File::to_go(path).ok_or_else(|| format!("{path} is not there any more."))?;
        let taken = line.ask(J::obj().with("do", "file").with("name", file.name.as_str()).with("type", file.kind.as_str()).with("bytes", file.bytes))?;
        let id = taken.str("file").ok_or("The chat did not take a file.")?.to_owned();
        while file.sent < file.bytes {
            let data = file.part().ok_or_else(|| format!("{} could not be read.", file.name))?;
            let got = line.ask(J::obj().with("do", "part").with("file", id.as_str()).with("data", data))?;
            let got = got.num("got").ok_or("The chat did not take a part of a file.")? as u64;
            if got <= file.sent {
                return Err(format!("{} did not go.", file.name));
            }
            file.sent = got;
        }
        ids.push(J::from(id));
    }
    let mut message = J::obj().with("do", "send").with("text", words).with("files", J::Arr(ids)).with("when", "now");
    if !keys.is_empty() {
        message.set("secrets", keyed::given(keys));
    }
    line.ask(message).map(drop)
}
