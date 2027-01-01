//! The Core's side of setting up the agents of this computer (ADR 0072). It
//! looks at them as it begins, and as an agent or a profile comes: never in
//! between, and never in its loop, as their folders may be on a disk that
//! does not answer. One thread does it, one thing after another, and what
//! windows and commands say of it waits its turn there. How it stands goes
//! to every window with the list of projects.

use super::*;
use crate::agents::setup::{self, Told};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

/// How long after a look that found something it could not read the next one
/// is.
const AGAIN: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(super) struct SetUp {
    /// The agents that were found when it was looked at last; none before.
    found: Option<Vec<Agent>>,
    /// Something came that may change it, and the look at that is under way.
    due: bool,
    looking: bool,
    /// Whether this Core looks by itself ([`by_itself`]).
    looks: bool,
    /// The Terminals in which an agent is being installed.
    installing: BTreeSet<u32>,
    work: Option<Work>,
    /// Those that wait for an answer, each with the number of what it asked.
    waiting: Vec<(RawFd, u64)>,
    asked: u64,
    /// Why the last look by itself found nothing out, said once.
    unread: String,
}

/// The thread's ends.
struct Work {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// Where the thread says that it is done with one.
    ear: UnixStream,
}

enum Job {
    Tend,
    Asked(u64, Vec<String>),
}

/// How a look by itself went, or what one of `waiting` is answered.
struct Done(Option<u64>, Result<Told, String>);

impl SetUp {
    fn start(&mut self, exe: &Path) -> io::Result<RawFd> {
        let (ear, mouth) = UnixStream::pair()?;
        ear.set_nonblocking(true)?;
        mouth.set_nonblocking(true)?;
        let fd = ear.as_raw_fd();
        let ((jobs, todo), (tell, done)) = (channel::<Job>(), channel());
        let exe = exe.to_owned();
        std::thread::Builder::new().name("agent-setup".into()).spawn(move || {
            let mut fell = false;
            loop {
                let job = match if fell { todo.recv_timeout(AGAIN) } else { todo.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) => Job::Tend,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                let done = match job {
                    Job::Tend => Done(None, setup::tend()),
                    Job::Asked(number, words) if words == ["away"] => Done(Some(number), taken_away(&exe)),
                    Job::Asked(number, words) => Done(Some(number), setup::asked(&words)),
                };
                fell = if done.0.is_none() { done.1.is_err() } else { fell };
                if tell.send(done).is_err() {
                    return;
                }
                // Full, it was told already.
                let _ = (&mouth).write(&[0]);
            }
        })?;
        self.work = Some(Work { jobs, done, ear });
        Ok(fd)
    }

    fn give(&self, job: Job) -> bool {
        self.work.as_ref().is_some_and(|work| work.jobs.send(job).is_ok())
    }

    /// Whether `client` waits for an answer from here: what it asks after
    /// that waits too.
    pub(super) fn awaited_by(&self, client: RawFd) -> bool {
        self.waiting.iter().any(|(fd, _)| *fd == client)
    }

    pub(super) fn client_gone(&mut self, client: RawFd) {
        self.waiting.retain(|(fd, _)| *fd != client);
    }

    /// Something came that may be an agent or a profile that is not set up.
    pub(super) fn look(&mut self) {
        self.due = true;
    }

    /// The same of an agent that runs: one that was there at the last look
    /// is no news.
    pub(super) fn seen(&mut self, agent: Agent) {
        let known = |found: &Vec<Agent>| found.contains(&agent) || !crate::agents::SETS_UP.contains(&agent);
        self.due |= !self.found.as_ref().is_none_or(known);
    }
}

/// `moonship skill remove`, which knows the person's MCP servers too, and
/// how it stands after it.
fn taken_away(exe: &Path) -> Result<Told, String> {
    let run = std::process::Command::new(exe).args(["skill", "remove"]).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
    if !run.status.success() {
        return Err(String::from_utf8_lossy(&run.stderr).trim().trim_start_matches("moonship: ").to_owned());
    }
    setup::tend()
}

/// Whether this Core looks by itself: not one that a test or a trial runs
/// in a folder of its own while HOME is the person's, whose agents are the
/// business of their own Moonship.
fn by_itself() -> bool {
    !in_the_persons_home() || is_the_persons()
}

/// Whether HOME is the person's own.
fn in_the_persons_home() -> bool {
    std::env::var_os("HOME").zip(sys::account_home()).is_none_or(|(home, account)| crate::runtime::same_place(Path::new(&home), &account))
}

/// Whether this Core is the one that serves the person's own Terminals.
pub(super) fn is_the_persons() -> bool {
    let runtime = crate::runtime::account_dir().is_some_and(|own| crate::runtime::same_place(&Runtime::locate().dir, &own));
    let state = restore::path().zip(restore::account_path()).is_some_and(|(path, own)| crate::runtime::same_place(&path, &own));
    in_the_persons_home() && runtime && state
}

