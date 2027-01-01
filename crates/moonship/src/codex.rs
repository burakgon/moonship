//! Codex's own program in a Terminal, as far as Moonship knows it from
//! outside: which server it speaks with, and which conversation it shows.
//! Since 0.156 every Codex of a user shares one server, kept running in the
//! background; its conversation goes on there, and any other client can join
//! it. Codex tells how to resume that conversation, but not where it was
//! started with options of its own (`--yolo`, `-m`), which resuming it would
//! lose. Then its title says which it shows, with what Codex keeps of its
//! conversations in its own folder.

use crate::agents::Agent;
use crate::chat::js::J;
use crate::conversations::moved;
use crate::{resume, sys};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub mod apart;
pub mod login;
pub mod start;

/// How it calls itself in its reports.
pub const APP: &str = "codex";

/// In its own folder, a line with the name of a conversation whenever one is
/// named: the last counts. How much of them is read, from the end.
const NAMES: &str = "session_index.jsonl";
const NAMES_READ: u64 = 1 << 20;

/// How long the first line of a conversation's record may be.
const HEAD: u64 = 1 << 20;

/// How long before its title changes a conversation may have been begun: it
/// takes some hundredths of a second, half a second at most.
const BEGINS: Duration = Duration::from_secs(1);

/// How long a title may say a name no conversation has yet, or has no more:
/// a new name does not come to both at once.
const NAMING: Duration = Duration::from_secs(2);

/// How long a conversation that its title names is looked for though nothing
/// comes from its program any more: on a busy computer it is written down
/// later.
const LOOKED_FOR: Duration = Duration::from_secs(10);

/// Whether `argv` resumes a Codex that speaks with the shared server: one
/// begun without it says `--no-daemon`.
pub fn resumes(argv: &[String]) -> bool {
    resume::trusted(argv).is_some_and(|argv| matches!(argv.as_slice(), [agent, how, _] if agent == "codex" && how == "resume"))
}

/// The command that resumes conversation `id`, as Codex tells it.
pub fn resumed(id: &str) -> Vec<String> {
    ["codex", "resume", id].map(str::to_owned).to_vec()
}

