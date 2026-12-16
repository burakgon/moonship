//! An agent's process: started without its interface, with pipes, in a
//! process group of its own and carrying the chat's mark in its
//! environment; read line by line without ever blocking the program,
//! written to by a thread of its own, and ended as a whole.
//!
//! Beside it runs a guard, `moonship chat --guard`, in a session of its
//! own, that holds one end of a socket the program holds the other end
//! of. When the program goes, however it goes (hung up, killed, crashed,
//! the Keeper's own end of a closed Terminal), the guard hears it: the
//! agent's group gets TERM, two seconds, KILL, and then whatever still
//! carries the chat's mark is killed. Nothing of a closed tab goes on.

use crate::sys;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The variable that marks everything an agent of chat runs, so that
/// what it leaves behind can be found: its value is the chat, a slash,
/// and the run of the agent's process.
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
    /// The program's end of the guard's socket, and the guard.
    guard: Option<(UnixStream, Child)>,
}

impl Process {
    /// Starts `command` with pipes, in a group of its own, with `chat` as
    /// its mark.
    pub fn start(mut command: Command, chat: &str) -> io::Result<Process> {
        static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let run = format!("{}.{}", std::process::id(), RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        command
            .env(MARK, format!("{chat}/{run}"))
            .env_remove("OSC7577_TOKEN")
            .env_remove("PROGRAM_RESUME_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = command.spawn()?;
        let pid = child.id() as sys::Pid;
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
        let guard = guard(pid, chat, &run).ok();
        Ok(Process { child, pid, out, err, writer: Some(send), line: Vec::new(), long: false, said: Vec::new(), status: None, closed: None, record, began: Instant::now(), guard })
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
            return true;
        }
        false
    }

    /// Since when its output has ended, if it has.
    pub fn closed(&self) -> Option<Instant> {
        self.closed
    }

    /// Ends it as `end` does, while the program goes on: the guard is told
    /// to leave what else carries the mark, a server the agent started.
    pub fn rest(&mut self) {
        self.tell_guard(b"rest");
        self.end();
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
        self.tell_guard(b"end");
    }

    /// Tells the guard the program goes on, and what to leave: "end" ends
    /// what this run of the agent left, "rest" leaves it.
    fn tell_guard(&mut self, word: &[u8]) {
        if let Some((mut socket, mut guard)) = self.guard.take() {
            let _ = socket.write_all(word);
            drop(socket);
            let _ = guard.wait();
        }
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

/// Starts the guard of the agent whose group is `group`.
fn guard(group: sys::Pid, chat: &str, run: &str) -> io::Result<(UnixStream, Child)> {
    let (ours, theirs) = UnixStream::pair()?;
    let mut command = Command::new(std::env::current_exe()?);
    command.args(["chat", "--guard", &group.to_string(), &format!("{chat}/{run}")]).stdin(Stdio::from(OwnedFd::from(theirs))).stdout(Stdio::null()).stderr(Stdio::null());
    let child = sys::detached(&mut command)?;
    Ok((ours, child))
}

/// `moonship chat --guard GROUP CHAT/RUN`: waits for the program to go or
/// to say how the agent ended, then ends what is left: the agent's group,
/// and what carries the chat's mark, of every run if the program is gone,
/// of this run if it ended the agent, of none if the agent only rests.
/// macOS hides the environment of its own programs (/bin/sh, /bin/sleep):
/// meanwhile, twice a second, what descends from the agent is noted too.
pub fn watch(group: &str, run: &str) -> Result<(), String> {
    use std::os::fd::AsFd;
    let group: sys::Pid = group.parse().map_err(|_| "not a process group")?;
    let (chat, _) = run.split_once('/').ok_or("not a run of a chat")?;
    let mut program = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().map_err(|e| e.to_string())?);
    let _ = program.set_read_timeout(Some(Duration::from_millis(500)));
    let mut said = Vec::new();
    let mut seen: std::collections::HashMap<sys::Pid, u64> = std::collections::HashMap::new();
    let mut buffer = [0u8; 64];
    note(group, &mut seen);
    loop {
        match program.read(&mut buffer) {
            Ok(0) => {
                note(group, &mut seen);
                break;
            }
            Ok(n) => said.extend_from_slice(&buffer[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => note(group, &mut seen),
            Err(_) => break,
        }
    }
    // A group is the agent's only while a process in it carries the mark
    // or was seen in it: its number may name another by now.
    let ours = || marked(run).iter().any(|&(_, g)| g == group) || seen.iter().any(|(&pid, &started)| pid == group && sys::process(pid).is_some_and(|p| p.started == started));
    if ours() {
        let _ = sys::signal_group(group, sys::SIGTERM);
        let until = Instant::now() + GRACE;
        while Instant::now() < until && ours() {
            std::thread::sleep(Duration::from_millis(50));
        }
        if ours() {
            let _ = sys::signal_group(group, sys::SIGKILL);
        }
    }
    let left: Vec<sys::Pid> = match said.as_slice() {
        b"rest" => Vec::new(),
        b"end" => marked(run).into_iter().map(|(pid, _)| pid).chain(seen.keys().copied()).collect(),
        _ => marked(&format!("{chat}/")).into_iter().map(|(pid, _)| pid).chain(seen.keys().copied()).collect(),
    };
    for pid in left {
        let same = seen.get(&pid).is_none_or(|&started| sys::process(pid).is_some_and(|p| p.started == started));
        if same {
            let _ = sys::signal_process(pid, sys::SIGKILL);
        }
    }
    Ok(())
}

/// Notes every process in the agent's group or descending from one noted,
/// with when it started, which tells it from a later one given its number.
fn note(group: sys::Pid, seen: &mut std::collections::HashMap<sys::Pid, u64>) {
    let all = processes();
    loop {
        let before = seen.len();
        for &(pid, parent, pgid) in &all {
            if !seen.contains_key(&pid) && (pgid == group || seen.contains_key(&parent))
                && let Some(p) = sys::process(pid)
            {
                seen.insert(pid, p.started);
            }
        }
        if seen.len() == before {
            break;
        }
    }
}

/// Every process: its number, its parent's and its group's.
fn processes() -> Vec<(sys::Pid, sys::Pid, sys::Pid)> {
    let mut found = Vec::new();
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = std::fs::read_dir("/proc") else { return found };
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<sys::Pid>().ok()) else { continue };
            let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
            let mut rest = stat.rsplit_once(')').map(|(_, r)| r.split_whitespace()).into_iter().flatten().skip(1);
            if let (Some(Ok(parent)), Some(Ok(pgid))) = (rest.next().map(str::parse), rest.next().map(str::parse)) {
                found.push((pid, parent, pgid));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(out) = Command::new("/bin/ps").args(["-ax", "-o", "pid=,ppid=,pgid="]).output() else { return found };
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let numbers: Vec<sys::Pid> = line.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            if let [pid, parent, pgid] = numbers[..] {
                found.push((pid, parent, pgid));
            }
        }
    }
    found
}

/// Every process of this user whose mark is `run`, or starts with it when
/// it ends in a slash, and its group.
pub fn marked(run: &str) -> Vec<(sys::Pid, sys::Pid)> {
    let mark = format!("{MARK}={run}");
    let matches = |word: &[u8]| if mark.ends_with('/') { word.starts_with(mark.as_bytes()) } else { word == mark.as_bytes() };
    let me = std::process::id() as sys::Pid;
    let mut found = Vec::new();
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = std::fs::read_dir("/proc") else { return found };
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<sys::Pid>().ok()) else { continue };
            let Ok(environ) = std::fs::read(entry.path().join("environ")) else { continue };
            if pid == me || !environ.split(|&b| b == 0).any(matches) {
                continue;
            }
            let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
            let group = stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(2)).and_then(|g| g.parse().ok()).unwrap_or(0);
            found.push((pid, group));
        }
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(out) = Command::new("/bin/ps").args(["-E", "-ww", "-ax", "-o", "pid=,pgid=,command="]).output() else { return found };
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let mut words = line.split_whitespace();
            let (Some(Ok(pid)), Some(Ok(group))) = (words.next().map(str::parse::<sys::Pid>), words.next().map(str::parse::<sys::Pid>)) else { continue };
            if pid != me && words.any(|word| matches(word.as_bytes())) {
                found.push((pid, group));
            }
        }
    }
    found
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.status.is_none() {
            self.end();
        }
        // The program lives on: the guard ends what this run left, and no
        // other run's (a socket closed without a word means the program
        // is gone).
        self.tell_guard(b"end");
    }
}