impl Core {
    /// As it begins to serve: after an update of Moonship, however it came,
    /// is when what the one before put is brought up to date.
    pub(super) fn begin_set_up(&mut self) {
        let began = self.set_up.start(&self.exe).and_then(|ear| self.watch(ear, Source::SetUp));
        if let Err(reason) = began {
            eprintln!("moonship: the agents are not looked after: {reason}");
        }
        self.set_up.looks = by_itself();
        self.set_up.look();
    }

    /// What a start finds: a home of its own, which is there from its first
    /// one, as Codex takes no folder that is not, and what is kept there is
    /// its owner's alone; and in it what Moonship sets up, where the
    /// person's yes holds for it. The usual folder of the agent that `argv`
    /// names is not looked at for each start of one.
    pub(super) fn make_ready(&mut self, profile: Option<&crate::profiles::Start>, argv: &[String]) {
        let Some(start) = profile else {
            let word = argv.first().and_then(|first| first.rsplit(['/', ':']).next()).unwrap_or_default();
            crate::agents::SETS_UP.into_iter().filter(|agent| agent.name() == word).for_each(|agent| self.set_up.seen(agent));
            return;
        };
        if let Some(home) = start.home.as_deref().filter(|home| !home.exists()) {
            use std::os::unix::fs::DirBuilderExt;
            let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(home);
        }
        if self.set_up.looks
            && let Some(folder) = &start.keeps
            && let Some((agent, _)) = crate::profiles::named(&start.id)
            && setup::before_start(agent, &start.id, Some(folder))
        {
            self.set_up.look();
        }
    }

    /// Once a turn.
    pub(super) fn tend_set_up(&mut self) {
        // An install is over when it says so, or when its Terminal is gone.
        let goes = |id: &u32| self.terminals.get(id).is_some_and(|t| !t.ended && t.exit_status.is_none() && t.screen.title() != crate::app::welcome::catalogue::ENDED);
        let installing: BTreeSet<u32> = self.installs.keys().copied().filter(goes).collect();
        let over = !self.set_up.installing.is_subset(&installing);
        let set_up = &mut self.set_up;
        set_up.installing = installing;
        set_up.due |= over;
        if set_up.due && !set_up.looking {
            set_up.due = false;
            set_up.looking = set_up.looks && set_up.give(Job::Tend);
        }
    }

    /// What windows and commands ask and say of it: answered once it is
    /// done, but for `look`, which has it looked at anew.
    pub(super) fn set_up_asked(&mut self, client: RawFd, words: Vec<String>) -> Option<Reply> {
        if words == ["look"] {
            self.set_up.look();
            return Some(Reply::Text { text: "{}".into() });
        }
        self.set_up.asked += 1;
        let number = self.set_up.asked;
        if !self.set_up.give(Job::Asked(number, words)) {
            return Some(Reply::Failed { reason: "Moonship cannot set up the agents of this computer just now. Try again.".into() });
        }
        self.set_up.waiting.push((client, number));
        None
    }

    /// The thread is done with something.
    pub(super) fn set_up_done(&mut self) {
        let Some(work) = &mut self.set_up.work else { return };
        while matches!(work.ear.read(&mut [0; 64]), Ok(1..)) {}
        for Done(number, told) in work.done.try_iter().collect::<Vec<_>>() {
            if number.is_none() {
                self.set_up.looking = false;
            }
            if let Ok(told) = &told
                && self.set_up.looks
            {
                self.set_up.found = Some(told.agents.clone());
                self.set_up.unread.clear();
                self.projects.set_up_is(&told.list);
            }
            let answer = match told {
                Ok(told) => Reply::Text { text: told.answer },
                Err(reason) => {
                    if number.is_none() && self.set_up.unread != reason {
                        eprintln!("moonship: the agents of this computer: {reason}");
                        // What was found before still holds, as far as anybody
                        // knows.
                        if self.set_up.looks && self.set_up.found.is_none() {
                            self.projects.set_up_is(&setup::unknown(&reason));
                        }
                        self.set_up.unread.clone_from(&reason);
                    }
                    Reply::Failed { reason }
                }
            };
            let Some(at) = self.set_up.waiting.iter().position(|(_, of)| Some(*of) == number) else { continue };
            let (client, _) = self.set_up.waiting.remove(at);
            self.send(client, &answer);
            self.serve_inbox(client);
        }
    }

    /// This process goes on as the next version, which knows of nobody that
    /// waits.
    pub(super) fn leave_set_up(&mut self) {
        for (client, _) in std::mem::take(&mut self.set_up.waiting) {
            self.send(client, &Reply::Failed { reason: "Moonship was just updated on this computer. Try again.".into() });
        }
    }
}
