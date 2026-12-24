//! A server that is a program of this computer: started as an agent starts
//! it, in a session of its own, and spoken with over its input and output, a
//! message a line. It ends as the protocol has it: its input is closed, then
//! its whole group is told to end, then made to.

use super::filled::Filled;
use super::{Around, HERE, LATE, MOST_READ, No, Over, TOO_MUCH, WITH_AN_ERROR, Way, Within, answers, error_of};
use crate::chat::js::J;
use crate::sys;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How much of what it says beside its messages is kept: the end of it.
const LAST: usize = 8 << 10;
/// How soon a program has ended at once.
const AT_ONCE: Duration = Duration::from_secs(5);

pub struct Program<'a> {
    filled: &'a Filled,
    around: &'a Around<'a>,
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
    pub fn new(filled: &'a Filled, around: &'a Around<'a>, within: Within) -> Result<Program<'a>, Over> {
        Ok(Program { filled, around, within, running: Running::begin(filled, around)?, asked: 0 })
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
        self.running = Running::begin(self.filled, self.around)?;
        Ok(true)
    }

    fn end(&mut self) {
        self.running.end(self.within.end);
    }

    fn why(&self, no: No) -> Over {
        let said = String::from_utf8_lossy(&self.running.said.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
        match no {
            No::Over(over) => over,
            No::Late => Over::with(LATE, &said),
            No::Error(_, words, _) => Over::with(WITH_AN_ERROR, if words.is_empty() { &said } else { &words }),
            No::Gone | No::Status(_) if self.running.lived.is_some_and(|lived| lived < AT_ONCE) => Over::with("It ended at once.", &said),
            No::Gone | No::Status(_) => Over::with("It ended without an answer.", &said),
        }
    }
}

impl Running {
    fn begin(filled: &Filled, around: &Around) -> Result<Running, Over> {
        let program = filled.command.first().map(String::as_str).unwrap_or_default();
        let missing = || Over::failed(format!("{program} is not on {HERE}."));
        let path = if program.contains('/') {
            Path::new(&around.home).join(program)
        } else {
            // Where the server has a path of its own, that comes first.
            let own = filled.values.iter().find(|(name, _)| name == "PATH");
            let own = own.and_then(|(_, path)| std::env::split_paths(path).filter(|folder| folder.is_absolute()).map(|folder| folder.join(program)).find(|file| sys::executable(file)));
            own.or_else(|| (around.find)(program)).ok_or_else(missing)?
        };
        let mut command = (around.start)(&path);
        command.args(&filled.command[1..]).envs(filled.values.iter().map(|(name, value)| (name, value))).current_dir(&around.home).env("PWD", &around.home);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = crate::cli::detached(&mut command).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => missing(),
            std::io::ErrorKind::PermissionDenied => Over::failed(format!("{program} is no program that Moonship may start.")),
            _ => Over::with(format!("{program} could not be started."), &error.to_string()),
        })?;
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
