//! Antigravity's own program in a Terminal, as far as Moonship knows it from
//! outside. It reports its Status, but neither which conversation it shows
//! nor how to resume that one. A file it holds open says which:
//! `presence/CONVERSATION.lock`, in its own folder. Those of conversations it
//! left stay there, so that only an open one counts. Beside them each running
//! Antigravity writes down where its server is heard, which its own web page
//! speaks with, and so can any other client.

use crate::chat::js::J;
use crate::{resume, sys};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// How it calls itself in its reports.
pub const APP: &str = "antigravity";

/// Where it keeps its own, in the home folder.
pub const FOLDER: &str = ".gemini/antigravity-cli";

/// Commands of its own program: its server knows nothing of them, and they
/// say nothing in a conversation.
pub const COMMANDS: [&str; 37] = [
    "add-dir", "agents", "artifact", "btw", "changelog", "clear", "config", "context", "copy", "credits", "diff", "effort", "exit", "feedback", "fork", "help", "hooks", "keybindings", "logout", "mcp",
    "model", "new", "permissions", "plugin", "projects", "quit", "record", "remote-control", "resume", "rewind", "skills", "statusline", "tasks", "thinking", "title", "usage", "voice",
];

/// What the conversation one shows is called: by the first message in it, as
/// it sets no title for its Terminal.
#[derive(Default)]
pub struct Called {
    session: String,
    title: String,
    /// How long its history was when it told of no message there yet.
    read: u64,
}

impl Called {
    /// The name of `session`, which it shows now; empty before its first
    /// message.
    pub fn by(&mut self, session: Option<&str>) -> &str {
        let session = session.unwrap_or_default();
        if self.session != session {
            *self = Called { session: session.to_owned(), ..Called::default() };
        }
        if self.title.is_empty() && !session.is_empty() {
            let (title, read) = crate::conversations::antigravity::named(session, self.read);
            (self.title, self.read) = (title.unwrap_or_default(), read);
        }
        &self.title
    }
}

/// Whether it keeps the conversation `id` in its own `folder` still: what was
/// typed in one that is gone stays in its history, and asked to open such a
/// one it begins another.
pub fn keeps(folder: &Path, id: &str) -> bool {
    std::fs::read_dir(folder.join("conversations")).is_ok_and(|files| files.flatten().any(|file| Path::new(&file.file_name()).file_stem().is_some_and(|name| name == id)))
}

/// Whether a person may have taken back what `--dangerously-skip-permissions`
/// let the one in process `pid` do, which began in microsecond `began` since
/// 1970: `Tool Permission` in its settings does that, and is written down.
/// Also where that cannot be read.
pub fn took_back(pid: sys::Pid, began: u64) -> bool {
    let Some(home) = sys::variables(pid).remove("HOME").or_else(|| std::env::var_os("HOME")) else { return true };
    let path = Path::new(&home).join(FOLDER).join("settings.json");
    match std::fs::metadata(&path).and_then(|meta| meta.modified()) {
        Ok(at) if at.duration_since(std::time::UNIX_EPOCH).is_ok_and(|at| at.as_micros() < u128::from(began)) => false,
        Ok(_) => std::fs::read_to_string(&path).ok().and_then(|text| J::parse(&text)).is_none_or(|all| all.str("toolPermission").is_some_and(|how| how != "always-proceed")),
        Err(why) => why.kind() != std::io::ErrorKind::NotFound,
    }
}

/// The conversation that resumes with `argv`, if it is one of Antigravity's.
pub fn resumes(argv: &[String]) -> Option<String> {
    match <[String; 3]>::try_from(resume::trusted(argv)?) {
        Ok([agent, how, conversation]) if agent == "agy" && how == "--conversation" => Some(conversation),
        _ => None,
    }
}

/// The command that resumes `conversation`.
pub fn resumed(conversation: &str) -> Vec<String> {
    ["agy", "--conversation", conversation].map(str::to_owned).to_vec()
}

/// Which conversation the lock at `path` is of, if it is one.
fn of(path: &Path) -> Option<&str> {
    let id = path.file_name()?.to_str()?.strip_suffix(".lock")?;
    (path.parent()?.file_name()? == "presence" && resume::uuid(id)).then_some(id)
}

/// The lock process `pid` holds. Of two nobody knows which it shows: a chat
/// missed is found in the Terminal, a wrong one misleads.
fn lock(pid: sys::Pid) -> Option<PathBuf> {
    let mut locks: Vec<PathBuf> = sys::open_files(pid).into_iter().filter(|path| of(path).is_some()).collect();
    locks.sort();
    locks.dedup();
    let lock = locks.pop()?;
    locks.is_empty().then_some(lock)
}

/// The conversation the Antigravity in process `pid` shows, none before
/// something was said in it, and its server.
pub fn shows(pid: sys::Pid) -> Option<(String, Option<Server>)> {
    let lock = lock(pid)?;
    Some((of(&lock)?.to_owned(), heard(&lock, pid)))
}

