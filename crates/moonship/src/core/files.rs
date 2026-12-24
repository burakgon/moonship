//! The files of agents at work in Terminals: the Core tells the program
//! beside it (`moonship chat keep`) who works where, as that begins and ends,
//! and it keeps them (`chat::kept`). Nothing here waits for it. The lines go
//! to it from a thread of their own, which starts the program with the first
//! agent that works, tells a new one all there is where one ended by itself,
//! and lets it go some minutes after the last agent rested.

use super::*;
use crate::chat::AtWork;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

/// How long the program stays with no agent at work: what it knows of a
/// folder's files makes the next look at them a quick one.
const REST: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub(super) struct Files {
    /// None where no files are kept.
    tell: Option<Sender<AtWork>>,
    /// Each Terminal at work as it was last told, and each at rest whose
    /// agent did not tell yet which conversation that was in.
    told: BTreeMap<u32, AtWork>,
    /// Whether every Terminal was looked at once: what is so by then began
    /// before, and nobody saw when.
    looked: bool,
}

impl Files {
    pub(super) fn new(exe: &Path) -> Files {
        let kept = std::env::var_os("MOONSHIP_NO_CHECKPOINTS").is_none();
        let tell = kept.then(channel).and_then(|(tell, heard)| {
            let exe = exe.to_owned();
            std::thread::Builder::new().name("kept-files".into()).spawn(move || serve(&heard, || start(&exe))).ok().map(|_| tell)
        });
        Files { tell, told: BTreeMap::new(), looked: false }
    }

    /// What is to be told of Terminal `id`, whose agent works or not (`now`),
    /// if that is news at `at`.
    fn news(&mut self, id: u32, now: Option<AtWork>, at: f64) -> Option<AtWork> {
        let known = |told: &AtWork| told.agent.is_empty() || !told.session.is_empty();
        match (self.told.get(&id), now) {
            (Some(was), Some(now)) => {
                let same = (was.works, &was.agent, &was.session, &was.of) == (now.works, &now.agent, &now.session, &now.of);
                // At rest, it is told once more: when its conversation is known.
                if same || !was.works && !now.works && !known(&now) {
                    return None;
                }
                if now.works || !known(&now) { self.told.insert(id, now.clone()) } else { self.told.remove(&id) };
                Some(now)
            }
            // Gone, or no agent any more.
            (Some(_), None) => self.told.remove(&id).filter(|was| was.works).map(|was| AtWork { works: false, fresh: true, at, ..was }),
            (None, Some(now)) if now.works || !self.looked => {
                if now.works {
                    self.told.insert(id, now.clone());
                }
                Some(now)
            }
            (None, _) => None,
        }
    }
}

impl Core {
    /// Tells of the agents that began to work since the last turn, or rest
    /// again.
    pub(super) fn tell_files(&mut self) {
        if self.files.tell.is_none() || self.files.looked && !self.layout_changed && self.changed.is_empty() {
            return;
        }
        let ids: BTreeSet<u32> = if self.files.looked && !self.layout_changed { self.changed.clone() } else { self.terminals.keys().chain(self.files.told.keys()).copied().collect() };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |since| since.as_millis() as f64);
        for id in ids {
            let is = self.at_work(id, now);
            if let Some(news) = self.files.news(id, is, now)
                && let Some(tell) = &self.files.tell
            {
                let _ = tell.send(news);
            }
        }
        self.files.looked = true;
    }

    /// What the agent in Terminal `id` does, and where: none where there is
    /// no agent.
    fn at_work(&self, id: u32, now: f64) -> Option<AtWork> {
        let terminal = self.terminals.get(&id)?;
        let phase = phase(id, terminal, &self.layout)?;
        let was = self.files.told.get(&id).filter(|told| told.works);
        // One that asks goes on once it is answered.
        let works = phase == Phase::Works && !speaking(terminal.screen.records()).is_some_and(rests) || phase == Phase::Asks && (was.is_some() || !self.files.looked);
        if !works && self.files.looked && !self.files.told.contains_key(&id) {
            return None;
        }
        let fresh = self.files.looked;
        // Since when, where it was so before anyone looked: no Core knows
        // the second of every one.
        let since = self.layout.since_of(id).map_or(0, |(_, second)| second);
        let at = if fresh || since == 0 { now } else { since as f64 * 1000.0 };
        // A chat keeps its own files, and a Helper's are of the turn it is
        // asked in.
        let theirs = self.layout.consultations.latest(id).is_some() || self.layout.chats().iter().any(|(chat, _)| *chat == id);
        let shown = if theirs { None } else { self.layout.conversation(id) };
        let (agent, session, folder) = match shown {
            Some(Conversation { agent, session, folder, .. }) => (agent.to_owned(), session, folder),
            None => {
                let app = agent(id, terminal, &self.layout).map(|agent| agent.app).unwrap_or_default();
                let kept = !theirs && matches!(app.as_str(), "claude" | "codex" | "pi" | "antigravity");
                (if kept { app } else { String::new() }, String::new(), None)
            }
        };
        let folder = folder.or_else(|| self.layout.folder(id).map(str::to_owned)).unwrap_or_default();
        let of = std::iter::successors(self.layout.opener(id), |&opener| self.layout.opener(opener)).take(16).collect();
        Some(AtWork { terminal: id, at, works, fresh, agent, session, folder, of })
    }
}

