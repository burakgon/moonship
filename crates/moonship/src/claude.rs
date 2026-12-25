//! What Moonship does for Claude Code, which reports its Status itself but
//! not how to resume it: a hook, run as each session starts, that tells
//! the Core what the Program Resume Protocol has a program tell its
//! terminal. A hook has no terminal to write to, so it tells the Core.
//! Where Moonship's skill is set up, the hook also tells claude that it
//! runs in a Moonship Terminal, and which. And what Claude Code writes down
//! of the sessions that run, which tells what a Terminal shows once its
//! Claude Code left its session to the background. And Moonship's mod, which
//! Claude Code loads in a Terminal ([`mods`]).

pub mod mods;

use crate::{agents, cli, core, hooks, json, resume, sys, wire};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The most the hook takes, in all: claude goes on only once it ends.
const BOUND: Duration = Duration::from_secs(1);

/// The most of an event the hook reads.
const EVENT_MAX: usize = 64 * 1024;

/// `moonship hook claude`: tells the Core how to resume the claude this
/// hook runs for, if it runs in a Moonship Terminal. Claude Code takes
/// what a hook prints into its conversation, so it prints only where
/// Moonship's skill is set up for Claude Code, and only what a claude in
/// a Moonship Terminal is to know: that it is, and which; else nothing,
/// whatever happens.
pub fn hook() {
    if agents::Agent::Claude.has_skill() {
        agents::tell_context(agents::Agent::Claude);
    }
    let _ = tell(Instant::now() + BOUND);
}

fn tell(deadline: Instant) -> Option<()> {
    // A session in the background has the environment of the Terminal that
    // Claude Code's service was first started from, which may never show it.
    if std::env::var("CLAUDE_CODE_SESSION_KIND").is_ok_and(|kind| kind == "bg") {
        return None;
    }
    let terminal: u32 = std::env::var("MOONSHIP_TERMINAL").ok()?.parse().ok()?;
    let token = std::env::var("OSC7577_TOKEN").ok()?;
    let event = event(deadline)?;
    let (session, cwd) = (event.get("session_id")?.as_str()?, event.get("cwd")?.as_str()?);
    let pid = agent()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let body = resume::signed(pid, now, &["claude", "--resume", session], Some(cwd), &token);
    let mut stream = cli::connect_running().ok()??;
    let left = deadline.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())?;
    stream.set_write_timeout(Some(left)).ok()?;
    stream.set_read_timeout(Some(left)).ok()?;
    wire::send(&mut stream, &wire::Request::Report { id: terminal, body }.encode()).ok()?;
    // Whatever the Core answers, if it answers in time: an older Core does
    // not know the request.
    let _ = wire::receive(&mut stream, wire::MAX_FRAME);
    Some(())
}

/// What a Claude Code session exports for the programs it runs (2.1.358): one
/// started with them would act as a part of that session (its id, its
/// messaging socket and token, its effort), as an agent asked by `moonship
/// usage` run in Claude Code would.
pub const SESSION: [&str; 20] = [
    "AI_AGENT",
    "CLAUDECODE",
    "CLAUDE_CODE_SSE_PORT",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_KIND",
    "CLAUDE_CODE_HOST_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_HOST_SHORT_TEMP_DIRS",
    "CLAUDE_CODE_PERSONS_COREDUMP_FILTER",
    "CLAUDE_CODE_STARTER_READS_FOLDER_SETTINGS",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
    "CLAUDE_JOB_DIR",
    "CLAUDE_PLUGIN_DATA",
];