/// The folder the Codex in process `pid` keeps its own in: the CODEX_HOME
/// that process has. Where the system does not tell what it has, the usual
/// one.
pub fn home(pid: sys::Pid) -> Option<PathBuf> {
    let named = |name| sys::variable(pid, name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let usual = || named("HOME").or_else(|| std::env::var_os("HOME").map(PathBuf::from)).map(|home| home.join(".codex"));
    named("CODEX_HOME").or_else(usual)
}

/// The folder that Codex, run as `command` runs it, keeps its own in: the
/// CODEX_HOME it is given, else `.codex` in its HOME. Not Moonship's own,
/// which may be another's.
pub fn home_of(command: &Command) -> Option<PathBuf> {
    let named = |name: &str| {
        let given = command.get_envs().find(|(key, _)| *key == name).and_then(|(_, value)| value).map(PathBuf::from);
        given.or_else(|| std::env::var_os(name).map(PathBuf::from)).filter(|path| path.is_absolute())
    };
    named("CODEX_HOME").or_else(|| Some(named("HOME")?.join(".codex")))
}

/// Where the server listens, in the folder its Codex keeps its own in.
pub const SOCKET: &str = "app-server-control/app-server-control.sock";

/// The socket of the server the Codex in process `pid` speaks with, this
/// user's own.
pub fn server(pid: sys::Pid) -> Option<PathBuf> {
    socket(&home(pid)?.join(SOCKET))
}

/// The server's socket at `path`, if it is one, and this user's own: where
/// it lies. It is a link to a place whose name is short enough for a
/// socket's.
pub fn socket(path: &Path) -> Option<PathBuf> {
    let path = std::fs::canonicalize(path).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    (meta.file_type().is_socket() && meta.uid() == sys::uid()).then_some(path)
}

/// Whether the Codex in process `pid` speaks with the shared server. One
/// that runs by itself, as one started with other settings (`-c`, `-p`),
/// keeps the lock of its conversation itself.
pub fn shares(pid: sys::Pid) -> bool {
    server(pid).is_some() && locked(pid).is_empty()
}

/// The conversations whose locks the Codex in process `pid` keeps: those it
/// has open itself, and no server for it.
fn locked(pid: sys::Pid) -> Vec<String> {
    let lock = |path: &PathBuf| path.parent().and_then(Path::file_name).is_some_and(|folder| folder == "thread-writer-locks");
    let locks = sys::open_files(pid).into_iter().filter(lock);
    locks.filter_map(|path| path.file_stem()?.to_str().map(str::to_owned)).collect()
}

/// Whether a sub-agent of the Codex in process `pid`, which runs by itself and
/// shows `session`, is at work: it goes on after the turn that began it. That
/// Codex has it open as well, and its record says when a turn begins and ends.
pub fn helper_works(pid: sys::Pid, session: &str) -> bool {
    let Some(home) = home(pid) else { return false };
    let record = |id: &String| records(&home, begun(id)?).find(|(kept, _)| kept == id).map(|(_, record)| record);
    locked(pid).iter().filter(|id| *id != session).filter_map(record).any(|record| in_a_turn(&record))
}

/// Whether the last turn that the `record` of a conversation tells of goes on.
fn in_a_turn(record: &Path) -> bool {
    let Ok(file) = std::fs::File::open(record) else { return false };
    let mut goes_on = false;
    for line in BufReader::new(file).split(b'\n').map_while(Result::ok) {
        // What a line is stands at its head, and what was said after it, where
        // a quote is never bare.
        let head = String::from_utf8_lossy(&line[..line.len().min(200)]);
        let is = |names: &[&str]| head.contains(r#""type":"event_msg""#) && names.iter().any(|name| head.contains(&format!(r#""type":"{name}""#)));
        if is(&["task_started", "turn_started"]) {
            goes_on = true;
        } else if is(&["task_complete", "turn_complete", "turn_aborted"]) {
            goes_on = false;
        }
    }
    goes_on
}

/// The conversation that began `thread`, a sub-agent's, as a server tells it.
pub(crate) fn parent(thread: &J) -> Option<&str> {
    let spawned = || thread.get("source")?.get("subAgent")?.get("thread_spawn")?.str("parent_thread_id");
    thread.str("parentThreadId").or_else(spawned)
}

/// What names the conversation a command of Codex's is run for, in that
/// command's environment.
pub const THREAD: &str = "CODEX_THREAD_ID";

/// Whether process `pid` is the server a person's Codex share.
pub fn serves(pid: sys::Pid) -> bool {
    sys::arguments(pid).iter().any(|word| word == "app-server")
}

/// The conversation Codex's server runs process `pid` for, if it does. What
/// it runs is in no Terminal, and has the MOONSHIP_TERMINAL of the one the
/// server was first started in: another's, or one long closed.
pub fn runs(pid: sys::Pid) -> Option<String> {
    let thread = sys::variable(pid, THREAD)?.into_string().ok().filter(|id| resume::uuid(id))?;
    let mut at = pid;
    for _ in 0..64 {
        if at <= 1 {
            return None;
        }
        if serves(at) {
            return Some(thread);
        }
        at = sys::process(at)?.parent;
    }
    None
}

/// The process of a Codex in the group of programs `front` leads.
pub fn in_front(front: sys::Pid) -> Option<sys::Pid> {
    sys::nearest(front, |pid| Agent::started_with(&sys::arguments(pid)) == Some(Agent::Codex))
}

/// What `title`, as Codex's program sets it, says: without the sign before
/// it while Codex works, and while it waits for an answer.
fn said(title: &str) -> &str {
    let title = title.trim();
    match title.split_once("] Action Required | ") {
        Some((sign, rest)) if sign.starts_with('[') && sign.len() < 8 => rest,
        _ => title.strip_prefix(|sign| ('\u{2800}'..='\u{28ff}').contains(&sign)).map_or(title, str::trim_start),
    }
}

/// The name and the project a title says, "NAME | PROJECT": the project alone
/// while the conversation has no name, as before its first message.
fn named(said: &str) -> Option<(&str, &str)> {
    said.rsplit_once(" | ")
}

/// What the Codex in `folder` that set `title` is called: by its conversation
/// alone, as the project is the workspace's and its Status says what it does.
/// Nothing while that has no name.
pub fn name<'a>(title: &'a str, folder: &str) -> &'a str {
    let said = said(title);
    match named(said) {
        Some((name, project)) if within(project, folder) => name,
        None if within(said, folder) => "",
        _ => said,
    }
}