/// Passes on what is heard to the program that `start` starts, for as long
/// as there is anything to hear.
fn serve<W: Write>(heard: &Receiver<AtWork>, start: impl Fn() -> Option<W>) {
    let mut works: BTreeMap<u32, AtWork> = BTreeMap::new();
    let mut beside: Option<W> = None;
    loop {
        let next = if beside.is_some() && works.is_empty() { heard.recv_timeout(REST) } else { heard.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        let told = match next {
            Ok(told) => told,
            // It ends once it did what it was told.
            Err(RecvTimeoutError::Timeout) => {
                beside = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let id = told.terminal;
        // At rest since before anyone looked: there may be work nobody saw
        // the end of, and most often there is none.
        if !told.works && !told.fresh && crate::chat::left_open(&told).is_empty() {
            continue;
        }
        let mut line = told.clone();
        for _ in 0..2 {
            if beside.is_none() {
                beside = start();
                // It hears of the others as they are.
                for (_, other) in works.iter().filter(|(other, _)| **other != id) {
                    beside = beside.and_then(|mut to| say(&mut to, &AtWork { fresh: false, ..other.clone() }).then_some(to));
                }
                // Its end is news only to one that knew of its beginning.
                line.fresh &= told.works;
            }
            if beside.as_mut().is_none_or(|to| say(to, &line)) {
                break;
            }
            // It ended by itself: once more, with another.
            beside = None;
        }
        if told.works { works.insert(id, told) } else { works.remove(&id) };
    }
}

fn say(to: &mut impl Write, told: &AtWork) -> bool {
    to.write_all(format!("{}\n", told.line()).as_bytes()).and_then(|()| to.flush()).is_ok()
}

/// Starts the program, which goes on in a process that is nobody's child.
fn start(exe: &Path) -> Option<ChildStdin> {
    let mut command = Command::new(exe);
    command.args(["chat", "keep"]).current_dir("/").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).env_remove("MOONSHIP_TERMINAL");
    let mut child = sys::detached(&mut command).ok()?;
    let to = child.stdin.take();
    let _ = child.wait();
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(terminal: u32, works: bool, session: &str) -> AtWork {
        AtWork { terminal, at: 1_000.0, works, fresh: true, agent: "codex".into(), session: session.into(), folder: "/work/orbit".into(), of: Vec::new() }
    }

    #[test]
    fn what_an_agent_does_is_told_once_as_it_changes() {
        let mut files = Files::default();
        // As the Core begins, also of those at rest.
        assert_eq!(files.news(1, Some(told(1, false, "a")), 0.0), Some(told(1, false, "a")));
        assert_eq!(files.news(2, Some(told(2, true, "b")), 0.0), Some(told(2, true, "b")));
        files.looked = true;
        assert_eq!((files.news(1, Some(told(1, false, "a")), 0.0), files.news(3, None, 0.0)), (None, None));
        assert_eq!(files.news(2, Some(AtWork { at: 9_000.0, folder: "/elsewhere".into(), ..told(2, true, "b") }), 0.0), None);
        // Another conversation while it works, and its end.
        assert_eq!(files.news(2, Some(told(2, true, "c")), 0.0), Some(told(2, true, "c")));
        assert_eq!(files.news(2, Some(told(2, false, "c")), 0.0), Some(told(2, false, "c")));
        assert_eq!(files.news(2, Some(told(2, false, "d")), 0.0), None);
        // A conversation known only once it rests is told then.
        assert_eq!(files.news(1, Some(told(1, true, "")), 0.0), Some(told(1, true, "")));
        assert_eq!(files.news(1, Some(told(1, false, "")), 0.0), Some(told(1, false, "")));
        assert_eq!(files.news(1, Some(told(1, false, "")), 0.0), None);
        assert_eq!(files.news(1, Some(told(1, false, "e")), 0.0), Some(told(1, false, "e")));
        assert_eq!(files.news(1, Some(told(1, false, "e")), 0.0), None);
        // Its Terminal closed in the middle of it.
        files.news(1, Some(told(1, true, "e")), 0.0);
        assert_eq!(files.news(1, None, 5_000.0), Some(AtWork { at: 5_000.0, ..told(1, false, "e") }));
        assert!(files.told.is_empty());
    }

    /// Where the lines go: each program started has its own, and one that
    /// ended takes none.
    #[derive(Clone, Default)]
    struct Heard(std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>>, usize);

    impl Write for Heard {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut all = self.0.lock().unwrap();
            if self.1 == 1 && all[0].len() == 2 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            all[self.1 - 1].push(String::from_utf8(bytes.to_vec()).unwrap());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_program_that_ended_by_itself_is_followed_by_one_that_hears_all_there_is() {
        let all = Heard::default();
        let (tell, heard) = channel();
        // At rest, with nothing left open: no program is started for it.
        tell.send(AtWork { fresh: false, ..told(9, false, "none") }).unwrap();
        for news in [told(1, true, "a"), told(2, true, "b"), told(3, true, "c"), told(1, false, "a")] {
            tell.send(news).unwrap();
        }
        drop(tell);
        serve(&heard, || {
            let mut started = all.0.lock().unwrap();
            started.push(Vec::new());
            Some(Heard(all.0.clone(), started.len()))
        });
        let line = |told: AtWork| told.line() + "\n";
        let again = |told: AtWork| line(AtWork { fresh: false, ..told });
        let started = all.0.lock().unwrap();
        assert_eq!(started[0], [line(told(1, true, "a")), line(told(2, true, "b"))]);
        assert_eq!(started[1], [again(told(1, true, "a")), again(told(2, true, "b")), line(told(3, true, "c")), line(told(1, false, "a"))]);
    }
}
