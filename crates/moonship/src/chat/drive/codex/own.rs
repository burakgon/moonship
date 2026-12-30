//! What a chat of its own with Codex has that one following a Terminal
//! does not (ADR 0023). It finds the server every Codex of the person
//! shares, or starts it as Codex's own program does (`codex app-server
//! daemon start`, since 0.156), asks about the folder before the server
//! reads it, and begins the conversation with the first message. Codex's
//! own program joins the same conversation for the Terminal, while a turn
//! runs too: the server goes on with it whoever comes and goes.

use super::super::process::MARK;
use crate::chat::drive::Gate;
use crate::chat::js::J;
use crate::codex::apart::Apart;
use crate::projects::variables;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub const MISSING: &str = "Codex is not installed on this computer.";
pub const OLD: &str = "This Codex is too old to start as a chat. Update Codex, or start it as a Terminal.";
pub const DOWN: &str = "Codex’s server did not start. Start Codex as a Terminal.";
pub use crate::chat::failed::CODEX_SIGNED_OUT as SIGNIN;
pub const LOST: &str = "Codex no longer has this conversation. What was said stays here; the next message begins a new one.";
/// How long the server may take to start: a first start may set it up.
const COMING: Duration = Duration::from_secs(30);

/// What was chosen before the conversation began: for its start.
#[derive(Debug, Default)]
pub struct Chosen {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Option<String>,
    /// How fast it answers, by Codex's name for it.
    pub tier: Option<String>,
}

#[derive(Debug)]
pub struct Own {
    pub chat: String,
    pub gate: Gate,
    pub chosen: Chosen,
    /// `daemon start` under way: where the server listens, or why it does
    /// not.
    coming: Option<Receiver<Result<PathBuf, String>>>,
    /// What panels asked before it was found, each by its key.
    pub asked: Vec<(String, String, J)>,
    /// Where it listened when it was found last.
    pub path: Option<PathBuf>,
    /// The person's Codex is signed in to no account, and the note that says
    /// so under a message that came to nothing for it.
    pub signin: bool,
    pub signs: Option<String>,
    /// Codex's own program shows the conversation in the Terminal now: what
    /// sub-agents ask is answered there, as for one this follows.
    pub beside: bool,
    /// The note that the server does not answer, while it is shown.
    pub away: Option<String>,
    /// The conversation begun here has no name yet. Codex's own program
    /// names one by its first message; its server does not, and a list of
    /// conversations shows only those with a name.
    pub unnamed: bool,
    /// What it is to be called, where it begins with what was said before it;
    /// and the name it was given from here.
    pub to_be: Option<String>,
    pub given: Option<String>,
}

impl Own {
    pub fn new(chat: &str, folder: &str, chosen: Chosen) -> Own {
        let gate = Gate::new(crate::chat::trust::Agent::Codex, "Codex", folder, crate::chat::trust::codex_config());
        Own { chat: chat.to_owned(), gate, chosen, coming: None, asked: Vec::new(), path: None, signin: false, signs: None, beside: false, away: None, unnamed: false, to_be: None, given: None }
    }

    /// Starts looking for the server, unless that is under way: on a
    /// thread, as a first start may take a while.
    pub fn find(&mut self) {
        if self.coming.is_some() {
            return;
        }
        let (tell, told) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("codex-server".into()).spawn(move || {
            let _ = tell.send(server());
        });
        self.coming = spawned.is_ok().then_some(told);
    }

    pub fn finding(&self) -> bool {
        self.coming.is_some()
    }

    /// The server found, or why there is none, once that is known.
    pub fn found(&mut self) -> Option<Result<PathBuf, String>> {
        let result = match self.coming.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(DOWN.to_owned()),
        };
        self.coming = None;
        if let Ok(path) = &result {
            self.path = Some(path.clone());
        }
        Some(result)
    }

    /// Codex's own program for the Terminal, in the conversation's folder:
    /// it joins `thread` at the server; before there is one, it begins as
    /// chosen, with every repository of the project. What it opens or begins
    /// there goes without the `names` of another project's variables.
    pub fn terminal(&self, folder: &str, thread: &str, names: &[String]) -> Result<Command, String> {
        let program = crate::profiles::program(crate::agents::Agent::Codex).ok_or(MISSING)?;
        let mut command = crate::agents::command(&program);
        crate::codex::start::joins(&mut command, names);
        match (thread, &self.chosen.model) {
            ("", Some(model)) => {
                command.args(["-m", model]);
            }
            ("", None) => {}
            (thread, _) => {
                command.args(["resume", thread]);
            }
        }
        if thread.is_empty() {
            crate::codex::start::folders(&mut command, &[], self.gate.folders().others());
        }
        crate::codex::start::shared(&mut command, std::path::Path::new(folder));
        // It tells which conversation it holds: the Core keeps that for the
        // chat alone (parity).
        command.current_dir(folder).env("PWD", folder).env(MARK, format!("{}/terminal", self.chat)).env_remove("CODEX_THREAD_ID");
        Ok(command)
    }
}