/// Whether a title that has `said` in it means `whole`: a long one is cut,
/// and blanks are made one.
fn means(said: &str, whole: &str) -> bool {
    let whole = whole.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut = || said.strip_suffix("...").filter(|begins| begins.chars().count() >= 12);
    said == whole || cut().is_some_and(|begins| whole.starts_with(begins))
}

/// Whether a title names `folder` as its `project`: by its own name, or by
/// that of one above it, the repository's.
fn within(project: &str, folder: &str) -> bool {
    Path::new(folder).ancestors().filter_map(|above| above.file_name()?.to_str()).any(|above| means(project, above))
}

/// When the conversation `id` was begun, in milliseconds since 1970: its id
/// tells.
pub(crate) fn begun(id: &str) -> Option<u64> {
    u64::from_str_radix(&id.get(..13)?.replace('-', ""), 16).ok()
}

/// The records of the Codex at `home` of the day `ms` is in and those next
/// to it, as they are kept by the day where one was, each with its
/// conversation: there is one once something was said.
pub(crate) fn records(home: &Path, ms: u64) -> impl Iterator<Item = (String, PathBuf)> {
    days(home, ms).into_iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten().filter_map(|entry| record(&entry))
}

/// The folders these are in, that of the day `ms` is in first.
pub(crate) fn days(home: &Path, ms: u64) -> [PathBuf; 3] {
    let day = ms / 86_400_000;
    [day, day + 1, day.saturating_sub(1)].map(crate::crash::civil).map(|(year, month, day)| home.join(format!("sessions/{year:04}/{month:02}/{day:02}")))
}

/// The conversation a file in one of these is a record of, by its name.
pub(crate) fn record(entry: &std::fs::DirEntry) -> Option<(String, PathBuf)> {
    let name = entry.file_name().into_string().ok()?;
    let id = name.strip_prefix("rollout-")?.get("2026-12-17T20-43-40-".len()..)?.get(..36)?;
    resume::uuid(id).then(|| (id.to_owned(), entry.path()))
}

/// Whether the Codex at `home` keeps the record of conversation `id`, whatever
/// its list of names says.
pub fn keeps(home: &Path, id: &str) -> bool {
    begun(id).is_some_and(|at| records(home, at).any(|(kept, _)| kept == id))
}

/// The folder a conversation works in: the first line of its `record` says.
fn folder(record: &Path) -> Option<String> {
    let mut line = String::new();
    BufReader::new(std::fs::File::open(record).ok()?.take(HEAD)).read_line(&mut line).ok()?;
    J::parse_agent(&line)?.get("payload")?.str("cwd").map(str::to_owned)
}

/// The name of each conversation of the Codex at `home` that has one.
fn names(home: &Path) -> HashMap<String, String> {
    let read = || {
        let mut file = std::fs::File::open(home.join(NAMES)).ok()?;
        let before = file.metadata().ok()?.len().saturating_sub(NAMES_READ);
        file.seek(SeekFrom::Start(before)).ok()?;
        let mut lines = Vec::new();
        file.take(NAMES_READ).read_to_end(&mut lines).ok()?;
        Some(String::from_utf8_lossy(&lines).into_owned())
    };
    let name = |line| {
        let told = J::parse_agent(line)?;
        Some((told.str("id").filter(|id| resume::uuid(id))?.to_owned(), told.str("thread_name")?.to_owned()))
    };
    read().unwrap_or_default().lines().filter_map(name).collect()
}

/// What the Codex in a Terminal shows that does not tell.
#[derive(Debug, Default)]
pub struct Shown {
    /// What its title said last, and when it last said no name: it does so
    /// for a moment whenever it comes to show another conversation, and from
    /// when one is begun until something is said.
    said: String,
    since: Option<SystemTime>,
    /// When it came to say that.
    at: Option<SystemTime>,
    /// The one it showed last, its folder, and when.
    last: Option<(String, String, SystemTime)>,
    /// How the names were when that was found under what its title said.
    names: Option<(SystemTime, u64)>,
    /// The one its chat had it open last, until it shows another.
    opened: Option<Opened>,
    /// The process of which it is known what it took up as it began.
    began: Option<sys::Pid>,
}

/// A conversation that the chat of a Codex had it open.
#[derive(Debug)]
struct Opened {
    pid: sys::Pid,
    session: String,
    folder: String,
    at: SystemTime,
    /// It was seen on the disk, as one is that something was said in.
    kept: bool,
}

