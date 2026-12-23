//! The files of a conversation that goes on in its Terminal. They are kept
//! beside the Core (`chat::kept`), whether or not anybody reads the
//! conversation. Its reader finds there what each turn changed, by the times
//! the agent's own record gives them, and tells it in their items as a chat
//! does of its own. What goes back does on a thread, one thing at a time.

use super::*;
use crate::chat::checkpoint::{Repo, Restored};
use crate::chat::kept::{self, All, Record, Told};
use crate::chat::turns::{AHEAD_MOST, Check, none, unread};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::SystemTime;

/// How long taking files back waits for those of the last turn, which may be
/// being kept as it is asked.
const LAST_MOST: Duration = Duration::from_secs(10);
const LAST: &str = "What the last turn changed is still being kept, so nothing was taken back. Try again in a moment.";

/// Told the files as they are and as they will be, two checkpoints, before
/// any of them is written: none is where it refuses.
pub(super) struct Kept(pub(super) Box<Tell>);
type Tell = dyn FnOnce(&str, &str) -> Result<(), String> + Send;

/// What the turns from number `first` of `told` on changed in conversation
/// `session` goes back, once `check` holds, for the request `key`.
pub(super) struct Over {
    pub(super) key: String,
    pub(super) session: String,
    pub(super) told: Told,
    pub(super) first: usize,
    pub(super) what: String,
    pub(super) check: Option<Check>,
    pub(super) kept: Kept,
}

enum Job {
    /// The files as they are, before a message goes to conversation `session`.
    Ahead { session: String },
    Over(Over),
    /// A going back from checkpoint `back` to `to` undone, for the request
    /// `key`: only what it changed, where it is still as that left it.
    Undo { key: String, session: String, back: String, to: String, what: String, check: Option<Check> },
    /// Conversation `to` goes on as a copy of `from` with the turns of `stay`.
    GoesOn { from: String, to: String, stay: Told },
    /// What a turn of conversation `session` changed in all.
    Count { session: String, all: All },
}

/// What the thread did.
pub(super) enum Did {
    /// The files are kept ahead of a message; whether that took long.
    Ahead { slow: bool },
    Restored { key: String, result: Result<Restored, String> },
    GoesOn,
    Counted { all: All, changed: Option<Changed> },
}

/// What a turn changed in all: from which checkpoint, which has what commits
/// brought in meanwhile, and how much.
type Changed = (String, (u64, u64, u64));

/// What the reader has of them.
#[derive(Debug)]
pub(super) struct There {
    agent: String,
    /// The folder, as the disk names it.
    folder: String,
    jobs: Sender<Job>,
    done: Receiver<Did>,
    /// Asked and not done yet.
    owed: usize,
    /// Of those, copies that are being given what is kept of the
    /// conversation they were taken from: nothing is told meanwhile.
    going_on: usize,
    /// The conversation told of last, what is kept of it and which writing
    /// of that it is, and how often the times of its turns had changed.
    session: String,
    record: Record,
    written: Option<(u64, SystemTime, u64)>,
    times: Option<u64>,
    /// What turns that rested in their middle changed in all: nothing yet of
    /// one that is being counted, or could not be.
    counted: HashMap<All, Option<Changed>>,
}

impl There {
    /// Of a conversation of `agent` whose files are in `folder`, which is in
    /// a repository.
    pub(super) fn new(agent: &str, folder: &str) -> Option<There> {
        let folder = std::fs::canonicalize(folder).ok()?.into_os_string().into_string().ok()?;
        let (jobs, asked) = channel();
        let (tell, done) = channel();
        let files = Files { agent: agent.to_owned(), folder: folder.clone(), repo: None };
        std::thread::Builder::new().name("chat-checkpoints".into()).spawn(move || files.serve(&asked, &tell)).ok()?;
        Some(There { agent: agent.to_owned(), folder, jobs, done, owed: 0, going_on: 0, session: String::new(), record: Record::default(), written: None, times: None, counted: HashMap::new() })
    }

