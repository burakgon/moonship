//! What Moonship does for Claude Code, which reports its Status itself but
//! not how to resume it: a hook, run as each session starts, that tells
//! the Core what the Program Resume Protocol has a program tell its
//! terminal. A hook has no terminal to write to, so it tells the Core.
//! Where Moonship's skill is set up, the hook also tells claude that it
//! runs in a Moonship Terminal, and which. And what Claude Code writes down
//! of the sessions that run, which tells what a Terminal shows once its
//! Claude Code left its session to the background. And Moonship's mod, which
//! Claude Code loads in a Terminal ([`mods`]).

pub mod background;
pub mod mods;

use crate::sys::Waits as _;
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
/// a Moonship Terminal is to know: that it is, and which; and, once, that a
/// conversation came from another computer. Else nothing, whatever happens.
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
    if let Some(words) = crate::chat::carry::kept::told("claude", session) {
        print!("{words}");
    }
    let pid = agent()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let body = resume::signed(pid, now, &["claude", "--resume", session], Some(cwd), &token);
    let mut stream = cli::connect_running().ok()??;
    let left = deadline.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())?;
    stream.writes_within(Some(left)).ok()?;
    stream.reads_within(Some(left)).ok()?;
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
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    /// What Claude Code calls it, which titles the Terminal that shows it.
    pub name: String,
    pub folder: String,
    /// It runs in the background: its process is in no Terminal.
    pub background: bool,
    /// The job it runs as there, by which `jobs` tells of it; empty for none.
    pub job: String,
    /// The job its process left it to in the background, and shows that one
    /// since, another of them, or the list of them all; empty for none.
    pub parked: String,
    /// Kept ready there for the next one: no conversation yet (2.1.358).
    pub spare: bool,
    /// Nobody has it open in a Terminal (2.1.358).
    pub unwatched: bool,
    /// What it does, in Claude Code's words: `busy`, `idle`, `waiting`, or
    /// `shell` where its turn is over and only a command it started goes on.
    pub does: String,
}