impl Shown {
    /// Its program set `title`: whether that says something else than before.
    pub fn titled(&mut self, title: &str) -> bool {
        self.says(title, SystemTime::now())
    }

    fn says(&mut self, title: &str, now: SystemTime) -> bool {
        let said = said(title);
        let other = said != self.said;
        if other {
            said.clone_into(&mut self.said);
            (self.at, self.names) = (Some(now), None);
            if named(said).is_none() {
                (self.since, self.last) = (Some(now), None);
                self.shows_another(now);
            }
        }
        other
    }

    /// Whether its title names a conversation: it shows one.
    pub fn names_one(&self) -> bool {
        named(&self.said).is_some()
    }

    /// Whether it has just named one that is not found yet, and may be in a
    /// moment.
    pub fn awaits(&self) -> bool {
        let just = |at: SystemTime| at.elapsed().is_ok_and(|since| since < LOOKED_FOR);
        self.names_one() && self.last.is_none() && self.opened.is_none() && self.at.is_some_and(just)
    }

    /// Its chat had the Codex in process `pid` open `session`: its title and
    /// its reports of that change may come a moment later than this.
    pub fn opens(&mut self, pid: sys::Pid, session: String, folder: String) {
        self.opened = Some(Opened { pid, session, folder, at: SystemTime::now(), kept: false });
    }

    /// The Codex in process `pid` may have taken up one that goes on in another
    /// folder than its record says, by which it is found nowhere: it shows that
    /// one, unless its title has the name of another by now.
    pub fn begins(&mut self, pid: sys::Pid) {
        let Some((name, _)) = named(&self.said).filter(|_| self.began != Some(pid)) else { return };
        let Some((session, folder)) = start::taken_up(&sys::arguments(pid)).filter(|(session, folder)| moved::is_in("codex", session, folder)) else { return };
        let another = home(pid).and_then(|home| names(&home).remove(&session)).is_some_and(|of| !means(name, &of));
        self.began = Some(pid);
        if !another {
            self.opens(pid, session, folder);
        }
    }

    /// Something its chat did not do shows another conversation.
    fn shows_another(&mut self, now: SystemTime) -> bool {
        self.opened.take_if(|opened| now.duration_since(opened.at).is_ok_and(|since| since > NAMING)).is_some()
    }

    /// The program `pid` told how to resume what it shows, or that it shows
    /// none: whether what its chat had it open goes by that.
    pub fn told(&mut self, pid: sys::Pid) -> bool {
        self.opened.as_ref().is_some_and(|opened| opened.pid == pid) && self.shows_another(SystemTime::now())
    }

    /// What its chat had it open, with the process and the folder, while it
    /// shows that. One begun there has no name before something is said in
    /// it: a name with nothing of it on the disk is another's.
    pub fn opened(&mut self) -> Option<(sys::Pid, String, String)> {
        let has_name = named(&self.said).is_some();
        self.opened.take_if(|opened| {
            if has_name && !opened.kept {
                opened.kept = home(opened.pid).is_some_and(|home| keeps(&home, &opened.session));
            }
            let anothers = has_name && !opened.kept && opened.at.elapsed().is_ok_and(|since| since > NAMING);
            anothers || sys::process(opened.pid).is_none()
        });
        self.opened.as_ref().map(|opened| (opened.pid, opened.session.clone(), opened.folder.clone()))
    }

    /// The conversation the Codex in process `pid` shows, and its folder.
    /// The one that was begun as its title changed; else one it took up
    /// again, the only one of that name and project. None before the first
    /// message, and none where there are two such and neither is in the
    /// `others`, what other Terminals show: a chat missed is found in the
    /// Terminal, a wrong one misleads.
    pub fn look(&mut self, pid: sys::Pid, others: &[String]) -> Option<(String, String)> {
        self.find(&home(pid)?, others, SystemTime::now())
    }