/// The event Claude Code gives a hook on its input: one JSON object, taken
/// as soon as it is whole.
pub(crate) fn event(deadline: Instant) -> Option<json::Value> {
    let (sender, chunks) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n @ 1..) = std::io::stdin().read(&mut chunk) {
            if sender.send(chunk[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut text = Vec::new();
    loop {
        match chunks.recv_timeout(deadline.checked_duration_since(Instant::now())?) {
            Ok(chunk) => text.extend_from_slice(&chunk),
            Err(mpsc::RecvTimeoutError::Disconnected) => return json::parse(std::str::from_utf8(&text).ok()?),
            Err(mpsc::RecvTimeoutError::Timeout) => return None,
        }
        if text.len() > EVENT_MAX {
            return None;
        }
        if let Some(event) = std::str::from_utf8(&text).ok().and_then(json::parse) {
            return Some(event);
        }
    }
}

/// The agent the hook runs for: the nearest of its forebears that is no
/// shell, as Claude Code runs its hooks through `sh -c`.
fn agent() -> Option<sys::Pid> {
    let mut pid = std::os::unix::process::parent_id() as sys::Pid;
    for _ in 0..8 {
        if pid <= 1 {
            return None;
        }
        let process = sys::process(pid)?;
        if !core::SHELLS.contains(&process.name.as_str()) {
            return Some(pid);
        }
        pid = process.parent;
    }
    None
}

/// A session that runs, as Claude Code writes it down under the number of
/// its process.
#[derive(Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    /// What Claude Code calls it, which titles the Terminal that shows it.
    pub name: String,
    pub folder: String,
    /// It runs in the background: its process is in no Terminal.
    pub background: bool,
    /// Its process left it to one in the background, and shows that one,
    /// another of them, or the list of them all.
    pub left: bool,
}

/// What is written down of a session takes about 1 KB: no file is read that
/// is larger than this.
const SESSION_MAX: u64 = 64 << 10;

/// The folder the Claude Code in process `pid` keeps its own in: the
/// CLAUDE_CONFIG_DIR that process has, as another account's has, else the
/// `.claude` of its home. Where the system does not tell what it has, the
/// usual one.
pub fn home_of(pid: sys::Pid) -> Option<PathBuf> {
    let named = |name| sys::variable(pid, name).filter(|value| !value.is_empty()).map(PathBuf::from);
    named("CLAUDE_CONFIG_DIR").or_else(|| named("HOME").map(|home| home.join(".claude"))).or_else(home)
}

/// The session process `pid` runs, if Claude Code wrote one down.
pub fn session(pid: sys::Pid) -> Option<Session> {
    written(&home_of(pid)?.join("sessions").join(format!("{pid}.json")))
}

/// The version of the Claude Code in process `pid`, as it wrote it down, or
/// as the folder its program was installed in is called: none where neither
/// says.
pub fn version_of(pid: sys::Pid) -> Option<crate::update::Version> {
    let wrote = || {
        let file = home_of(pid)?.join("sessions").join(format!("{pid}.json"));
        crate::update::Version::parse(json::parse(&sys::small_text(&file, SESSION_MAX)?)?.get("version")?.as_str()?)
    };
    wrote().or_else(|| version_in(&sys::program_path(pid)?.to_string_lossy()))
}

/// The version in the path of an installed Claude Code: its own installer
/// has a folder of versions, Homebrew one for each.
fn version_in(program: &str) -> Option<crate::update::Version> {
    let (_, rest) = ["/claude/versions/", "/claude-code/"].iter().find_map(|at| program.split_once(at))?;
    rest.split('/').take(2).find_map(crate::versions::scan).and_then(crate::update::Version::parse)
}

/// The sessions called `name` that run in the background of the Claude
/// Code in process `beside`, each by its process: none without a name.
pub fn in_background(beside: sys::Pid, name: &str) -> Vec<(sys::Pid, Session)> {
    if name.is_empty() {
        return Vec::new();
    }
    running(beside, |session| session.background && session.name.trim() == name)
}

/// When the oldest Claude Code began, in microseconds since 1970, that has
/// the conversation `session` open too, beside the one in process `pid`: open
/// in two Terminals, it has one transcript, which both write.
pub fn open_beside(pid: sys::Pid, session: &str) -> Option<u64> {
    let others = running(pid, |other| other.id == session);
    others.iter().filter(|(other, _)| *other != pid).filter_map(|(other, _)| Some(sys::process(*other)?.started)).min()
}

/// The sessions that `takes` takes, each by its process, while that runs.
/// They are written down where the Claude Code in process `beside` keeps its
/// own.
fn running(beside: sys::Pid, takes: impl Fn(&Session) -> bool) -> Vec<(sys::Pid, Session)> {
    let Some(sessions) = home_of(beside).map(|home| home.join("sessions")) else { return Vec::new() };
    let files = std::fs::read_dir(&sessions).into_iter().flatten().flatten();
    let pids = files.filter_map(|file| file.file_name().to_str()?.strip_suffix(".json")?.parse::<sys::Pid>().ok());
    let found = pids.filter_map(|pid| Some((pid, written(&sessions.join(format!("{pid}.json")))?)));
    // One that was killed left its file behind.
    found.filter(|(pid, session)| takes(session) && sys::process(*pid).is_some()).collect()
}

/// The conversation that `session`, which process `pid` has in the
/// background, was left from, while nothing was said there since: its own
/// transcript begins with a copy of that one's only with the first message
/// (2.1.357). Claude Code writes this down with the job, and takes it back
/// with that message and with `/clear`.
pub fn left_from(pid: sys::Pid, session: &str) -> Option<String> {
    let home = home_of(pid)?;
    let read = |file: PathBuf| json::parse(&sys::small_text(&file, SESSION_MAX)?);
    let runs = read(home.join("sessions").join(format!("{pid}.json")))?;
    let job = runs.get("jobId")?.as_str().filter(|job| job.bytes().all(|b| b.is_ascii_alphanumeric()))?;
    let state = read(home.join("jobs").join(job).join("state.json"))?;
    let word = |key: &str| state.get(key).and_then(json::Value::as_str);
    word("movedFromSessionId").filter(|from| word("sessionId") == Some(session) && resume::uuid(from)).map(str::to_owned)
}

pub(crate) fn written(file: &Path) -> Option<Session> {
    if !std::fs::metadata(file).is_ok_and(|file| file.is_file() && file.len() <= SESSION_MAX) {
        return None;
    }
    let written = json::parse(&std::fs::read_to_string(file).ok()?)?;
    let word = |key: &str| written.get(key).and_then(json::Value::as_str).unwrap_or_default().to_owned();
    let (id, name, folder) = (word("sessionId"), word("name"), word("cwd"));
    resume::uuid(&id).then(|| Session { id, name, folder, background: word("kind") == "bg", left: !word("parkedJobId").is_empty() })
}

/// Whether a Claude Code that reports work with the words `said` has ended
/// its turn, and only what it left running in the background goes on: a
/// command, or a watch over one, for ever where that is a server. An agent
/// it left at work is work still, and is told with no words.
pub fn left_running(said: &str) -> bool {
    let one = |left: &str| left.split_once(' ').is_some_and(|(count, what)| count.parse::<u32>().is_ok() && matches!(what.trim_end_matches('s'), "shell" | "monitor"));
    said.strip_suffix(" still running").is_some_and(|left| left.split(", ").all(one))
}

/// How many it left running, where its words are of nothing else.
pub fn left(said: &str) -> usize {
    let counts = said.strip_suffix(" still running").filter(|_| left_running(said)).into_iter().flat_map(|left| left.split(", "));
    counts.filter_map(|one| one.split(' ').next()?.parse::<usize>().ok()).sum()
}

/// The command of Moonship's hook: run only in a Moonship Terminal, by the
/// binary that keeps it, wherever it is installed; whatever becomes of
/// it, claude goes on.
pub const COMMAND: &str = r#"[ -n "$MOONSHIP_EXE" ] && "$MOONSHIP_EXE" hook claude 2>/dev/null || true"#;

/// Where Claude Code reads its settings, hooks among them.
pub fn settings() -> Option<PathBuf> {
    Some(home()?.join("settings.json"))
}

/// Claude Code's own folder: where it keeps its settings and skills.
pub fn home() -> Option<PathBuf> {
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".claude"));
    std::env::var_os("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from).or_else(home)
}

