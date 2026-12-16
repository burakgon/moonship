//! An agent's process: started without its interface, with pipes, in a
//! process group of its own and carrying the chat's mark in its
//! environment; read line by line without ever blocking the program,
//! written to by a thread of its own, and ended as a whole.

use crate::sys;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The variable that marks everything an agent of chat runs, so that
/// what it leaves behind can be found: its value is the chat.
pub const MARK: &str = "MOONSHIP_CHAT";
/// The longest line an agent may send: longer ones are dropped whole.
const LINE_MAX: usize = 64 << 20;
/// How much of what an agent says on its standard error is kept.
const ERR_KEPT: usize = 4096;
/// How long an agent has to leave once told to, before it is killed.
pub const GRACE: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct Process {
    child: Child,
    pub pid: sys::Pid,
    out: Option<ChildStdout>,
    err: Option<ChildStderr>,
    writer: Option<mpsc::Sender<Vec<u8>>>,
    line: Vec<u8>,
    long: bool,
    /// The end of what it said on its standard error.
    pub said: Vec<u8>,
    /// Its wait status, once it is gone and collected.
    pub status: Option<i32>,
    /// When its standard output ended.
    closed: Option<Instant>,
    /// Where both sides' lines are kept, when `MOONSHIP_CHAT_RECORD` names
    /// a file: for trying a real agent.
    record: Option<std::fs::File>,
    began: Instant,
}

impl Process {
    /// Starts `command` with pipes, in a group of its own, with `chat` as
    /// its mark.
    pub fn start(mut command: Command, chat: &str) -> io::Result<Process> {
        command
            .env(MARK, chat)
            .env_remove("OSC7577_TOKEN")
            .env_remove("PROGRAM_RESUME_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = command.spawn()?;
        let pid = child.id() as sys::Pid;
        sys::provider_group(pid);
        let out = child.stdout.take();
        let err = child.stderr.take();
        for fd in out.as_ref().map(AsRawFd::as_raw_fd).into_iter().chain(err.as_ref().map(AsRawFd::as_raw_fd)) {
            sys::set_nonblocking(fd)?;
        }
        let mut stdin = child.stdin.take().ok_or_else(|| io::Error::other("no input"))?;
        let (send, lines) = mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new().name("agent-input".into()).spawn(move || {
            for bytes in lines {
                if stdin.write_all(&bytes).and_then(|()| stdin.flush()).is_err() {
                    break;
                }
            }
        })?;
        let record = std::env::var_os("MOONSHIP_CHAT_RECORD").and_then(|path| std::fs::OpenOptions::new().create(true).append(true).open(path).ok());
        Ok(Process { child, pid, out, err, writer: Some(send), line: Vec::new(), long: false, said: Vec::new(), status: None, closed: None, record, began: Instant::now() })
    }

    fn keep(&mut self, from: &str, line: &str) {
        if let Some(file) = self.record.as_mut() {
            let seconds = self.began.elapsed().as_secs_f64();
            let _ = writeln!(file, "{{\"t\":{seconds:.3},\"from\":\"{from}\",\"line\":{line}}}");
        }
    }

    pub fn fds(&self) -> Vec<RawFd> {
        self.out.iter().map(AsRawFd::as_raw_fd).chain(self.err.iter().map(AsRawFd::as_raw_fd)).collect()
    }

    /// Writes a line to the agent, in order, without waiting for it.
    pub fn say(&mut self, line: &str) -> bool {
        self.keep("host", line);
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        self.writer.as_ref().is_some_and(|w| w.send(bytes).is_ok())
    }

    /// Ends its input: an agent that reads to the end leaves.
    pub fn close_input(&mut self) {
        self.writer = None;
    }

    /// What `fd` has now: the whole lines of its standard output, as text
    /// where a byte is no UTF-8.
    pub fn read(&mut self, fd: RawFd) -> Vec<String> {
        let mut lines = Vec::new();
        let mut buffer = [0u8; 64 << 10];
        if self.err.as_ref().is_some_and(|e| e.as_raw_fd() == fd) {
            loop {
                match self.err.as_mut().map(|e| e.read(&mut buffer)) {
                    Some(Ok(0)) => {
                        self.err = None;
                        break;
                    }
                    Some(Ok(n)) => {
                        self.said.extend_from_slice(&buffer[..n]);
                        let excess = self.said.len().saturating_sub(ERR_KEPT);
                        self.said.drain(..excess);
                    }
                    Some(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Some(Err(e)) if e.kind() == io::ErrorKind::WouldBlock => break,
                    _ => {
                        self.err = None;
                        break;
                    }
                }
            }
            return lines;
        }
        while let Some(out) = self.out.as_mut() {
            match out.read(&mut buffer) {
                Ok(0) => {
                    self.out = None;
                    self.closed = Some(Instant::now());
                    break;
                }
                Ok(n) => {
                    for &byte in &buffer[..n] {
                        if byte == b'\n' {
                            if !std::mem::take(&mut self.long) {
                                let line = String::from_utf8_lossy(&self.line).into_owned();
                                if self.record.is_some() && line.starts_with('{') {
                                    self.keep("agent", &line);
                                }
                                lines.push(line);
                            }
                            self.line.clear();
                        } else if self.line.len() < LINE_MAX {
                            self.line.push(byte);
                        } else {
                            self.long = true;
                            self.line.clear();
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    self.out = None;
                    self.closed = Some(Instant::now());
                    break;
                }
            }
        }
        lines
    }

    /// Whether it is proven gone: its output ended and it was collected.
    pub fn gone(&mut self) -> bool {
        if self.status.is_some() {
            return true;
        }
        if self.out.is_none()
            && let Ok(Some(status)) = self.child.try_wait()
        {
            use std::os::unix::process::ExitStatusExt;
            self.status = Some(status.into_raw());
            sys::provider_group(0);
            return true;
        }
        false
    }

    /// Since when its output has ended, if it has.
    pub fn closed(&self) -> Option<Instant> {
        self.closed
    }

    /// Ends it and all of its group: TERM, a grace, then KILL; waits for
    /// it, so that it is proven gone when this returns.
    pub fn end(&mut self) {
        self.close_input();
        if self.status.is_some() {
            let _ = sys::signal_group(self.pid, sys::SIGKILL);
            return;
        }
        let _ = sys::signal_group(self.pid, sys::SIGTERM);
        let until = Instant::now() + GRACE;
        while Instant::now() < until {
            if let Ok(Some(status)) = self.child.try_wait() {
                use std::os::unix::process::ExitStatusExt;
                self.status = Some(status.into_raw());
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = sys::signal_group(self.pid, sys::SIGKILL);
        if self.status.is_none() {
            use std::os::unix::process::ExitStatusExt;
            self.status = self.child.wait().ok().map(|s| s.into_raw());
        }
        sys::provider_group(0);
    }

    /// What its status says, in words.
    pub fn exit_words(&self) -> String {
        match self.status {
            Some(status) if status & 0x7f == 0 => format!("exit status {}", (status >> 8) & 0xff),
            Some(status) => format!("signal {}", status & 0x7f),
            None => "no status".into(),
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.status.is_none() {
            self.end();
        }
    }
}