    fn find(&mut self, home: &Path, others: &[String], now: SystemTime) -> Option<(String, String)> {
        let (name, project) = named(&self.said)?;
        let written = std::fs::metadata(home.join(NAMES)).ok().and_then(|meta| Some((meta.modified().ok()?, meta.len())));
        // Nothing else is so called since.
        let same = self.last.is_some() && self.names.is_some() && self.names == written;
        if !same {
            let names = names(home);
            let here = |record: &Path| folder(record).filter(|folder| within(project, folder));
            let is = |id: &String| names.get(id).is_none_or(|of| means(name, of));
            let mut found = HashMap::new();
            if let Some(since) = self.since.and_then(|at| at.duration_since(UNIX_EPOCH).ok()) {
                let (from, to) = ((since - BEGINS).as_millis(), since.as_millis());
                let new = records(home, to as u64).filter(|(id, _)| begun(id).is_some_and(|at| (from..=to).contains(&u128::from(at))) && is(id));
                // What another Terminal shows was begun there.
                found.extend(new.filter(|(id, _)| !others.contains(id)).filter_map(|(id, record)| Some((id, here(&record)?))));
                if found.len() > 1 {
                    found.retain(|id, _| names.contains_key(id));
                }
            }
            if found.is_empty() {
                for id in names.iter().filter(|(_, of)| means(name, of)).map(|(id, _)| id) {
                    let record = begun(id).and_then(|at| records(home, at).find(|(of, _)| of == id));
                    found.extend(record.and_then(|(id, record)| Some((id, here(&record)?))));
                }
            }
            if found.len() > 1 {
                found.retain(|id, _| !others.contains(id));
            }
            let mut found = found.into_iter();
            self.last = match (found.next(), found.next()) {
                (Some((id, folder)), None) => Some((id, folder, now)),
                (Some(_), Some(_)) => None,
                (None, _) => self.last.take().filter(|(_, _, at)| now.duration_since(*at).is_ok_and(|since| since < NAMING)),
            };
            self.names = written.filter(|_| self.last.as_ref().is_some_and(|(_, _, at)| *at == now));
        }
        self.last.as_ref().map(|(id, folder, _)| (id.clone(), folder.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_has_a_name_and_a_project_once_something_was_said() {
        for title in ["hello there | orbit", "⠇ hello there | orbit", "[ ! ] Action Required | hello there | orbit", "[ . ] Action Required | hello there | orbit "] {
            assert_eq!(named(said(title)), Some(("hello there", "orbit")), "{title}");
        }
        for title in ["orbit", "⠋ orbit", "[ ! ] Action Required | orbit", "", "~/Developer"] {
            assert_eq!(named(said(title)), None, "{title}");
        }
        assert_eq!(named(said("⠋ pipes | and ⠋ dots | in it | orbit")), Some(("pipes | and ⠋ dots | in it", "orbit")));
        for (title, called) in [("⠇ hello there | orbit", "hello there"), ("[ ! ] Action Required | hello there | orbit", "hello there"), ("⠋ orbit", ""), ("hello | there | orbit", "hello | there"), ("hello there | elsewhere", "hello there | elsewhere"), ("", "")] {
            assert_eq!(name(title, "/Users/ada/orbit/deep/er"), called, "{title}");
        }
        assert!(means("çok güzel two spaces", "çok güzel  two\nspaces ") && !means("hello", "hello there") && !means("", "hello"));
        // A long one is cut, but not to next to nothing.
        let long = "a name that goes on for rather long so that one can see where a title is cut";
        assert!(means("a name that goes on for rather long so that o...", long) && !means("a name that goes on for rather short so that...", long) && !means("a n...", long));
        assert!(within("orbit", "/Users/ada/orbit") && within("orbit", "/Users/ada/orbit/deep/er") && !within("orbit", "/Users/ada/other"));
    }

    /// As Codex 0.180 writes it down. What was said there counts for nothing.
    #[test]
    fn a_record_says_whether_a_turn_goes_on() {
        let record = std::env::temp_dir().join(format!("ms-codex-turns-{}", std::process::id()));
        let line = |kind: &str, payload: &str| format!("{{\"timestamp\":\"2026-12-24T13:09:12.004Z\",\"type\":\"{kind}\",\"payload\":{payload}}}\n");
        let [begins, ends, stops] = ["task_started", "task_complete", "turn_aborted"].map(|what| line("event_msg", &format!(r#"{{"type":"{what}","turn_id":"01a2a82c-17d1-7402-9ae3-d3fa3ed94d7a"}}"#)));
        let says = line("event_msg", r#"{"type":"agent_message","message":"\"type\":\"task_complete\""}"#);
        let step = line("response_item", r#"{"type":"function_call","name":"task_complete"}"#);
        for (lines, goes_on) in [
            (vec![], false),
            (vec![&begins], true),
            (vec![&begins, &says, &step], true),
            (vec![&begins, &ends], false),
            (vec![&begins, &stops, &says], false),
            (vec![&begins, &ends, &begins], true),
        ] {
            std::fs::write(&record, lines.into_iter().map(String::as_str).collect::<String>()).unwrap();
            assert_eq!(in_a_turn(&record), goes_on, "{}", std::fs::read_to_string(&record).unwrap());
        }
        std::fs::remove_file(&record).unwrap();
        assert!(!in_a_turn(&record));
    }

    /// Codex's own folder, as it is after some conversations, and a Terminal's
    /// title over time.
    struct Kept(PathBuf);

    /// 2026-12-17, 21:00 UTC: past midnight east of there.
    const NOW: u64 = 1_797_541_200_000;

    fn at(ms: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(ms)
    }

    impl Kept {
        fn new(name: &str) -> Kept {
            let home = std::env::temp_dir().join(format!("ms-codex-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            std::fs::create_dir_all(&home).unwrap();
            Kept(home)
        }

        /// A conversation begun in `folder` at `ms`, on the disk once
        /// something was said.
        fn begun(&self, ms: u64, day: &str, folder: &str) -> String {
            let id = format!("{:08x}-{:04x}-7511-a102-89437ce62cbb", ms >> 16, ms & 0xffff);
            let day = self.0.join("sessions").join(day);
            std::fs::create_dir_all(&day).unwrap();
            std::fs::write(day.join(format!("rollout-2026-12-17T20-43-40-{id}.jsonl")), format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":\"{folder}\"}}}}\n{{}}\n")).unwrap();
            id
        }

        fn name(&self, id: &str, name: &str) {
            use std::io::Write;
            let mut names = std::fs::File::options().create(true).append(true).open(self.0.join(NAMES)).unwrap();
            writeln!(names, r#"{{"id":"{id}","thread_name":"{name}","updated_at":"2026-12-17T17:43:45.411739Z"}}"#).unwrap();
        }

        /// What is found under `title`, set and looked at `ms` after NOW.
        fn shows(&self, shown: &mut Shown, title: &str, ms: u64, others: &[&String]) -> Option<String> {
            shown.says(title, at(NOW + ms));
            shown.find(&self.0, &others.iter().map(|id| (*id).clone()).collect::<Vec<_>>(), at(NOW + ms)).map(|(id, _)| id)
        }
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn it_shows_the_conversation_begun_as_its_title_changed_whatever_that_is_called() {
        let (kept, mut seen) = (Kept::new("begun"), Shown::default());
        // One so called is there, from before.
        let old = kept.begun(NOW - 3_600_000, "2026/12/17", "/w/orbit");
        kept.name(&old, "fix the tests");
        assert_eq!(kept.shows(&mut seen, "orbit", 0, &[]), None, "nothing was said");
        let new = kept.begun(NOW - 40, "2026/12/18", "/w/orbit/deep");
        let shows = |seen: &mut Shown, title: &str, ms| kept.shows(seen, title, ms, &[]);
        // From the first message on, before it has a name and after.
        assert_eq!(shows(&mut seen, "⠋ fix the tests | orbit", 60_000).as_ref(), Some(&new));
        kept.name(&new, "fix the tests");
        assert_eq!(shows(&mut seen, "fix the tests | orbit", 61_000).as_ref(), Some(&new));
        // Given another name, the title may say so first, or last.
        assert_eq!(shows(&mut seen, "Repair Tests | orbit", 62_000).as_ref(), Some(&new));
        kept.name(&new, "Repair Tests");
        assert_eq!(shows(&mut seen, "Repair Tests | orbit", 62_500).as_ref(), Some(&new));
        kept.name(&new, "Tests");
        assert_eq!(shows(&mut seen, "Repair Tests | orbit", 63_000).as_ref(), Some(&new));
        assert_eq!(shows(&mut seen, "Repair Tests | orbit", 66_000), None, "that is nobody's name");
        assert_eq!(shows(&mut seen, "Tests | orbit", 66_000).as_ref(), Some(&new));
        // Another takes its place: the one from before, by its name alone.
        assert_eq!(shows(&mut seen, "orbit", 70_000), None);
        assert_eq!(shows(&mut seen, "fix the tests | orbit", 70_001).as_ref(), Some(&old));
        // Back without a moment between: that one has its name to itself.
        assert_eq!(shows(&mut seen, "Tests | orbit", 80_000).as_ref(), Some(&new));
        // In another folder there is none of that name.
        assert_eq!(shows(&mut seen, "other", 90_000), None);
        assert_eq!(shows(&mut seen, "Tests | other", 90_001), None);
    }

    #[test]
    fn of_two_with_one_name_it_shows_the_one_that_no_other_terminal_does() {
        let (kept, title) = (Kept::new("twins"), "hello | orbit");
        let [one, two] = [NOW - 30, NOW - 530].map(|ms| kept.begun(ms, "2026/12/17", "/w/orbit"));
        let mut seen = Shown::default();
        // Begun at once in two Terminals, nobody knows which is here until
        // each has its name.
        assert_eq!(kept.shows(&mut seen, "orbit", 0, &[]), None);
        assert_eq!(kept.shows(&mut seen, title, 10, &[]), None);
        assert_eq!(kept.shows(&mut seen, title, 20, &[&two]).as_ref(), Some(&one));
        assert_eq!(kept.shows(&mut Shown::default(), title, 20, &[&two]), None, "this one saw nothing begin");
        kept.name(&two, "another");
        kept.name(&one, "hello");
        assert_eq!(kept.shows(&mut seen, title, 5_000, &[]).as_ref(), Some(&one));
        // Of one name, what the other shows is not here.
        kept.name(&two, "hello");
        assert_eq!(kept.shows(&mut seen, title, 6_000, &[]), None);
        assert_eq!(kept.shows(&mut seen, title, 7_000, &[&two]).as_ref(), Some(&one));
        // Nor is it known for a Core that did not see them begin.
        assert_eq!(kept.shows(&mut Shown::default(), title, 8_000, &[]), None);
        assert_eq!(kept.shows(&mut Shown::default(), title, 8_000, &[&one]).as_ref(), Some(&two));
        // One begun elsewhere much later changes nothing here.
        kept.name(&two, "another");
        assert_eq!(kept.shows(&mut seen, title, 9_000, &[]).as_ref(), Some(&one));
        let three = kept.begun(NOW + 60_000, "2026/12/17", "/w/orbit");
        kept.name(&three, "hello");
        assert_eq!(kept.shows(&mut seen, title, 61_000, &[]).as_ref(), Some(&one));
    }

    /// What its chat had a Codex open is what it shows until its title, or
    /// it itself, tells of another: its own word of that change comes a
    /// moment late, and none of that is another.
    #[test]
    fn what_its_chat_had_it_open_holds_until_it_shows_another() {
        let me = std::process::id() as sys::Pid;
        let id = "01a2a390-faec-71e3-adb7-0003f4000005";
        let opened = |seen: &mut Shown, ago: Duration| {
            seen.opens(me, id.to_owned(), "/w/orbit".to_owned());
            seen.opened.as_mut().unwrap().at = SystemTime::now() - ago;
        };
        let shows = |seen: &mut Shown| seen.opened().map(|(_, session, _)| session);
        let (mut seen, late) = (Shown::default(), NAMING + Duration::from_secs(1));
        seen.says("fix the tests | orbit", SystemTime::now());
        opened(&mut seen, Duration::from_millis(100));
        seen.says("orbit", SystemTime::now());
        assert!(!seen.told(me) && shows(&mut seen).as_deref() == Some(id));
        // With nothing said in it, for as long as that is so.
        opened(&mut seen, late);
        assert_eq!(shows(&mut seen).as_deref(), Some(id));
        // A name, and no record of it: that is another's.
        seen.says("hello | orbit", SystemTime::now());
        assert_eq!(shows(&mut seen), None);
        // Its title says none for a moment, or it tells: another.
        opened(&mut seen, late);
        seen.says("orbit", SystemTime::now());
        assert_eq!(shows(&mut seen), None);
        opened(&mut seen, late);
        assert!(!seen.told(me + 1) && seen.told(me) && !seen.told(me));
        assert_eq!(shows(&mut seen), None);
        // The process went, whatever is said.
        seen.opens(i32::MAX as sys::Pid, id.to_owned(), "/w/orbit".to_owned());
        assert_eq!(shows(&mut seen), None);
    }
}
