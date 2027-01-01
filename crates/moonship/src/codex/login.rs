//! The server a person's Codex share goes on past a log-out of the Mac, as
//! Moonship's Keeper does, and then runs the commands of every conversation
//! where no account and no keychain is (`login`, ADR-0052). A command of
//! Codex's own begins it anew, `codex app-server daemon restart`: Codex in a
//! Terminal and a chat of its own find the new one by themselves and go on.
//! What a conversation is at would end with the old one, so only a server
//! that is at nothing is begun anew.

use super::{SOCKET, home_of, socket};
use crate::agents::Agent;
use crate::chat::Socket;
use crate::chat::js::J;
use crate::runtime::Runtime;
use crate::sys::{self, Pid};
use crate::{login, profiles, usage};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How often the App looks. One at work is begun anew once it rests; and
/// what keeps Codex up to date begins a server in the login it is of itself.
const EVERY: Duration = Duration::from_secs(60);

/// How long Codex's command may take. It waits a minute for a turn to end and
/// cuts it then: ended well before, it cuts none, and the server ends by
/// itself once the turn has.
const ENDS: Duration = Duration::from_secs(20);

/// For tests only: both of these, in milliseconds.
const TIMES_STAND_IN: &str = "MOONSHIP_TEST_CODEX_LOGIN_MS";

fn times() -> (Duration, Duration) {
    let given = std::env::var(TIMES_STAND_IN).ok().and_then(|told| {
        let (every, ends) = told.split_once(' ')?;
        Some((Duration::from_millis(every.parse().ok()?), Duration::from_millis(ends.parse().ok()?)))
    });
    given.unwrap_or((EVERY, ENDS))
}

/// How long the App waits before it brings Terminals back, so that a Codex
/// in one of them joins the new server at once.
const WAITS: Duration = Duration::from_secs(5);

/// How long a server may take to tell what it is at.
const TELLS: Duration = Duration::from_secs(3);

/// What a Terminal gives its programs of Moonship: a hook of Codex's tells
/// the agent by them that it is there. The new server has them as the old
/// one had.
const MARKS: [&str; 5] = ["MOONSHIP_RUNTIME_DIR", "MOONSHIP_TERMINAL", "MOONSHIP_SETTINGS", "MOONSHIP_EXE", "MOONSHIP_GUIDE"];

type Marks = Vec<(&'static str, OsString)>;

/// What became of a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renewed {
    /// None is left of another login.
    Here,
    /// Something is at work there, or it does not tell: it goes on.
    Left,
    /// It ends once a turn has that began just then; nobody starts it again.
    Ends,
    /// Codex does not begin it anew, as an older one that has no such
    /// command: it goes on.
    Refused,
}

/// Looks after the servers of this computer's Codex profiles for as long as
/// the App runs. Where Terminals are about to be brought back (`before`), one
/// that another login left behind is begun anew first, if that takes no long
/// time.
pub fn watch(before: bool) {
    if !login::told_apart() {
        return;
    }
    let (tell, told) = std::sync::mpsc::channel();
    let watching = std::thread::Builder::new().name("codex-login".into()).spawn(move || {
        let mut servers = Servers::default();
        loop {
            servers.look();
            let _ = tell.send(());
            std::thread::sleep(if servers.ending.is_empty() { times().0 } else { Duration::from_secs(1).min(times().0) });
        }
    });
    if before && watching.is_ok() && profiles::read().offered(&[Agent::Codex]).iter().any(|profile| {
        let folder = home_of(Command::new(Agent::Codex.name()).envs(profile.variables()));
        folder.and_then(|home| left_behind(&home)).is_some()
    }) {
        let _ = told.recv_timeout(WAITS);
    }
}

/// What the App knows of the servers it looks after, each by the folder its
/// Codex keeps its own in.
#[derive(Default)]
struct Servers {
    /// Those of this login, and those Codex does not begin anew, by the
    /// sockets they made: not asked again.
    known: HashMap<PathBuf, (u64, i64, i64)>,
    /// Those that end once a turn has.
    ending: HashMap<PathBuf, Ending>,
}

