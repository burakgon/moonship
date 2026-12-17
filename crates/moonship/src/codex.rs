//! Codex's own program in a Terminal, as far as Moonship knows it from
//! outside: which server it speaks with, and which conversation it shows.
//! Since 0.156 every Codex of a user shares one server, kept running in the
//! background; its conversation goes on there, and any other client can join
//! it. Codex tells how to resume that conversation, but not where it was
//! started with options of its own (`--yolo`, `-m`), which resuming it would
//! lose. Then its title names the conversation, and files in Codex's own
//! folder say which has that name.

use crate::chat::js::J;
use crate::{resume, sys};
use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How it calls itself in its reports.
pub const APP: &str = "codex";

/// In its own folder, a line with the name of a conversation whenever one is
/// named: the last counts.
const NAMES: &str = "session_index.jsonl";
/// How much of them is read, from the end.
const NAMES_READ: u64 = 4 << 20;

/// There, too, an empty file for each conversation its programs took up,
/// touched whenever one is begun or resumed.
const TAKEN_UP: &str = "tui-thread-reference-capabilities";

/// How much earlier than its program a file may seem to be: a system counts
/// the time a process began at in steps.
const STEP: Duration = Duration::from_secs(2);

/// How long a title may say a name no conversation has yet, or has no more:
/// a new name does not come to both at once.
const NAMING: Duration = Duration::from_secs(2);

/// How long the first line of a conversation's record may be.
const HEAD: u64 = 1 << 20;

/// Whether `argv` resumes a Codex that speaks with the shared server: one
/// begun without it says `--no-daemon`.
pub fn resumes(argv: &[String]) -> bool {
    resume::trusted(argv).is_some_and(|argv| matches!(argv.as_slice(), [agent, how, _] if agent == "codex" && how == "resume"))
}

