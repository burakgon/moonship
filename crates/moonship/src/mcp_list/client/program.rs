//! A server that is a program of this computer: started as an agent starts
//! it, in a session of its own, and spoken with over its input and output, a
//! message a line. It ends as the protocol has it: its input is closed, then
//! its whole group is told to end, then made to. So is the program asked that
//! tells an agent the headers of an address.

use super::{MOST_READ, No, Over, SILENT, TOO_MUCH, WITH_AN_ERROR, Way, Within, answers, error_of};
use crate::chat::js::J;
use crate::sys;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How much of what it says beside its messages is kept: the end of it.
const LAST: usize = 8 << 10;
/// How soon a program has ended at once.
const AT_ONCE: Duration = Duration::from_secs(5);

pub struct Program<'a> {
    /// What starts it.
    starts: &'a dyn Fn() -> Command,
    within: Within,
    running: Running,
    asked: u64,
}

struct Running {
    child: Child,
    input: Option<ChildStdin>,
    heard: Receiver<Heard>,
    /// What it wrote for people, the last of it.
    said: Arc<Mutex<Vec<u8>>>,
    began: Instant,
    /// How long it lived, once it was ended.
    lived: Option<Duration>,
}

/// What its output brings.
enum Heard {
    Message(J),
    /// More than is read.
    TooMuch,
}

impl<'a> Program<'a> {
    pub fn new(starts: &'a dyn Fn() -> Command, within: Within) -> Result<Program<'a>, Over> {
        Ok(Program { starts, within, running: Running::begin(starts())?, asked: 0 })
    }

    fn send(&mut self, message: J) {
        // One that is gone is found out as its answer is waited for.
        if let Some(input) = &mut self.running.input {
            let _ = input.write_all((message.with("jsonrpc", "2.0").text() + "\n").as_bytes()).and_then(|()| input.flush());
        }
    }
}

impl Way for Program<'_> {
    fn ask(&mut self, method: &str, params: J, until: Instant) -> Result<J, No> {
        self.asked += 1;
        self.send(J::obj().with("id", self.asked).with("method", method).with("params", params));
        loop {
            let message = match self.running.heard.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Heard::Message(message)) => message,
                Ok(Heard::TooMuch) => return Err(No::Over(Over::failed(TOO_MUCH))),
                Err(RecvTimeoutError::Timeout) => return Err(No::Late),
                Err(RecvTimeoutError::Disconnected) => return Err(No::Gone),
            };
            if message.get("method").is_some() {
                // An older server may ask, too. It is told that Moonship is
                // there, and that it can do nothing for it.
                if let Some(id) = message.get("id") {
                    let answer = J::obj().with("id", id.clone());
                    self.send(if message.str("method") == Some("ping") { answer.with("result", J::obj()) } else { answer.with("error", J::obj().with("code", -32601.0).with("message", "Method not found")) });
                }
            } else if answers(&message, self.asked) {
                return match error_of(&message) {
                    Some(error) => Err(error),
                    None => Ok(message.get("result").cloned().unwrap_or_default()),
                };
            }
        }
    }

    fn tell(&mut self, method: &str) {
        self.send(J::obj().with("method", method));
    }

    fn speaks(&mut self, _: &str) {}

    fn anew(&mut self) -> Result<bool, Over> {
        self.running.end(self.within.end);
        self.running = Running::begin((self.starts)())?;
        Ok(true)
    }

    fn end(&mut self) {
        self.running.end(self.within.end);
    }

    fn why(&self, no: No) -> Over {
        self.running.why(no)
    }
}

/// The headers `tells` prints, as an agent that asks an address runs it.
pub fn headers(tells: Command, within: Within) -> Result<Vec<(String, String)>, Over> {
    let mut running = Running::begin(tells)?;
    let told = running.heard.recv_timeout(within.headers);
    running.end(within.end);
    match told {
        Ok(Heard::Message(headers)) => Ok(headers.members().iter().filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned()))).collect()),
        Ok(Heard::TooMuch) => Err(Over::failed(TOO_MUCH)),
        Err(RecvTimeoutError::Timeout) => Err(running.why(No::Late)),
        Err(RecvTimeoutError::Disconnected) => Err(running.why(No::Gone)),
    }
}