/// A server that was told to end, or was to be told so.
struct Ending {
    /// What the next is given.
    marks: Marks,
    /// When Codex's command for it was last cut, and how often one was.
    since: Instant,
    cut: u8,
}

impl Ending {
    /// How often a command that takes too long is given another try.
    const TRIES: u8 = 5;

    fn new(marks: Marks, cut: u8) -> Self {
        Self { marks, since: Instant::now(), cut }
    }

    /// Whether the server at `path` was told, as far as can be seen, and is
    /// left to end. One that is at nothing and still there was not: the
    /// command was cut before it came to that.
    fn told(&self, path: &Path) -> bool {
        self.cut >= Self::TRIES || self.since.elapsed() < times().1 || !at_nothing(path).unwrap_or(false)
    }
}

impl Servers {
    fn look(&mut self) {
        let mut seen = HashSet::new();
        for profile in profiles::read().offered(&[Agent::Codex]).into_iter().filter(|profile| profile.reads().is_ok()) {
            let Some(program) = profile.runs().or_else(|| Agent::Codex.program()) else { continue };
            // Whose it is, and where it keeps its own, nobody knows then.
            let Ok(mut codex) = usage::command(&program, &profile.variables()) else { return };
            // The App may have been opened from a project's shell.
            super::start::shared(&mut codex, Path::new("/"));
            if let Some(home) = home_of(&codex).filter(|home| seen.insert(home.clone())) {
                self.tend(home, codex);
            }
        }
    }

    fn tend(&mut self, home: PathBuf, codex: Command) {
        let made = socket(&home.join(SOCKET)).and_then(|path| path.metadata().ok()).map(|meta| (meta.ino(), meta.ctime(), meta.ctime_nsec()));
        if made.is_some() && self.known.get(&home) == made.as_ref() {
            return;
        }
        match (listening(&home), made) {
            (None, _) => {
                // A start that took too long may have begun one or not: the
                // next look tells, and starts it once more if there is none.
                if let Some(Ending { marks, cut, .. }) = self.ending.remove(&home)
                    && run(daemon(marked(codex, &marks), "start")).is_none()
                    && cut < Ending::TRIES
                {
                    self.ending.insert(home, Ending::new(marks, cut + 1));
                }
            }
            (Some((_, pid)), Some(made)) if !login::another(pid) => {
                self.ending.remove(&home);
                self.known.insert(home, made);
            }
            (Some((path, _)), _) if self.ending.get(&home).is_some_and(|ending| ending.told(&path)) => {}
            (Some((_, pid)), made) => {
                let (marks, cut) = (marks(pid), self.ending.get(&home).map_or(0, |ending| ending.cut));
                match renew(&home, || daemon(marked(codex, &marks), "restart")) {
                    Renewed::Here | Renewed::Left => {}
                    Renewed::Ends => drop(self.ending.insert(home, Ending::new(marks, cut + 1))),
                    Renewed::Refused => drop(made.and_then(|made| self.known.insert(home, made))),
                }
            }
        }
    }
}

/// Has Codex begin its server anew in this login, by `restart`, where another
/// login of this Mac left it behind and it is at nothing: the server of the
/// Codex that keeps its own in `home`. Blocks for as long as that takes.
pub fn renew(home: &Path, restart: impl FnOnce() -> Command) -> Renewed {
    if left_behind(home).is_none() {
        return Renewed::Here;
    }
    // One at a time, the App and every chat: the next finds it done.
    let Some(_turn) = turn() else { return Renewed::Left };
    let Some(path) = left_behind(home) else { return Renewed::Here };
    if !at_nothing(&path).unwrap_or(false) {
        return Renewed::Left;
    }
    match run(restart()) {
        Some(true) => Renewed::Here,
        Some(false) => {
            eprintln!("moonship: Codex did not begin its server anew in this login");
            Renewed::Refused
        }
        None => Renewed::Ends,
    }
}

/// A command of Codex's for its server.
pub fn daemon(mut codex: Command, what: &str) -> Command {
    codex.args(["app-server", "daemon", what]);
    codex
}