/// The process of an Antigravity that shows a conversation, in the group of
/// programs `front` leads: itself, or one it waits for, as the shell does
/// that stays once a resumed one ends.
pub fn in_front(front: sys::Pid) -> Option<sys::Pid> {
    sys::nearest(front, |pid| lock(pid).is_some())
}

/// Where an Antigravity's server is heard on this computer, and the word it
/// takes calls with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub port: u16,
    pub token: String,
}

/// The server of the Antigravity in process `pid`.
pub fn server(pid: sys::Pid) -> Option<Server> {
    heard(&lock(pid)?, pid)
}

/// Where the server in process `pid`, which holds `lock`, wrote that it is
/// heard.
fn heard(lock: &Path, pid: sys::Pid) -> Option<Server> {
    let read = |entry: std::fs::DirEntry| {
        let name = entry.file_name();
        let name = name.to_str()?;
        let meta = entry.metadata().ok()?;
        // One that was killed leaves its own there, and its number may be
        // another's by now: the newest counts.
        if !(name.starts_with("cli_") && name.ends_with(".json") && meta.is_file() && meta.uid() == sys::uid() && meta.len() < 64 << 10) {
            return None;
        }
        let told = J::parse(&std::fs::read_to_string(entry.path()).ok()?)?;
        let port = told.num("httpPort").filter(|port| *port >= 1.0 && *port <= 65535.0)? as u16;
        let token = told.str("csrfToken").filter(|token| !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()))?.to_owned();
        (told.num("pid") == Some(f64::from(pid))).then_some((meta.modified().ok()?, Server { port, token }))
    };
    std::fs::read_dir(lock.parent()?.parent()?.join("daemon")).ok()?.flatten().filter_map(read).max_by_key(|(written, _)| *written).map(|(_, server)| server)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::process::{Command, Stdio};

    const ONE: &str = "80e602ad-cf0b-4478-8915-f94077020021";
    const TWO: &str = "81753db0-3de0-4333-8269-3bcf095d7301";

    #[test]
    fn the_conversation_is_the_one_whose_lock_is_held_and_its_server_the_one_written_down_by_that_process() {
        let home = std::env::temp_dir().join(format!("ms-agy-{}", std::process::id()));
        for folder in ["presence", "daemon"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        let own = std::process::id() as sys::Pid;
        let hold = |id: &str| std::fs::File::create(home.join(format!("presence/{id}.lock"))).unwrap();
        // It left one, and another program's lock is none of its.
        drop(hold(TWO));
        let other = std::fs::File::create(home.join("presence/index.lock")).unwrap();
        assert_eq!(shows(own), None);
        let one = hold(ONE);
        assert_eq!(shows(own), Some((ONE.to_owned(), None)));
        let write = |name: &str, text: String| std::fs::write(home.join("daemon").join(name), text).unwrap();
        write("cli_1.json", format!(r#"{{"pid": {}, "httpPort": 1, "csrfToken": "another's"}}"#, own + 1));
        write("cli_2.json", format!(r#"{{"pid": {own}, "httpPort": 0, "csrfToken": "none"}}"#));
        assert_eq!(server(own), None);
        write("cli_3.json", format!(r#"{{"pid": {own}, "httpsPort": 0, "httpPort": 61932, "csrfToken": "8befcd4e-7917"}}"#));
        let there = Server { port: 61932, token: "8befcd4e-7917".into() };
        assert_eq!((shows(own), server(own)), (Some((ONE.to_owned(), Some(there.clone()))), Some(there)));
        assert_eq!(in_front(own), Some(own));
        // With two held, nobody knows which it shows.
        let two = hold(TWO);
        assert_eq!((shows(own), server(own)), (None, None));
        drop((one, two, other));
        assert_eq!(shows(own), None);
        // One a shell waits for is found below it.
        let script = format!("exec 9> '{}'; echo held; read line", home.join(format!("presence/{TWO}.lock")).display());
        let mut shell = Command::new("/bin/sh").args(["-c", "/bin/sh -c \"$1\"; :", "sh", &script]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut said = [0; 5];
        shell.stdout.take().unwrap().read_exact(&mut said).unwrap();
        let front = shell.id() as sys::Pid;
        let below = in_front(front).unwrap();
        assert!(below != front && shows(front).is_none());
        assert_eq!(shows(below), Some((TWO.to_owned(), None)));
        drop(shell.stdin.take());
        shell.wait().unwrap();
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn only_the_command_that_resumes_one_of_its_conversations_is_its_own() {
        assert_eq!(resumes(&resumed(ONE)).as_deref(), Some(ONE));
        let argv = |words: &[&str]| words.iter().map(|&w| w.to_owned()).collect::<Vec<_>>();
        assert_eq!(resumes(&argv(&["agy", "--conversation", "last"])), None);
        assert_eq!(resumes(&argv(&["claude", "--resume", ONE])), None);
    }
}