impl Running {
    fn begin(mut command: Command) -> Result<Running, Over> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = crate::cli::detached(&mut command).map_err(|error| Over::with("It could not be started.", &error.to_string()))?;
        let (tell, heard) = sync_channel(64);
        if let Some(output) = child.stdout.take() {
            std::thread::spawn(move || {
                let mut output = BufReader::new(output.take(MOST_READ as u64));
                let mut line = Vec::new();
                while matches!(output.read_until(b'\n', &mut line), Ok(1..)) {
                    // What is no message is a log on the wrong side. Several may come in one.
                    let messages = match J::parse_agent(String::from_utf8_lossy(&line).trim()) {
                        Some(J::Arr(messages)) => messages,
                        Some(message @ J::Obj(_)) => vec![message],
                        _ => Vec::new(),
                    };
                    for message in messages {
                        if tell.send(Heard::Message(message)).is_err() {
                            return;
                        }
                    }
                    line.clear();
                }
                if output.get_ref().limit() == 0 {
                    let _ = tell.send(Heard::TooMuch);
                }
            });
        }
        let said = Arc::new(Mutex::new(Vec::new()));
        if let Some(mut errors) = child.stderr.take() {
            let said = Arc::clone(&said);
            std::thread::spawn(move || {
                let mut some = [0; 4096];
                while let Ok(read @ 1..) = errors.read(&mut some) {
                    let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
                    said.extend_from_slice(&some[..read]);
                    let more = said.len().saturating_sub(LAST);
                    said.drain(..more);
                }
            });
        }
        Ok(Running { input: child.stdin.take(), child, heard, said, began: Instant::now(), lived: None })
    }

    /// What it means, once it has ended, that it gave no result.
    fn why(&self, no: No) -> Over {
        let said = String::from_utf8_lossy(&self.said.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
        // It never became the server: this program says what is missing.
        let ours = said.trim_end().lines().last().and_then(|line| line.strip_prefix("moonship: "));
        match no {
            No::Over(over) => over,
            No::Late => Over::with(SILENT, &said),
            No::Error(_, words, _) => Over::with(WITH_AN_ERROR, if words.is_empty() { &said } else { &words }),
            No::Gone | No::Status(_) if ours.is_some() => Over::failed(ours.unwrap_or_default()),
            No::Gone | No::Status(_) if self.lived.is_some_and(|lived| lived < AT_ONCE) => Over::with("It ended at once.", &said),
            No::Gone | No::Status(_) => Over::with("It ended without an answer.", &said),
        }
    }

    /// Ends it and all it started, each step in `time`.
    fn end(&mut self, time: Duration) {
        if self.lived.is_some() {
            return;
        }
        self.lived = Some(self.began.elapsed());
        drop(self.input.take());
        let group = self.child.id() as sys::Pid;
        if !self.silent(time) {
            let _ = sys::signal_group(group, sys::SIGTERM);
            self.silent(time);
        }
        // It is not collected yet, so that its number is no one else's.
        let _ = sys::signal_group(group, sys::SIGKILL);
        let _ = self.child.wait();
        // Its last words may still be on their way.
        let until = Instant::now() + Duration::from_millis(200);
        while Arc::strong_count(&self.said) > 1 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Whether its output ends within `time`, and so all that wrote there.
    fn silent(&self, time: Duration) -> bool {
        let until = Instant::now() + time;
        loop {
            match self.heard.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Heard::Message(_)) => {}
                Ok(Heard::TooMuch) | Err(RecvTimeoutError::Disconnected) => return true,
                Err(RecvTimeoutError::Timeout) => return false,
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.end(Duration::from_millis(200));
    }
}