/// The folder the Codex in process `pid` keeps its own in: the CODEX_HOME
/// that process has. Where the system does not tell what it has, the usual
/// one.
fn home(pid: sys::Pid) -> Option<PathBuf> {
    let named = |name| sys::variable(pid, name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let usual = || named("HOME").or_else(|| std::env::var_os("HOME").map(PathBuf::from)).map(|home| home.join(".codex"));
    named("CODEX_HOME").or_else(usual)
}

/// The socket of the server the Codex in process `pid` speaks with, this
/// user's own.
pub fn server(pid: sys::Pid) -> Option<PathBuf> {
    // It is a link to a place whose name is short enough for a socket's.
    let path = std::fs::canonicalize(home(pid)?.join("app-server-control/app-server-control.sock")).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    (meta.file_type().is_socket() && meta.uid() == sys::uid()).then_some(path)
}

/// The process of a Codex that speaks with the shared server, in the group
/// of programs `front` leads.
pub fn in_front(front: sys::Pid) -> Option<sys::Pid> {
    sys::nearest(front, |pid| shares(&sys::arguments(pid)) && server(pid).is_some())
}

/// Whether a program started with `argv` is a Codex that speaks with the
/// shared server, by itself or run by an interpreter, as npm's is.
fn shares(argv: &[String]) -> bool {
    let codex = |word: &String| Path::new(word).file_name().is_some_and(|name| name == "codex" || name == "codex.js");
    let is = argv.first().is_some_and(codex) || argv.get(1).is_some_and(|word| word.contains('/') && codex(word));
    is && !argv.iter().any(|word| word == "--no-daemon")
}

/// The name and the project in `title`, as Codex's program sets it, "NAME |
/// PROJECT": only the project while the conversation has no name, as before
/// the first message. A sign stands before them while it works, and while it
/// waits for an answer.
fn named(title: &str) -> Option<(&str, &str)> {
    let title = title.trim();
    let title = match title.split_once("] Action Required | ") {
        Some((sign, rest)) if sign.starts_with('[') && sign.len() < 8 => rest,
        _ => title.strip_prefix(|sign| ('\u{2800}'..='\u{28ff}').contains(&sign)).map_or(title, str::trim_start),
    };
    title.rsplit_once(" | ")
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

/// The folder the conversation `id` of the Codex at `home` works in: the
/// first line of its record tells it. Records are kept by the day, where it
/// was begun; the id says when that was.
fn folder(home: &Path, id: &str) -> Option<String> {
    let begun = u64::from_str_radix(&id.replace('-', "")[..12], 16).ok()? / 86_400_000;
    let record = [begun, begun + 1, begun.saturating_sub(1)].into_iter().find_map(|day| {
        let (year, month, day) = crate::crash::civil(day);
        let records = std::fs::read_dir(home.join(format!("sessions/{year:04}/{month:02}/{day:02}"))).ok()?;
        records.flatten().map(|entry| entry.path()).find(|path| path.file_stem().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(id)))
    })?;
    let mut line = String::new();
    BufReader::new(std::fs::File::open(record).ok()?.take(HEAD)).read_line(&mut line).ok()?;
    J::parse_agent(&line)?.get("payload")?.str("cwd").map(str::to_owned)
}

/// The conversations of the Codex at `home` whose name a title says as
/// `said`.
fn called(home: &Path, said: &str) -> Vec<String> {
    let read = || {
        let mut file = std::fs::File::open(home.join(NAMES)).ok()?;
        let before = file.metadata().ok()?.len().saturating_sub(NAMES_READ);
        file.seek(SeekFrom::Start(before)).ok()?;
        let mut names = Vec::new();
        file.take(NAMES_READ).read_to_end(&mut names).ok()?;
        Some(String::from_utf8_lossy(&names).into_owned())
    };
    let (names, mut seen) = (read().unwrap_or_default(), HashSet::new());
    let last = names.lines().rev().filter_map(J::parse_agent).filter(|told| told.str("id").is_some_and(|id| resume::uuid(id) && seen.insert(id.to_owned())));
    last.filter(|told| told.str("thread_name").is_some_and(|name| means(said, name))).filter_map(|told| told.str("id").map(str::to_owned)).collect()
}

/// What the Codex in a Terminal shows that does not tell.
#[derive(Debug, Default)]
pub struct Shown {
    pid: sys::Pid,
    /// The name its title had when it was last looked for, and how the names
    /// were then.
    asked: Option<(String, Option<(SystemTime, u64)>)>,
    /// The conversations called that, and the folder of each that is known.
    called: Vec<String>,
    folders: BTreeMap<String, String>,
    /// The one it showed last, its folder, and when.
    last: Option<(String, String, SystemTime)>,
    /// It began another since it last showed one: what it shows was taken up
    /// after that.
    left: Option<SystemTime>,
}

impl Shown {
    /// The conversation the Codex in process `pid` shows under `title`, and
    /// its folder: the one of that name and project that a Codex took up
    /// since this one began. None before the first message, and where there
    /// are two such and neither is shown in one of the `others`, the other
    /// Terminals: a chat missed is found in the Terminal, a wrong one
    /// misleads.
    pub fn look(&mut self, pid: sys::Pid, title: &str, others: &[String]) -> Option<(String, String)> {
        let began = UNIX_EPOCH + Duration::from_micros(sys::process(pid)?.started);
        if self.pid != pid {
            *self = Shown { pid, ..Shown::default() };
        }
        self.find(&home(pid)?, began, title, others, SystemTime::now())
    }

    fn find(&mut self, home: &Path, began: SystemTime, title: &str, others: &[String], now: SystemTime) -> Option<(String, String)> {
        let Some((name, project)) = named(title) else {
            self.left = self.last.take().map(|(_, _, at)| at).or(self.left);
            return None;
        };
        let since = self.left.unwrap_or(began) - STEP;
        let names = std::fs::metadata(home.join(NAMES)).ok().and_then(|meta| Some((meta.modified().ok()?, meta.len())));
        let asks = (name.to_owned(), names);
        if self.asked.as_ref() != Some(&asks) {
            self.called = called(home, name);
            self.asked = Some(asks);
        }
        let taken_up = |id: &&String| std::fs::metadata(home.join(TAKEN_UP).join(id)).and_then(|meta| meta.modified()).is_ok_and(|at| at >= since);
        let mut found = Vec::new();
        for id in self.called.iter().filter(taken_up) {
            if !self.folders.contains_key(id) {
                self.folders.extend(folder(home, id).map(|folder| (id.clone(), folder)));
            }
            found.extend(self.folders.get(id).filter(|folder| within(project, folder)).map(|folder| (id.clone(), folder.clone())));
        }
        if found.len() > 1 {
            found.retain(|(id, _)| !others.contains(id));
        }
        self.last = match (found.pop(), found.is_empty()) {
            (Some((id, folder)), true) => Some((id, folder, now)),
            (Some(_), false) => None,
            (None, _) => self.last.take().filter(|(_, _, at)| now.duration_since(*at).is_ok_and(|since| since < NAMING)),
        };
        self.last.as_ref().map(|(id, folder, _)| (id.clone(), folder.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_has_a_name_and_a_project_once_something_was_said() {
        for title in ["hello there | orbit", "⠇ hello there | orbit", "[ ! ] Action Required | hello there | orbit", "[ . ] Action Required | hello there | orbit "] {
            assert_eq!(named(title), Some(("hello there", "orbit")), "{title}");
        }
        for title in ["orbit", "⠋ orbit", "[ ! ] Action Required | orbit", "", "~/Developer"] {
            assert_eq!(named(title), None, "{title}");
        }
        assert_eq!(named("⠋ pipes | and ⠋ dots | in it | orbit"), Some(("pipes | and ⠋ dots | in it", "orbit")));
        assert!(means("çok güzel two spaces", "çok güzel  two\nspaces ") && !means("hello", "hello there") && !means("", "hello"));
        // A long one is cut, but not to next to nothing.
        let long = "a name that goes on for rather long so that one can see where a title is cut";
        assert!(means("a name that goes on for rather long so that o...", long) && !means("a name that goes on for rather short so that...", long) && !means("a n...", long));
        assert!(within("orbit", "/Users/ada/orbit") && within("orbit", "/Users/ada/orbit/deep/er") && !within("orbit", "/Users/ada/other"));
    }

    #[test]
    fn a_codex_is_known_by_what_it_was_started_with() {
        let words = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        for line in ["codex --yolo", "/opt/bin/codex -m gpt-6.3-astra", "node /opt/lib/node_modules/@openai/codex/bin/codex.js --yolo", "/usr/bin/perl /tmp/bin/codex"] {
            assert!(shares(&words(line)), "{line}");
        }
        for line in ["codex --yolo --no-daemon", "ssh codex", "ssh studio codex", "vim codex", "zsh", "codex-code-mode-host"] {
            assert!(!shares(&words(line)), "{line}");
        }
        assert!(!shares(&[]));
    }

    /// Codex's own folder, as it is after this many conversations.
    struct Kept(PathBuf);

    impl Kept {
        fn new(name: &str) -> Kept {
            let home = std::env::temp_dir().join(format!("ms-codex-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            std::fs::create_dir_all(home.join(TAKEN_UP)).unwrap();
            Kept(home)
        }

        /// A conversation begun in `folder`, the `n`th millisecond of a day.
        fn begun(&self, n: u64, folder: &str) -> String {
            let id = format!("01a2851a-{n:04x}-7511-a102-89437ce62cbb");
            let day = self.0.join("sessions/2026/12/17");
            std::fs::create_dir_all(&day).unwrap();
            std::fs::write(day.join(format!("rollout-2026-12-17T20-43-40-{id}.jsonl")), format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":\"{folder}\"}}}}\n{{}}\n")).unwrap();
            id
        }

        fn taken_up(&self, id: &str, at: SystemTime) {
            std::fs::File::create(self.0.join(TAKEN_UP).join(id)).unwrap().set_modified(at).unwrap();
        }

        fn name(&self, id: &str, name: &str) {
            use std::io::Write;
            let mut names = std::fs::File::options().create(true).append(true).open(self.0.join(NAMES)).unwrap();
            writeln!(names, r#"{{"id":"{id}","thread_name":"{name}","updated_at":"2026-12-17T17:43:45.411739Z"}}"#).unwrap();
        }
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_it_shows_is_the_one_so_called_there_that_was_taken_up_since_it_began() {
        let kept = Kept::new("shown");
        let now = SystemTime::now();
        let (began, before) = (now - Duration::from_secs(60), now - Duration::from_secs(120));
        let shown = |shown: &mut Shown, title: &str, now: SystemTime| shown.find(&kept.0, began, title, &[], now).map(|(id, folder)| format!("{} {folder}", &id[9..13]));
        let mut seen = Shown::default();
        assert_eq!(shown(&mut seen, "hello | orbit", now), None, "nothing is there");
        // One of before, one elsewhere, one nobody took up, and this.
        let ids = [(1, "/w/orbit"), (2, "/w/other"), (3, "/w/orbit"), (4, "/w/orbit/deep")].map(|(n, folder)| kept.begun(n, folder));
        for (id, at) in [(&ids[0], before), (&ids[1], now), (&ids[3], now)] {
            kept.taken_up(id, at);
        }
        for id in &ids {
            kept.name(id, "hello");
        }
        assert_eq!(shown(&mut seen, "⠇ hello | orbit", now).as_deref(), Some("0004 /w/orbit/deep"));
        assert_eq!(shown(&mut seen, "hello | other", now).as_deref(), Some("0002 /w/other"));
        assert_eq!(shown(&mut seen, "orbit", now), None, "a new one says nothing yet");
        assert_eq!(shown(&mut seen, "something else | orbit", now), None);
        // Given another name, its title may say so first.
        assert_eq!(shown(&mut seen, "hello | orbit", now).as_deref(), Some("0004 /w/orbit/deep"));
        assert_eq!(shown(&mut seen, "my own name | orbit", now + NAMING / 2).as_deref(), Some("0004 /w/orbit/deep"));
        assert_eq!(shown(&mut seen, "my own name | orbit", now + NAMING), None, "that is nobody's name");
        kept.name(&ids[3], "my own name");
        assert_eq!(shown(&mut seen, "my own name | orbit", now + NAMING).as_deref(), Some("0004 /w/orbit/deep"));
        assert_eq!(shown(&mut seen, "hello | orbit", now + NAMING * 3), None, "that was its name");
        // Another process has shown nothing yet.
        let pid = i32::try_from(std::process::id()).unwrap();
        assert_eq!(seen.look(pid, "my own name | orbit", &[]), None);
        assert_eq!((seen.pid, seen.last.is_none()), (pid, true));
    }

    #[test]
    fn of_two_with_one_name_it_shows_the_one_that_no_other_terminal_does_or_that_came_after() {
        let kept = Kept::new("twins");
        let (now, title) = (SystemTime::now(), "hello | orbit");
        let began = now - Duration::from_secs(60);
        let later = now + Duration::from_secs(10);
        let [one, two] = [1, 2].map(|n| kept.begun(n, "/w/orbit"));
        let shown = |shown: &mut Shown, title: &str, others: &[String], now: SystemTime| shown.find(&kept.0, began, title, others, now).map(|(id, _)| id);
        let (mut here, mut there) = (Shown::default(), Shown::default());
        kept.taken_up(&one, now);
        kept.name(&one, "hello");
        assert_eq!(shown(&mut here, title, &[], now).as_ref(), Some(&one));
        // It is in another Terminal that the second began.
        kept.taken_up(&two, later);
        kept.name(&two, "hello");
        assert_eq!(shown(&mut there, title, std::slice::from_ref(&one), later).as_ref(), Some(&two));
        assert_eq!(shown(&mut here, title, std::slice::from_ref(&two), later).as_ref(), Some(&one));
        // Where no Terminal shows either, nobody knows, and it is not the last.
        assert_eq!(shown(&mut here, title, &[], later), None);
        // It began here, with the same words as the one before.
        let mut again = Shown::default();
        kept.taken_up(&two, began - Duration::from_secs(60));
        assert_eq!(shown(&mut again, title, &[], now + STEP * 2).as_ref(), Some(&one));
        assert_eq!(shown(&mut again, "orbit", &[], later), None);
        kept.taken_up(&two, later);
        for _ in 0..2 {
            assert_eq!(shown(&mut again, "⠋ orbit", &[], later), None);
            assert_eq!(shown(&mut again, title, &[], later).as_ref(), Some(&two));
        }
    }
}