    fn ask(&mut self, job: Job) {
        if self.jobs.send(job).is_ok() {
            self.owed += 1;
        }
    }

    pub(super) fn owed(&self) -> bool {
        self.owed > 0
    }

    pub(super) fn ahead(&mut self, session: &str) {
        self.ask(Job::Ahead { session: session.to_owned() });
    }

    pub(super) fn over(&mut self, over: Over) {
        self.ask(Job::Over(over));
    }

    pub(super) fn undo(&mut self, key: &str, session: &str, (back, to): (&str, &str), what: &str, check: Option<Check>) {
        self.ask(Job::Undo { key: key.to_owned(), session: session.to_owned(), back: back.to_owned(), to: to.to_owned(), what: what.to_owned(), check });
    }

    fn goes_on(&mut self, from: &str, to: &str, stay: Told) {
        self.ask(Job::GoesOn { from: from.to_owned(), to: to.to_owned(), stay });
        self.going_on += 1;
    }

    /// The last turn of `talk`, where it ended a moment ago and its files may
    /// still be on their way to be kept.
    pub(super) fn waits(&self, talk: &Talk) -> Option<String> {
        if !talk.ran_owed() {
            return None;
        }
        let told = talk.times_there();
        let last = told.turns.last().filter(|turn| turn.ended.is_some_and(|ended| ended + kept::LATE > crate::chat::js::now_ms()))?;
        (!kept::whole(&told, &self.record.stretches)).then(|| last.id.clone())
    }

    /// What was done since the last look.
    fn take(&mut self) -> Vec<Did> {
        let mut all = Vec::new();
        loop {
            match self.done.try_recv() {
                Ok(did) => {
                    self.owed = self.owed.saturating_sub(1);
                    self.going_on = self.going_on.saturating_sub(usize::from(matches!(did, Did::GoesOn)));
                    if let Did::Counted { all: turn, changed } = did {
                        self.counted.insert(turn, changed);
                        self.times = None;
                    } else {
                        all.push(did);
                    }
                }
                Err(TryRecvError::Empty) => return all,
                Err(TryRecvError::Disconnected) => {
                    (self.owed, self.going_on) = (0, 0);
                    return all;
                }
            }
        }
    }

    /// Tells the turns of `talk`, which shows conversation `session`, what is
    /// kept of their files, once that or the times they ran changed.
    fn tell(&mut self, talk: &mut Talk, session: &str) {
        if self.going_on > 0 {
            return;
        }
        if self.session != session {
            (self.session, self.record, self.written, self.times) = (session.to_owned(), Record::default(), None, None);
        }
        let written = kept::path(&self.agent, session).and_then(|path| std::fs::metadata(path).ok()).and_then(|meta| Some((std::os::unix::fs::MetadataExt::ino(&meta), meta.modified().ok()?, meta.len())));
        let times = Some(talk.times_changed());
        if written == self.written && times == self.times {
            return;
        }
        if written != self.written {
            self.record = kept::read(&self.agent, session);
        }
        (self.written, self.times) = (written, times);
        let told = talk.times_there();
        for (turn, files) in told.turns.iter().zip(kept::files_of(&told, &self.record.stretches, &self.folder)) {
            let files = files.map(|files| self.counted(files));
            talk.files_there(&turn.id, files);
        }
    }

    /// `files` with what its turn changed in all, once that is counted.
    fn counted(&mut self, mut files: kept::Files) -> kept::Files {
        let Some(all) = files.all.take() else { return files };
        match self.counted.get(&all) {
            Some(changed) => {
                if let Some((from, counts)) = changed {
                    if *from != all.before {
                        files.checkpoint.set("base", from.as_str());
                    }
                    files.counts = Some(*counts);
                }
            }
            None => {
                self.counted.insert(all.clone(), None);
                self.ask(Job::Count { session: self.session.clone(), all });
            }
        }
        files
    }
}

/// The thread.
struct Files {
    agent: String,
    folder: String,
    repo: Option<Repo>,
}