pub use hooks::State;

/// Claude Code's settings file, and whether Moonship's hook is in it.
pub fn state() -> Option<(State, PathBuf)> {
    let path = settings()?;
    Some((hooks::state(&path, COMMAND), path))
}

/// Adds Moonship's hook to Claude Code's settings, or takes it away. Only
/// those bytes change: taken away, it leaves the file as it was. Why it
/// could not, if it could not, the settings file being known.
pub fn change(install: bool) -> Result<(), String> {
    let path = settings().ok_or("there is no home folder")?;
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(format!("Claude Code not found: there is no {}", path.parent().unwrap_or(&path).display()));
    }
    hooks::change(&path, COMMAND, install)
}

/// `moonship hooks [install|remove]`: whether Claude Code runs Moonship's
/// hook, after adding it to its settings or taking it away if asked.
pub fn hooks(install: Option<bool>) -> Result<(), String> {
    let (_, path) = state().ok_or("there is no home folder")?;
    if let Some(install) = install {
        change(install).map_err(|why| format!("cannot change {}: {why}", path.display()))?;
    }
    let (state, path) = state().ok_or("there is no home folder")?;
    let state = match state {
        State::NotFound => "not found",
        State::NotInstalled => "not installed",
        State::Installed => "installed",
        State::Unreadable => "unreadable",
    };
    println!("claude\t{state}\t{}", path.display());
    Ok(())
}