impl Session {
    /// Its process left it to one in the background.
    pub fn left(&self) -> bool {
        !self.parked.is_empty()
    }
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

/// The Claude Code among the programs that `front` leads.
pub fn in_front(front: sys::Pid) -> Option<sys::Pid> {
    sys::nearest(front, |pid| agents::Agent::started_with(&sys::arguments(pid)) == Some(agents::Agent::Claude))
}

/// The session process `pid` wrote down itself, which keeps its own in `home`:
/// one that was killed leaves its file, and another may have its number now.
pub fn own_session(pid: sys::Pid, home: &Path) -> Option<Session> {
    let file = home.join("sessions").join(format!("{pid}.json"));
    written(&file).filter(|_| writes(pid, &file))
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

/// Which conversation a Terminal shows whose Claude Code left its own to the
/// background.
#[derive(Debug, PartialEq, Eq)]
pub enum Shown {
    /// This one, by its process.
    This(sys::Pid, Session),
    /// One that the Claude Code of another Terminal left there: it is that
    /// Terminal's, whoever has it open.
    Anothers,
    /// It cannot be told, and a wrong one misleads.
    Unknown,
}

/// The session in the background that a Terminal shows whose title is
/// `title` and whose Claude Code is process `beside`, which left its own there
/// as the job `own`. Since 2.1.358 Claude Code writes down which of them nobody
/// has open: it is the one that somebody has, but for `others`, those that
/// other Terminals show, or of several the one the title names. The title
/// alone tells before that; since then one that was started from the list is
/// titled by its words, and named by its job. `theirs` are the jobs that the
/// Claude Code of other Terminals left there.
pub fn shown(beside: sys::Pid, title: &str, own: &str, others: &[sys::Pid], theirs: &[String]) -> Shown {
    which(running(beside, |session| session.background), title.trim(), own, others, theirs)
}

fn which(sessions: Vec<(sys::Pid, Session)>, title: &str, own: &str, others: &[sys::Pid], theirs: &[String]) -> Shown {
    let tells = sessions.iter().any(|(_, session)| session.unwatched);
    let (named, unnamed): (Vec<_>, Vec<_>) = sessions.into_iter().filter(|(_, session)| !session.spare).partition(|(_, session)| !title.is_empty() && session.name.trim() == title);
    let open = if !tells || !named.is_empty() { named } else { unnamed }.into_iter().filter(|(_, session)| !tells || !session.unwatched);
    let (anothers, mut found): (Vec<_>, Vec<_>) = open.partition(|(_, session)| theirs.contains(&session.job));
    found.retain(|(pid, session)| !tells || !own.is_empty() && session.job == own || !others.contains(pid));
    match found.pop() {
        Some((pid, session)) if found.is_empty() => Shown::This(pid, session),
        // The only one that it can be.
        None if !anothers.is_empty() => Shown::Anothers,
        _ => Shown::Unknown,
    }
}

/// The session in the background that runs as `job`, beside the Claude Code
/// in process `beside`.
pub fn runs(beside: sys::Pid, job: &str) -> Option<(sys::Pid, Session)> {
    if job.is_empty() {
        return None;
    }
    running(beside, |session| session.background && session.job == job).pop()
}

/// What the conversation is called that the Claude Code in process `pid` left
/// to `job`, whether that runs now or not; empty where nothing says.
pub fn called(pid: sys::Pid, job: &str) -> String {
    self::job(pid, job).and_then(|job| Some(job.get("name")?.as_str()?.trim().to_owned())).unwrap_or_default()
}

/// Whether a Terminal titled `title` shows Claude Code's list of its
/// sessions: "claude agents", behind how many wait or work.
pub fn lists(title: &str) -> bool {
    title.trim().ends_with("claude agents")
}

/// What the session in process `pid` does, as the Status of a Terminal that
/// showed it would say, and what it asks where that is known.
pub fn doing(pid: sys::Pid) -> (&'static str, String) {
    let Some(session) = session(pid).filter(|_| sys::process(pid).is_some()) else { return ("idle", String::new()) };
    match session.does.as_str() {
        "busy" => ("working", String::new()),
        "waiting" => ("blocked", job(pid, &session.job).and_then(|job| Some(job.get("needs")?.as_str()?.to_owned())).unwrap_or_default()),
        _ => ("idle", String::new()),
    }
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
    home_of(beside).map(|home| running_in(&home, takes)).unwrap_or_default()
}

/// The same of the Claude Code that keeps its own in `home`.
fn running_in(home: &Path, takes: impl Fn(&Session) -> bool) -> Vec<(sys::Pid, Session)> {
    let sessions = home.join("sessions");
    let files = std::fs::read_dir(&sessions).into_iter().flatten().flatten();
    let pids = files.filter_map(|file| file.file_name().to_str()?.strip_suffix(".json")?.parse::<sys::Pid>().ok());
    let found = pids.filter_map(|pid| Some((pid, written(&sessions.join(format!("{pid}.json")))?)));
    found.filter(|(pid, session)| takes(session) && writes(*pid, &sessions.join(format!("{pid}.json")))).collect()
}

/// Whether process `pid` is the one that wrote `file`: one that was killed
/// left its file behind, and another program may have its number since, as
/// after a restart of the computer. That one began after the file was written.
fn writes(pid: sys::Pid, file: &Path) -> bool {
    // A clock that tells whole seconds, and two that are not read at once.
    const NEAR: u64 = 2_000_000;
    let written = std::fs::metadata(file).and_then(|file| file.modified()).ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    sys::process(pid).is_some_and(|process| written.is_none_or(|at| process.started <= at.as_micros() as u64 + NEAR))
}

/// The conversation that `session`, which process `pid` has in the
/// background, was left from: its own transcript begins with a copy of that
/// one's only with the first message there ([`begun`]). Claude Code writes
/// this down with the job, and takes it back with that message (2.1.357) or
/// only with the answer to it (2.1.358), and with `/clear`.
pub fn left_from(pid: sys::Pid, session: &str) -> Option<String> {
    let state = job(pid, &self::session(pid)?.job)?;
    let word = |key: &str| state.get(key).and_then(json::Value::as_str);
    word("movedFromSessionId").filter(|from| word("sessionId") == Some(session) && resume::uuid(from)).map(str::to_owned)
}

/// What Claude Code writes down of the `job` that process `pid` runs, or
/// left something to.
fn job(pid: sys::Pid, job: &str) -> Option<json::Value> {
    if job.is_empty() || !job.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    json::parse(&sys::small_text(&home_of(pid)?.join("jobs").join(job).join("state.json"), SESSION_MAX)?)
}

/// The most that is read of a transcript for what stands in it before the
/// first message: names and settings.
const OPENING: u64 = 8 << 20;

/// The whole lines a transcript begins with.
fn lines_of(transcript: &Path) -> impl Iterator<Item = Vec<u8>> {
    use std::io::{BufRead, BufReader, Read};
    let mut lines = std::fs::File::open(transcript).ok().map(|file| BufReader::new(file.take(OPENING)));
    std::iter::from_fn(move || {
        let mut line = Vec::new();
        lines.as_mut()?.read_until(b'\n', &mut line).ok()?;
        line.ends_with(b"\n").then_some(line)
    })
}

/// Whether something was said in the conversation that `transcript` is of:
/// one left to the background has no more than its names there before.
pub fn begun(transcript: &Path) -> bool {
    lines_of(transcript).any(|line| says(&line)) || std::fs::metadata(transcript).is_ok_and(|file| file.len() >= OPENING)
}

/// Has the words `args`, which take up a conversation that Claude Code is to
/// have in `home`, begin it under its name instead where nothing was said in it
/// yet: it keeps none before the first message, and would end at once as it
/// finds none (2.1.358). That it was open there is told by the folder it makes
/// for what its hooks set. Where that is not there, or not all it keeps can be
/// looked through now, it is asked for the conversation all the same, and says
/// itself what it finds.
pub fn afresh(args: &mut [String], home: Option<&Path>) {
    let ([how, session, rest @ ..], Some(home)) = (args, home) else { return };
    if how == "--resume" && !rest.iter().any(|word| word == "--fork-session") && resume::uuid(session) && home.join("session-env").join(&*session).is_dir() && keeps_none(home, session) {
        *how = "--session-id".to_owned();
    }
}

/// Whether no transcript of `session` is in `home`, and nothing there is shut
/// or on a disk that is not there yet, as a link that leads nowhere tells.
fn keeps_none(home: &Path, session: &str) -> bool {
    let (projects, name) = (home.join("projects"), format!("{session}.jsonl"));
    let none = |path: &Path| path.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    let Ok(folders) = std::fs::read_dir(&projects) else { return none(&projects) };
    folders.into_iter().all(|folder| folder.is_ok_and(|folder| std::fs::metadata(folder.path()).is_ok_and(|at| !at.is_dir() || none(&folder.path().join(&name)))))
}

/// The transcripts with what was said before the one at `transcript` begins,
/// the oldest first. One that was left to the background has a copy of what
/// was said since Claude Code compacted it last, and names the one it is of
/// (2.1.358).
pub fn before(transcript: &Path) -> Vec<PathBuf> {
    const MOST: usize = 16;
    let (mut all, mut at) = (Vec::new(), transcript.to_owned());
    while let Some(from) = cut_from(&at).filter(|from| all.len() < MOST && !all.contains(from) && from != transcript) {
        all.insert(0, from.clone());
        at = from;
    }
    all
}

fn cut_from(transcript: &Path) -> Option<PathBuf> {
    let own = transcript.file_stem()?.to_str()?;
    let rows = lines_of(transcript).take_while(|line| !says(line));
    let named = rows.filter(|line| line.starts_with(b"{\"type\":\"derived-from\"")).find_map(|line| {
        let row = json::parse_lenient(std::str::from_utf8(&line).ok()?)?;
        let json::Kind::Array(sessions) = &row.get("sessions")?.kind else { return None };
        let of = |session: &json::Value, key: &str| session.get(key).and_then(json::Value::as_str).map(str::to_owned);
        sessions.iter().filter(|session| of(session, "via").as_deref() == Some("compact")).find_map(|session| of(session, "id").filter(|id| id != own && resume::uuid(id)))
    })?;
    // A copy that somebody goes on in beside it is another conversation.
    Some(transcript.with_file_name(format!("{named}.jsonl"))).filter(|from| background::goes_on_in(from).as_deref() == Some(own))
}

/// Whether a line of a transcript is a message, of the person's or Claude's.
fn says(line: &[u8]) -> bool {
    let Ok(line) = std::str::from_utf8(line) else { return false };
    let is = |record: &json::Value, key: &str, wanted: &str| record.get(key).is_some_and(|value| line.get(value.start..value.end) == Some(wanted));
    let may = [r#""user""#, r#""assistant""#].iter().any(|who| line.contains(who));
    may && json::parse_lenient(line).is_some_and(|record| [r#""user""#, r#""assistant""#].iter().any(|who| is(&record, "type", who)) && !is(&record, "isSidechain", "true"))
}

pub(crate) fn written(file: &Path) -> Option<Session> {
    if !std::fs::metadata(file).is_ok_and(|file| file.is_file() && file.len() <= SESSION_MAX) {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let written = json::parse(&text)?;
    let word = |key: &str| written.get(key).and_then(json::Value::as_str).unwrap_or_default().to_owned();
    let is = |key: &str| written.get(key).is_some_and(|value| text.get(value.start..value.end) == Some("true"));
    let (id, name, folder) = (word("sessionId"), word("name"), word("cwd"));
    resume::uuid(&id).then(|| Session {
        id,
        name,
        folder,
        background: word("kind") == "bg",
        job: word("jobId"),
        parked: word("parkedJobId"),
        spare: is("spare"),
        unwatched: is("unwatched"),
        does: word("status"),
    })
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
        crate::agents::setup::as_it_is()?;
        change(install).map_err(|why| format!("cannot change {}: {why}", path.display()))?;
        crate::agents::setup::changed();
    }
    let (state, path) = state().ok_or("there is no home folder")?;
    let state = match state {
        State::NotFound => "not found",
        State::NotInstalled => "not installed",
        State::Installed => "installed",
        State::Unreadable(_) => "unreadable",
    };
    println!("claude\t{state}\t{}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::background::goes_on_in;
    use super::{Session, Shown, before, begun, left, left_running, lists, running_in, version_in, which};
    use crate::sys;
    use crate::update::Version;

    /// What Claude Code writes down of its sessions in the background: which
    /// of them nobody has open, since 2.1.358; their names alone before.
    #[test]
    fn the_session_a_terminal_shows_is_the_open_one_and_none_where_that_cannot_be_told() {
        let is = |pid, name: &str, unwatched| (pid, Session { name: name.into(), background: true, unwatched, ..Session::default() });
        let spare = || (9, Session { spare: true, ..is(9, "Alpha", true).1 });
        let shown = |sessions: Vec<_>, title: &str, others: &[i32]| match which(sessions, title, "", others, &[]) {
            Shown::This(pid, _) => Some(pid),
            _ => None,
        };
        // Before: by its name, where one alone has it.
        assert_eq!(shown(vec![is(1, "Alpha", false), is(2, "Burns", false)], "Burns", &[]), Some(2));
        assert_eq!(shown(vec![is(1, "Alpha", false), is(2, "Alpha", false)], "Alpha", &[]), None);
        assert_eq!(shown(vec![is(1, "Alpha", false)], "", &[]), None);
        // Since then the open one, whatever its Terminal is called: one that
        // was begun in the list is named by its job.
        assert_eq!(shown(vec![is(1, "Alpha", true), is(2, "Alpha", false), spare()], "Alpha", &[]), Some(2));
        assert_eq!(shown(vec![is(1, "Alpha", true), is(2, "5440900d", false), spare()], "claude", &[]), Some(2));
        // Several are open: in other Terminals, or it is the named one.
        assert_eq!(shown(vec![is(1, "Alpha", false), is(2, "5440900d", false), spare()], "claude", &[1]), Some(2));
        assert_eq!(shown(vec![is(1, "Alpha", false), is(2, "5440900d", false), spare()], "Alpha", &[]), Some(1));
        assert_eq!(shown(vec![is(1, "Alpha", false), is(2, "5440900d", false), spare()], "claude", &[]), None);
        // The named one is not open yet: no other is meant.
        assert_eq!(shown(vec![is(1, "Alpha", true), is(2, "Burns", false), spare()], "Alpha", &[]), None);
    }

    /// Two Terminals left theirs there, and one of them has the other's open:
    /// that stays the other's, by whatever name, also where nobody else has it
    /// open now; and its own is its own, whoever has it open.
    #[test]
    fn a_session_that_another_terminal_left_is_never_the_one_of_this() {
        let is = |pid, name: &str, job: &str, unwatched| (pid, Session { name: name.into(), background: true, unwatched, job: job.into(), ..Session::default() });
        let of = |sessions: Vec<_>, title: &str, others: &[i32]| match which(sessions, title, "own", others, &["theirs".to_owned()]) {
            Shown::This(pid, _) => Ok(pid),
            other => Err(other == Shown::Anothers),
        };
        for name in ["Alpha", "Burns"] {
            for others in [&[2][..], &[]] {
                assert_eq!(of(vec![is(1, "Alpha", "own", true), is(2, name, "theirs", false)], name, others), Err(true), "{name} {others:?}");
            }
        }
        // Before Claude Code wrote down who has it open: the name alone.
        assert_eq!(of(vec![is(1, "Alpha", "own", false), is(2, "Burns", "theirs", false)], "Burns", &[2]), Err(true));
        assert_eq!(of(vec![is(1, "Alpha", "own", false), is(2, "Alpha", "theirs", false)], "Alpha", &[2]), Ok(1));
        // Its own again, though another Terminal has that open as well.
        assert_eq!(of(vec![is(1, "Alpha", "own", false), is(2, "Burns", "theirs", true)], "Alpha", &[1]), Ok(1));
        // One that no Terminal left is whose it is opened in; of two of them
        // neither is meant.
        assert_eq!(of(vec![is(1, "Alpha", "own", true), is(2, "Burns", "theirs", true), is(3, "Delta", "free", false)], "Delta", &[]), Ok(3));
        assert_eq!(of(vec![is(1, "Alpha", "own", true), is(3, "Delta", "free", false), is(4, "Echo", "other", false)], "claude", &[]), Err(false));
    }

    /// Begun under its name only where it is known that nothing was said in it:
    /// what is there and cannot be looked at may have been.
    #[test]
    fn a_conversation_without_a_word_is_begun_and_none_that_may_have_one() {
        use std::os::unix::fs::PermissionsExt;
        const ID: &str = "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d";
        let home = std::env::temp_dir().join(format!("ms-afresh-{}", std::process::id()));
        let takes = |words: &[&str]| {
            let mut words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            super::afresh(&mut words, Some(&home));
            words.join(" ")
        };
        let (up, begun) = (format!("--resume {ID} --effort max"), format!("--session-id {ID} --effort max"));
        let it = || takes(&["--resume", ID, "--effort", "max"]);
        // It was never open there.
        assert_eq!(it(), up);
        std::fs::create_dir_all(home.join("session-env").join(ID)).unwrap();
        assert_eq!(it(), begun);
        let kept = home.join("projects/-home-dev-orbit");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(home.join("projects/.DS_Store"), "").unwrap();
        std::fs::write(kept.join("0b9a6c1e-3f4d-4a5b-8c7d-000000000001.jsonl"), "").unwrap();
        assert_eq!(it(), begun);
        assert_eq!(takes(&["--resume", ID, "--fork-session"]), format!("--resume {ID} --fork-session"));
        assert_eq!(takes(&["--continue"]), "--continue");
        let shut = home.join("projects/-home-dev-shut");
        std::fs::create_dir(&shut).unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
        let seen = it();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(sys::uid() == 0 || seen == up, "{seen}");
        std::fs::write(kept.join(format!("{ID}.jsonl")), "{}\n").unwrap();
        assert_eq!(it(), up);
        std::fs::remove_dir_all(&shut).unwrap();
        std::fs::remove_file(kept.join(format!("{ID}.jsonl"))).unwrap();
        assert_eq!(it(), begun);
        // Nor where what it keeps is on a disk that is not there yet.
        let away = |link: &std::path::Path| {
            std::os::unix::fs::symlink(home.join("not/there"), link).unwrap();
            let seen = it();
            std::fs::remove_file(link).unwrap();
            seen
        };
        assert_eq!(away(&home.join("projects/-home-dev-away")), up);
        assert_eq!(away(&kept.join(format!("{ID}.jsonl"))), up);
        std::fs::remove_dir_all(home.join("projects")).unwrap();
        assert_eq!((it(), away(&home.join("projects"))), (begun, up));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn the_list_of_sessions_is_told_by_the_terminals_title() {
        for (title, is) in [("claude agents", true), ("1 awaiting input · claude agents", true), ("2 working · claude agents ", true), ("claude", false), ("claude agents page", false), ("", false)] {
            assert_eq!(lists(title), is, "{title:?}");
        }
    }

    #[test]
    fn a_file_that_a_killed_session_left_is_no_other_programs_that_has_its_number() {
        let home = std::env::temp_dir().join(format!("ms-number-{}", std::process::id()));
        std::fs::create_dir_all(home.join("sessions")).unwrap();
        let pid = std::process::id() as sys::Pid;
        let file = home.join("sessions").join(format!("{pid}.json"));
        std::fs::write(&file, format!(r#"{{"pid":{pid},"kind":"bg","sessionId":"0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d","jobId":"0b9a6c1e","cwd":"/"}}"#)).unwrap();
        assert_eq!(running_in(&home, |_| true).len(), 1);
        let began = std::time::UNIX_EPOCH + std::time::Duration::from_micros(sys::process(pid).unwrap().started);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(began - std::time::Duration::from_secs(60)).unwrap();
        assert!(running_in(&home, |_| true).is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }

    /// One that was left to the background ends with where it goes on; that
    /// one's own transcript has names alone until something is said there, and
    /// then a copy of what was said since the last compaction.
    #[test]
    fn a_conversation_left_to_the_background_is_found_there_with_what_was_said_before() {
        let folder = std::env::temp_dir().join(format!("ms-left-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let ids = [1, 2, 3].map(|n| format!("0b9a6c1e-3f4d-4a5b-8c7d-00000000000{n}"));
        let file = |n: usize| folder.join(format!("{}.jsonl", ids[n]));
        let write = |n: usize, rows: &[String]| std::fs::write(file(n), rows.concat()).unwrap();
        let said = |who: &str| format!("{{\"parentUuid\":null,\"isSidechain\":false,\"type\":\"{who}\",\"uuid\":\"u\"}}\n");
        let goes_on = |n: usize| format!("{{\"type\":\"continued-in\",\"sessionId\":\"s\",\"continuedInSessionId\":\"{}\"}}\n", ids[n]);
        let from = |n: usize| format!("{{\"type\":\"derived-from\",\"sessions\":[{{\"id\":\"{0}\",\"via\":\"compact\"}},{{\"id\":\"{0}\",\"via\":\"fork\"}}]}}\n", ids[n]);
        let title = || "{\"type\":\"ai-title\",\"aiTitle\":\"The user\"}\n".to_owned();
        write(0, &[said("user"), said("assistant"), goes_on(1)]);
        write(1, &[title()]);
        assert_eq!((goes_on_in(&file(0)), goes_on_in(&file(1))), (Some(ids[1].clone()), None));
        assert!(begun(&file(0)) && !begun(&file(1)) && !begun(&file(2)));
        assert!(before(&file(1)).is_empty());
        // What a sub-agent says is none of it, nor half a line.
        write(1, &[title(), said("user").replace("\"isSidechain\":false", "\"isSidechain\":true"), said("user").trim_end().to_owned()]);
        assert!(!begun(&file(1)));
        write(1, &[title(), from(0), said("user"), said("assistant")]);
        assert!(begun(&file(1)));
        assert_eq!(before(&file(1)), [file(0)]);
        // Left once more, it is found through both.
        write(1, &[title(), from(0), said("user"), said("assistant"), goes_on(2)]);
        write(2, &[title(), from(1), said("user")]);
        assert_eq!(before(&file(2)), [file(0), file(1)]);
        // A copy of one that goes on by itself, or in another, is its own.
        write(0, &[said("user"), said("assistant")]);
        assert_eq!(before(&file(2)), [file(1)]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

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
