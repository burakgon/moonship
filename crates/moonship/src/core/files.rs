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

/// How many ends of work are remembered, the last ones.
const ENDED: usize = 256;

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
    /// When, in milliseconds since 1970.
    since: f64,
    /// Where each agent last worked and until when, in the order those ended:
    /// it rests since, or its Terminal closed.
    ended: Vec<AtWork>,
    /// How often the program of each Terminal had begun to work by the last
    /// look.
    begun: BTreeMap<u32, u32>,
}

impl Files {
    pub(super) fn new(exe: &Path) -> Files {
        let kept = std::env::var_os("MOONSHIP_NO_CHECKPOINTS").is_none();
        let tell = kept.then(channel).and_then(|(tell, heard)| {
            let exe = exe.to_owned();
            std::thread::Builder::new().name("kept-files".into()).spawn(move || serve(&heard, || start(&exe))).ok().map(|_| tell)
        });
        Files { tell, ..Files::default() }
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
                let ended = (was.works && !(now.works && now.folder == was.folder)).then(|| was.clone());
                if now.works || !known(&now) { self.told.insert(id, now.clone()) } else { self.told.remove(&id) };
                if let Some(was) = ended {
                    self.ends(was, at);
                }
                Some(now)
            }
            // Gone, or no agent any more.
            (Some(_), None) => self.told.remove(&id).filter(|was| was.works).map(|was| self.ends(was, at)),
            (None, Some(now)) if now.works || !self.looked => {
                if now.works {
                    self.told.insert(id, now.clone());
                }
                Some(now)
            }
            (None, _) => None,
        }
    }

    /// Whether the agent in Terminal `id`, which `works` now or does not, began
    /// to and was through with it since the last look, as on a computer with
    /// much to do: no look saw it at work then. Asked before its `news`.
    fn unseen(&mut self, id: u32, begun: u32, works: bool) -> bool {
        // One that came since the last look had begun nothing by then.
        let before = self.begun.insert(id, begun).or(self.looked.then_some(0));
        !works && before.is_some_and(|before| before < begun) && self.told.get(&id).is_none_or(|told| !told.works)
    }

    /// Work that ended at `at`, as `was` tells it: remembered, the last there
    /// was of a Terminal in a folder.
    fn ends(&mut self, was: AtWork, at: f64) -> AtWork {
        let ended = AtWork { works: false, fresh: true, at, ..was };
        self.ended.retain(|other| (other.terminal, &other.folder) != (ended.terminal, &ended.folder));
        self.ended.push(ended.clone());
        self.ended.drain(..self.ended.len().saturating_sub(ENDED));
        ended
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
        if !self.files.looked {
            self.files.since = now;
        }
        for id in ids {
            let is = self.works_on(id, now);
            let works = is.as_ref().is_some_and(|is| is.works);
            let unseen = self.terminals.get(&id).is_some_and(|terminal| self.files.unseen(id, terminal.screen.times_worked(), works) && phase(id, terminal, &self.layout).is_some());
            let mut all: Vec<AtWork> = self.files.news(id, is, now).into_iter().collect();
            // Nobody saw how its files were before it, so none are kept of it:
            // like a chat, it is one that worked beside the others.
            if let Some(terminal) = self.terminals.get(&id).filter(|_| unseen) {
                let worked = AtWork { agent: String::new(), session: String::new(), ..self.where_it_works(id, terminal, now, true, true) };
                all.extend([worked.clone(), self.files.ends(worked, now)]);
            }
            if let Some(tell) = &self.files.tell {
                all.into_iter().for_each(|news| drop(tell.send(news)));
            }
        }
        self.files.begun.retain(|id, _| self.terminals.contains_key(id));
        self.files.looked = true;
    }

    /// What the agent in Terminal `id` does, and where: none where there is
    /// no agent.
    fn works_on(&self, id: u32, now: f64) -> Option<AtWork> {
        let terminal = self.terminals.get(&id)?;
        let phase = phase(id, terminal, &self.layout)?;
        let was = self.files.told.get(&id).filter(|told| told.works);
        // One that asks goes on once it is answered.
        let works = phase == Phase::Works && !speaking(terminal.screen.records()).is_some_and(|record| record.starts || leaves(record).is_some()) || phase == Phase::Asks && (was.is_some() || !self.files.looked);
        if !works && self.files.looked && !self.files.told.contains_key(&id) {
            return None;
        }
        let fresh = self.files.looked;
        // Since when, where it was so before anyone looked: no Core knows
        // the second of every one.
        let since = self.layout.since_of(id).map_or(0, |(_, second)| second);
        let at = if fresh || since == 0 { now } else { since as f64 * 1000.0 };
        Some(self.where_it_works(id, terminal, at, works, fresh))
    }

    /// The agent in Terminal `id` that `works` since `at`, or does not, with
    /// where that is.
    fn where_it_works(&self, id: u32, terminal: &Terminal, at: f64, works: bool, fresh: bool) -> AtWork {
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
        AtWork { terminal: id, at, works, fresh, agent, session, folder, of }
    }

    /// Every agent that works in a Terminal now or did after `since`, in
    /// milliseconds since 1970, a line each as the program beside the Core is
    /// told it, with where. A chat asks as a turn of its own ends: whose
    /// change is whose in another repository of its project nobody can tell
    /// where another agent worked there meanwhile.
    pub(super) fn worked(&mut self, since: f64) -> Result<String, String> {
        if self.files.tell.is_none() {
            return Err("This Moonship keeps no files.".into());
        }
        // What was heard in this very turn counts too.
        self.tell_files();
        let now = self.files.told.values().filter(|told| told.works);
        let ended = self.files.ended.iter().filter(|ended| ended.at >= since);
        let mut lines: Vec<String> = now.chain(ended).map(AtWork::line).collect();
        // What ended before this Core took over nobody heard. Since which
        // second an agent rests is known all the same, but not whether it
        // worked before that: it may have.
        if since < self.files.since {
            let rests = self.terminals.iter().filter_map(|(&id, terminal)| {
                let (_, second) = self.layout.since_of(id).filter(|(phase, _)| !matches!(phase, Phase::Works | Phase::Asks))?;
                let at = second as f64 * 1000.0 + 999.0;
                (at >= since && second as f64 * 1000.0 < self.files.since).then(|| self.where_it_works(id, terminal, at, false, false).line())
            });
            lines.extend(rests);
        }
        Ok(lines.join("\n"))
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
        if !told.works && !told.fresh && crate::chat::left_open(&told).is_ok_and(|open| open.is_empty()) {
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

    #[test]
    fn work_that_was_over_between_two_looks_is_known_by_how_often_it_began() {
        let mut files = Files::default();
        // What was before the first look nobody tells.
        assert!(!files.unseen(1, 3, false));
        files.looked = true;
        assert!(!files.unseen(1, 3, false));
        assert!(files.unseen(1, 4, false) && !files.unseen(1, 4, false));
        // Of one that came since, all of it.
        assert!(files.unseen(2, 1, false) && !files.unseen(3, 0, false));
        // At work now, or at the last look: that is told as it ends.
        assert!(!files.unseen(1, 6, true));
        files.news(1, Some(told(1, true, "a")), 0.0);
        assert!(!files.unseen(1, 7, false));
        files.news(1, Some(told(1, false, "a")), 0.0);
        assert!(files.unseen(1, 8, false));
    }

    #[test]
    fn where_each_agent_worked_and_until_when_is_remembered_once_it_rests_or_is_gone() {
        let mut files = Files { looked: true, ..Files::default() };
        let ended = |files: &Files| files.ended.iter().map(|ended| format!("{} {} {}", ended.terminal, ended.folder, ended.at)).collect::<Vec<_>>();
        let there = |id: u32, works: bool, folder: &str| AtWork { folder: folder.into(), ..told(id, works, "a") };
        // One that only sits there did nothing.
        files.news(1, Some(there(1, false, "/work/a")), 1.0);
        files.news(1, Some(there(1, true, "/work/a")), 2.0);
        files.news(2, Some(there(2, true, "/work/b")), 3.0);
        assert!(ended(&files).is_empty());
        files.news(1, Some(there(1, false, "/work/a")), 4.0);
        files.news(2, None, 5.0);
        assert_eq!(ended(&files), ["1 /work/a 4", "2 /work/b 5"]);
        // The last time of each; and in another folder in the same breath.
        files.news(1, Some(there(1, true, "/work/a")), 6.0);
        files.news(1, Some(AtWork { session: "b".into(), ..there(1, true, "/work/c") }), 7.0);
        assert_eq!(ended(&files), ["2 /work/b 5", "1 /work/a 7"]);
        for id in 0..2 * ENDED as u32 {
            files.news(id, Some(there(id, true, "/work/d")), 8.0);
            files.news(id, None, 9.0);
        }
        assert_eq!((files.ended.len(), files.ended[0].terminal), (ENDED, ENDED as u32));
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