/// Where the App keeps that it asked whether to add the hook, and what the
/// user answered: beside the restore file, in the user's state folder.
fn asked_file() -> Option<PathBuf> {
    Some(crate::restore::path()?.with_file_name("claude-hook"))
}

/// Whether the App has asked already.
pub fn asked() -> bool {
    asked_file().is_some_and(|file| file.exists())
}

/// Keeps that the App asked, and what the user answered.
pub fn answered(answer: &str) {
    keep(asked_file(), answer);
}

fn keep(file: Option<PathBuf>, answer: &str) {
    let Some(file) = file else { return };
    let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&file, format!("{answer}\n")));
    if let Err(e) = written {
        eprintln!("moonship: cannot write {}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::{left, left_running, version_in};
    use crate::update::Version;

    #[test]
    fn a_claude_code_that_only_left_commands_running_is_told_by_its_words() {
        for (said, count) in [("1 shell still running", 1), ("2 shells still running", 2), ("1 monitor still running", 1), ("2 shells, 1 monitor still running", 3)] {
            assert!(left_running(said), "{said}");
            assert_eq!(left(said), count, "{said}");
        }
        for said in ["", "still running", "Reading retry.rs", "1 agent still running", "1 shell, 1 agent still running", "the tests are still running"] {
            assert!(!left_running(said), "{said}");
            assert_eq!(left(said), 0, "{said}");
        }
    }

    #[test]
    fn an_installed_claude_codes_version_is_the_folder_it_is_in() {
        for (program, version) in [
            ("/home/someone/.local/share/claude/versions/2.1.357", Some("2.1.357")),
            ("/Users/someone/.local/share/claude/versions/bundles/2.1.357@0a1b2c3d4e5f.6a7b8c9d/claude.app/Contents/MacOS/claude", Some("2.1.357")),
            ("/opt/homebrew/Caskroom/claude-code/2.1.335/claude", Some("2.1.335")),
            // Run by another program, or with no version there.
            ("/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js", None),
            ("/usr/local/bin/node", None),
            ("/home/someone/.local/share/claude/versions/latest", None),
            // A version of something else.
            ("/work/app-1.2.3/bin/claude", None),
        ] {
            assert_eq!(version_in(program), version.and_then(Version::parse), "{program}");
        }
    }
}