/// Where the server of the Codex that keeps its own in `home` listens, and
/// its process: none where none runs.
fn listening(home: &Path) -> Option<(PathBuf, Pid)> {
    let path = socket(&home.join(SOCKET))?;
    let pid = sys::peer_pid(UnixStream::connect(&path).ok()?.as_raw_fd())?;
    Some((path, pid as Pid))
}

/// Where it listens, if it is of another login.
fn left_behind(home: &Path) -> Option<PathBuf> {
    login::told_apart().then(|| listening(home))?.filter(|(_, pid)| login::another(*pid)).map(|(path, _)| path)
}

/// Holds up whoever else of Moonship's would begin a server anew, until it
/// is dropped.
fn turn() -> Option<File> {
    let runtime = Runtime::locate();
    runtime.ensure_private().ok()?;
    let file = File::options().create(true).truncate(false).write(true).open(runtime.codex_lock()).ok()?;
    let until = Instant::now() + times().1;
    while !sys::try_lock(&file).ok()? {
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Some(file)
}

fn marks(pid: Pid) -> Marks {
    MARKS.into_iter().filter_map(|name| Some((name, sys::variable(pid, name)?))).collect()
}

/// `codex` with those of the server before it, in no folder of a person's.
fn marked(mut codex: Command, marks: &Marks) -> Command {
    codex.current_dir("/").env("PWD", "/").envs(marks.iter().map(|(name, value)| (name, value)));
    // What it runs finds `moonship` by its name, as in a Terminal.
    let ours = marks.iter().find(|(name, _)| *name == "MOONSHIP_EXE").and_then(|(_, exe)| Path::new(exe).parent());
    let path = codex.get_envs().find(|(name, _)| *name == "PATH").and_then(|(_, path)| path).unwrap_or_default();
    let folders = std::env::split_paths(path).filter(|folder| Some(folder.as_path()) != ours).chain(ours.map(Path::to_owned));
    if let Ok(path) = std::env::join_paths(folders) {
        codex.env("PATH", path);
    }
    codex
}

/// Runs a command of Codex's to its end: whether it did what it is for. None
/// where it took too long, and was ended.
fn run(mut command: Command) -> Option<bool> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
    let until = Instant::now() + times().1;
    while let Some(running) = &mut child {
        match running.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = running.kill();
                let _ = running.wait();
                return None;
            }
        }
    }
    Some(false)
}

/// Whether no conversation at the server at `path` is at anything: no turn
/// runs, no question stands and no command was left running. None where it
/// does not tell.
fn at_nothing(path: &Path) -> Option<bool> {
    let mut server = Client::join(path)?;
    let mut from = J::obj();
    loop {
        let open = server.ask("thread/loaded/list", from)?;
        for thread in open.arr("data").iter().map(J::as_str) {
            let of = || J::obj().with("threadId", thread.unwrap_or_default());
            let told = server.ask("thread/read", of())?;
            if told.get("thread")?.get("status")?.str("type")? == "active" || !server.ask("thread/backgroundTerminals/list", of())?.arr("data").is_empty() {
                return Some(false);
            }
        }
        from = match open.str("nextCursor") {
            Some(next) => J::obj().with("cursor", next),
            None => return Some(true),
        };
    }
}

/// A command that a conversation left running, as it was run, and its process
/// where that is told.
pub type Left = (String, Option<Pid>);

/// The commands that the conversation `thread` left running, where the server
/// that listens at `path` has it. None where the server does not tell.
pub fn left_running(path: &Path, thread: &str) -> Option<Vec<Left>> {
    let mut server = Client::join(path)?;
    let mut from = J::obj();
    let mut left = Vec::new();
    loop {
        let told = server.ask("thread/backgroundTerminals/list", from.with("threadId", thread))?;
        left.extend(told.arr("data").iter().map(|one| (one.str("command").unwrap_or_default().to_owned(), one.num("osPid").map(|pid| pid as Pid).filter(|pid| *pid > 1))));
        from = match told.str("nextCursor") {
            Some(next) => J::obj().with("cursor", next),
            None => return Some(left),
        };
    }
}