/// What the commands of a chat in `folder` find in their environment, as
/// every other agent has it in its own: the project's variables and the ports
/// of its workspace, or what the person's shell says in their place, and
/// nothing that the `server` has of another project.
pub fn apart(folder: &str, server: Option<crate::sys::Pid>) -> Apart {
    let Some(program) = crate::profiles::program(crate::agents::Agent::Codex) else { return Apart::default() };
    let mine = crate::codex::apart::environment(&crate::agents::command(&program));
    let mut given = variables::given(folder);
    given.push(variables::GIVEN.to_owned());
    given.extend(crate::projects::ports::said().into_iter().map(str::to_owned));
    Apart::new(server, mine, given)
}

/// `codex app-server daemon start`: the server that runs, or the one it
/// starts, as its one line of JSON says; warnings go to its errors. One that
/// another login of this Mac left behind is begun anew first, where nothing
/// is at work there.
fn server() -> Result<PathBuf, String> {
    use crate::codex::login::{daemon, renew};
    let program = crate::profiles::program(crate::agents::Agent::Codex).ok_or(MISSING)?;
    let codex = || {
        let mut command = crate::agents::command(&program);
        // Not the chat's: it outlives it, as it does Codex's own program, and
        // runs the commands of every other project's.
        crate::codex::start::shared(&mut command, &std::env::current_dir().unwrap_or_default());
        command.env_remove("OSC7577_TOKEN").env_remove("CODEX_THREAD_ID").env_remove(MARK);
        command
    };
    let mut command = codex();
    // The person's list of MCP servers is in Codex's own before it is read.
    let folder = std::env::current_dir().unwrap_or_default();
    crate::mcp_list::written::before(crate::agents::Agent::Codex, &crate::mcp_list::given::environment(&command), &program, &folder);
    if let Some(home) = crate::codex::home_of(&command) {
        renew(&home, || daemon(codex(), "restart"));
    }
    command = daemon(command, "start");
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| DOWN)?;
    let (mut out, mut err) = (child.stdout.take(), child.stderr.take());
    use std::os::fd::AsRawFd;
    for fd in [out.as_ref().map(AsRawFd::as_raw_fd), err.as_ref().map(AsRawFd::as_raw_fd)].into_iter().flatten() {
        let _ = crate::sys::set_nonblocking(fd);
    }
    let (mut said, mut errors) = (Vec::new(), Vec::new());
    let until = Instant::now() + COMING;
    let mut ended = None;
    let status = loop {
        let open = drain(&mut out, &mut said) | drain(&mut err, &mut errors);
        if ended.is_none() {
            ended = child.try_wait().ok().flatten().map(|status| (status, Instant::now()));
        }
        match ended {
            // The server it started may hold its pipes: a moment for what is
            // left in them.
            Some((status, at)) if !open || at.elapsed() >= Duration::from_millis(300) => break status,
            _ if Instant::now() >= until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(DOWN.into());
            }
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let (said, errors) = (String::from_utf8_lossy(&said), String::from_utf8_lossy(&errors));
    let path = said.lines().rev().filter_map(crate::chat::js::J::parse).find_map(|line| line.str("socketPath").map(PathBuf::from));
    match path.and_then(|path| crate::codex::socket(&path)) {
        Some(path) if status.success() => Ok(path),
        // One older than 0.156 knows no such command.
        _ if errors.contains("unrecognized subcommand") => Err(OLD.into()),
        _ => Err(DOWN.into()),
    }
}

/// Reads what `pipe` has now into `into`, 64 KiB at most: whether it is
/// still open.
fn drain(pipe: &mut Option<impl std::io::Read>, into: &mut Vec<u8>) -> bool {
    let Some(reader) = pipe.as_mut() else { return false };
    let mut buffer = [0u8; 4096];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => into.extend_from_slice(&buffer[..n.min((1usize << 16).saturating_sub(into.len()))]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return true,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    *pipe = None;
    false
}

/// Where the access a person chose last in conversation `session` is kept:
/// in the person's state folder, beside what waits to be sent, for a chat
/// that opens the conversation again; nothing for a name that is not one.
fn access_path(session: &str) -> Option<PathBuf> {
    let named = !session.is_empty() && session.len() <= 128 && !session.starts_with('.') && session.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let state = crate::restore::path_of(None, std::env::var_os("XDG_STATE_HOME").as_deref(), std::env::var_os("HOME").as_deref());
    named.then_some(())?;
    Some(state?.parent()?.join("chats").join("access").join(format!("codex-{session}")))
}

/// Keeps the access a person chose in conversation `session`.
pub fn keep_access(session: &str, access: &str) {
    if let Some(path) = access_path(session) {
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(path, access);
    }
}

/// The access a person chose last in conversation `session`, if one was kept.
pub fn kept_access(session: &str) -> Option<String> {
    let path = access_path(session)?;
    let kept = std::fs::read(path).ok().filter(|bytes| bytes.len() <= 32)?;
    String::from_utf8(kept).ok().map(|kept| kept.trim().to_owned())
}