impl Files {
    fn serve(mut self, asked: &Receiver<Job>, tell: &Sender<Did>) {
        for job in asked {
            let did = match job {
                Job::Ahead { session } => {
                    let began = Instant::now();
                    // Where they cannot be kept its message goes all the
                    // same: they are looked at as its turn begins, too.
                    let (agent, folder) = (self.agent.clone(), self.folder.clone());
                    if let Ok(repo) = self.repo() {
                        let _ = kept::keep_ahead(repo, &agent, &session, &folder);
                    }
                    Did::Ahead { slow: began.elapsed() > AHEAD_MOST }
                }
                Job::Over(over) => Did::Restored { key: over.key.clone(), result: self.over(over) },
                Job::Undo { key, session, back, to, what, check } => {
                    let name = self.name(&session);
                    let result = check.map_or(Ok(()), |check| (check.0)()).and_then(|()| self.repo()?.undo(&name?, &back, &to, &what));
                    Did::Restored { key, result }
                }
                Job::GoesOn { from, to, stay } => {
                    let names = self.name(&from).and_then(|from| Ok((from, self.name(&to)?)));
                    if let Ok((old, new)) = names
                        && self.repo().is_ok_and(|repo| repo.share(&old, &new).is_ok())
                    {
                        let _ = kept::hand_on(&self.agent, &from, &to, &stay);
                    }
                    Did::GoesOn
                }
                Job::Count { session, all } => {
                    let turn = self.name(&session).and_then(|name| self.repo()?.turn(&name, &all.before, all.head.as_deref(), &all.after, all.then.as_deref(), all.began));
                    Did::Counted { all, changed: turn.ok().map(|turn| (turn.from, (turn.files, turn.add, turn.del))) }
                }
            };
            if tell.send(did).is_err() {
                return;
            }
        }
    }

    fn name(&self, session: &str) -> Result<String, String> {
        kept::name(&self.agent, session).ok_or_else(|| "This conversation keeps no checkpoints.".to_owned())
    }

    fn repo(&mut self) -> Result<&Repo, String> {
        if self.repo.is_none() {
            self.repo = Repo::found(std::path::Path::new(&self.folder)).map_err(|why| none(None, Some(&unread(why))))?;
        }
        self.repo.as_ref().ok_or_else(|| none(None, None))
    }

    fn over(&mut self, over: Over) -> Result<Restored, String> {
        let name = self.name(&over.session)?;
        let until = Instant::now() + LAST_MOST;
        let stretches = loop {
            let stretches = kept::read(&self.agent, &over.session).stretches;
            if kept::whole(&over.told, &stretches) {
                break stretches;
            }
            if Instant::now() > until {
                return Err(LAST.to_owned());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        over.check.map_or(Ok(()), |check| (check.0)())?;
        let works = kept::works(&over.told, &stretches, &self.folder, over.first)?;
        self.repo()?.back_over(&name, &works, &over.what, over.kept.0)
    }
}

impl Host {
    /// What was done with the files of the conversation in the Terminal, and
    /// what is kept of its turns' by now.
    pub(super) fn files_there(&mut self) {
        let Some(there) = self.taking.there.as_mut() else { return };
        for did in there.take() {
            match did {
                Did::Ahead { slow } => self.kept_ahead(slow),
                Did::Restored { key, result } => self.restored(&key, result),
                Did::GoesOn | Did::Counted { .. } => {}
            }
        }
        // Asked for another one, its record is the old one's still.
        if self.opens.busy() {
            return;
        }
        if let (Some(there), Some(session)) = (self.taking.there.as_mut(), self.talk.head.str("session").map(str::to_owned)) {
            there.tell(&mut self.talk, &session);
        }
    }

    /// The conversation shown now is a copy of `from`, gone back in: what is
    /// kept of the files of the turns it has is kept for it too.
    pub(super) fn files_go_on(&mut self, from: &str) {
        let Some(to) = self.talk.head.str("session").filter(|to| *to != from).map(str::to_owned) else { return };
        let stay = self.talk.times_there();
        if let Some(there) = self.taking.there.as_mut() {
            there.goes_on(from, &to, stay);
        }
    }
}