/// Whether a sub-agent of the conversation `thread` is at work, or one of its
/// own, where the server that listens at `path` has them. None where it does not
/// tell.
pub fn helper_works(path: &Path, thread: &str) -> Option<bool> {
    let mut server = Client::join(path)?;
    let mut from = J::obj();
    let (mut parents, mut at_work) = (HashMap::new(), Vec::new());
    loop {
        let open = server.ask("thread/loaded/list", from)?;
        for id in open.arr("data").iter().filter_map(J::as_str) {
            let Some(told) = server.ask("thread/read", J::obj().with("threadId", id)) else { continue };
            let Some(told) = told.get("thread") else { continue };
            parents.extend(super::parent(told).map(|parent| (id.to_owned(), parent.to_owned())));
            at_work.extend((told.get("status").and_then(|status| status.str("type")) == Some("active")).then(|| id.to_owned()));
        }
        from = match open.str("nextCursor") {
            Some(next) => J::obj().with("cursor", next),
            None => break,
        };
    }
    let above = |id: &String| std::iter::successors(parents.get(id), |id| parents.get(*id)).take(parents.len());
    Some(at_work.iter().any(|id| above(id).any(|parent| parent == thread)))
}

/// Has that server end them. Whether it says that it did.
pub fn end_left(path: &Path, thread: &str) -> bool {
    Client::join(path).is_some_and(|mut server| server.ask("thread/backgroundTerminals/clean", J::obj().with("threadId", thread)).is_some())
}

/// One more client of a server, for as long as it may take to tell.
struct Client {
    socket: Socket,
    heard: VecDeque<String>,
    asked: u64,
    until: Instant,
}

impl Client {
    fn join(path: &Path) -> Option<Client> {
        let mut client = Client { socket: Socket::connect(path).ok()?, heard: VecDeque::new(), asked: 0, until: Instant::now() + TELLS };
        let info = J::obj().with("name", "moonship").with("title", "Moonship").with("version", version!());
        client.ask("initialize", J::obj().with("clientInfo", info).with("capabilities", J::obj().with("experimentalApi", true)))?;
        client.socket.say(&J::obj().with("method", "initialized").text());
        Some(client)
    }

    /// What it answers; none where it refuses, or takes too long.
    fn ask(&mut self, method: &str, params: J) -> Option<J> {
        if Instant::now() >= self.until {
            return None;
        }
        self.asked += 1;
        self.socket.say(&J::obj().with("id", self.asked).with("method", method).with("params", params).text());
        loop {
            while let Some(line) = self.heard.pop_front() {
                let Some(told) = J::parse_agent(&line) else { continue };
                if told.get("method").is_none() && told.num("id") == Some(self.asked as f64) {
                    return told.get("result").cloned();
                }
            }
            if self.socket.gone() || Instant::now() >= self.until {
                return None;
            }
            // Waits a moment for something to read.
            self.heard.extend(self.socket.read());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_server_has_what_a_terminal_gave_the_old_one_and_finds_moonship() {
        let named = |command: &Command, name: &str| command.get_envs().find(|(known, _)| *known == name).and_then(|(_, value)| value).map(OsString::from);
        let mut codex = Command::new("codex");
        codex.env("PATH", "/opt/bin:/a/bin:/usr/bin");
        let marks: Marks = vec![("MOONSHIP_TERMINAL", "7".into()), ("MOONSHIP_EXE", "/a/bin/moonship".into())];
        let command = marked(codex, &marks);
        assert_eq!((named(&command, "MOONSHIP_TERMINAL"), named(&command, "PATH")), (Some("7".into()), Some("/opt/bin:/usr/bin:/a/bin".into())));
        // One a person began elsewhere had none, and gets none.
        let mut codex = Command::new("codex");
        codex.env("PATH", "/usr/bin");
        let command = marked(codex, &Marks::new());
        assert_eq!((named(&command, "MOONSHIP_EXE"), named(&command, "PATH")), (None, Some("/usr/bin".into())));
    }

    #[test]
    fn a_server_that_is_not_there_is_none_of_another_login() {
        let nowhere = Path::new("/nowhere/at/all");
        assert!(listening(nowhere).is_none());
        assert_eq!(renew(nowhere, || unreachable!("none runs")), Renewed::Here);
        assert_eq!(at_nothing(&nowhere.join("server.sock")), None);
    }
}
