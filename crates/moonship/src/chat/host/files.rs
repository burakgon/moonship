//! The files of a conversation that goes on in its Terminal. They are kept
//! beside the Core (`chat::kept`), whether or not anybody reads the
//! conversation. Its reader finds there what each turn changed, by the times
//! the agent's own record gives them, and tells it in their items as a chat
//! does of its own, in every repository of its project. What goes back does
//! on a thread, one thing at a time.

use super::*;
use crate::chat::checkpoint::{Counts, Repo, TakingBack};
use crate::chat::kept::{self, All, Part, Record, Told};
use crate::chat::several::{Backs, each};
use crate::chat::turns::{self, AHEAD_MOST, Check, NO_GIT, Way, none, unread};
use crate::chat::went::Trees;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::SystemTime;

/// How long taking files back waits for those of the last turn, which may be
/// being kept as it is asked.
const LAST_MOST: Duration = Duration::from_secs(10);
const LAST: &str = "What the last turn changed is still being kept, so nothing was taken back. Try again in a moment.";

/// Told how the files of each repository go back, before any of them is
/// written: none is where it refuses.
pub(super) struct Kept(pub(super) Box<Tell>);
type Tell = dyn FnOnce(Vec<Trees>) -> Result<(), String> + Send;

/// What the turns from number `first` of `told` on changed in conversation
/// `session` goes back in the repositories of `ways`, once `check` holds,
/// for the request `key`.
pub(super) struct Over {
    pub(super) key: String,
    pub(super) session: String,
    pub(super) told: Told,
    pub(super) first: usize,
    pub(super) ways: Vec<Way>,
    pub(super) what: String,
    pub(super) check: Option<Check>,
    pub(super) kept: Kept,
}

enum Job {
    /// The files as they are in `folders`, before a message goes to
    /// conversation `session`.
    Ahead { session: String, folders: Vec<String> },
    Over(Over),
    /// A going back undone by these `ways`, for the request `key`: only what
    /// it changed, where it is still as that left it.
    Undo { key: String, session: String, ways: Vec<Way>, what: String, check: Option<Check> },
    /// Conversation `to` goes on as a copy of `from` with the turns of `stay`.
    GoesOn { from: String, to: String, stay: Told },
    /// What a turn of conversation `session` changed in all.
    Count { session: String, all: All },
}

/// What the thread did.
pub(super) enum Did {
    /// The files are kept ahead of a message; whether that took long.
    Ahead { slow: bool },
    Restored { key: String, result: Result<Backs, String> },
    GoesOn,
    Counted { all: All, changed: Option<Changed> },
}

/// What a turn changed in all: from which checkpoint, which has what commits
/// brought in meanwhile, and how much.
type Changed = (String, Counts);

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
    /// The repositories it was told in.
    parts: Vec<Part>,
    written: Option<(u64, SystemTime, u64)>,
    times: Option<u64>,
    /// What turns that rested in their middle changed in all: nothing yet of
    /// one that is being counted, or could not be.
    counted: HashMap<All, Option<Changed>>,
}

impl There {
    /// Of a conversation of `agent` whose files are in `folder`, which is in
    /// a repository or has some.
    pub(super) fn new(agent: &str, folder: &str) -> Option<There> {
        let folder = std::fs::canonicalize(folder).ok()?.into_os_string().into_string().ok()?;
        let (jobs, asked) = channel();
        let (tell, done) = channel();
        let files = Files { agent: agent.to_owned(), folder: folder.clone(), repos: HashMap::new() };
        std::thread::Builder::new().name("chat-checkpoints".into()).spawn(move || files.serve(&asked, &tell)).ok()?;
        Some(There { agent: agent.to_owned(), folder, jobs, done, owed: 0, going_on: 0, session: String::new(), record: Record::default(), parts: Vec::new(), written: None, times: None, counted: HashMap::new() })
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
        let folders = kept::parts(&self.folder).into_iter().map(|part| part.folder).collect();
        self.ask(Job::Ahead { session: session.to_owned(), folders });
    }

    pub(super) fn over(&mut self, over: Over) {
        self.ask(Job::Over(over));
    }

    pub(super) fn undo(&mut self, key: &str, session: &str, ways: Vec<Way>, what: &str, check: Option<Check>) {
        self.ask(Job::Undo { key: key.to_owned(), session: session.to_owned(), ways, what: what.to_owned(), check });
    }

    fn goes_on(&mut self, from: &str, to: &str, stay: Told) {
        self.ask(Job::GoesOn { from: from.to_owned(), to: to.to_owned(), stay });
        self.going_on += 1;
    }

    /// The last turn of `talk`, where it ended a moment ago and its files may
    /// still be on their way to be kept.
    pub(super) fn waits(&self, talk: &Talk) -> Option<String> {
        talk.ran_owed().then(|| kept::late(&talk.times_there(), &self.record, &self.parts)).flatten()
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
            // What cannot be read now is looked for again, and what was known
            // of it stays.
            let Ok(record) = kept::read(&self.agent, session) else { return };
            self.record = record;
        }
        (self.written, self.times) = (written, times);
        self.parts = kept::parts(&self.folder);
        let told = talk.times_there();
        let files = kept::files_of(&told, &self.record, &self.parts);
        let late = kept::late(&told, &self.record, &self.parts);
        let stood = crate::conversations::moved::stood(&self.agent, session);
        let then = |turn: &kept::Turn| stood.as_ref().filter(|(_, until)| turn.began < *until as f64).map(|(folder, _)| kept::Files::then(folder));
        talk.files_there(told.turns.iter().zip(files).map(|(turn, files)| (turn.id.clone(), then(turn).or_else(|| files.map(|files| self.counted(files))))).collect(), late.as_deref());
    }

    /// `files` with what its turn changed in all, once that is counted.
    fn counted(&mut self, mut files: kept::Files) -> kept::Files {
        for (n, all) in std::mem::take(&mut files.all) {
            match self.counted.get(&all) {
                Some(Some((from, counts))) => files.counted(n, &all, from, counts.clone()),
                Some(None) => {}
                None => {
                    self.counted.insert(all.clone(), None);
                    self.ask(Job::Count { session: self.session.clone(), all });
                }
            }
        }
        files
    }
}

/// The thread.
struct Files {
    agent: String,
    folder: String,
    /// Those found so far, by the folders whose files are kept.
    repos: HashMap<String, Repo>,
}

impl Files {
    fn serve(mut self, asked: &Receiver<Job>, tell: &Sender<Did>) {
        for job in asked {
            let did = match job {
                Job::Ahead { session, folders } => {
                    let began = Instant::now();
                    // Where they cannot be kept its message goes all the
                    // same: they are looked at as its turn begins, too.
                    let agent = self.agent.clone();
                    let repos = self.found(&folders).into_iter().zip(&folders).filter_map(|(repo, folder)| Some((folder.clone(), repo.ok()?)));
                    kept::keep_ahead(repos.collect(), &agent, &session);
                    Did::Ahead { slow: began.elapsed() > AHEAD_MOST }
                }
                Job::Over(over) => Did::Restored { key: over.key.clone(), result: self.over(over) },
                Job::Undo { key, session, ways, what, check } => Did::Restored { key, result: self.undo(&session, &ways, &what, check) },
                Job::GoesOn { from, to, stay } => {
                    if let (Ok(old), Ok(new)) = (self.name(&from), self.name(&to)) {
                        // In one that joined since, or could not be kept,
                        // there is nothing to go on with.
                        let folders: Vec<String> = kept::read(&self.agent, &from).unwrap_or_default().folders().into_iter().collect();
                        let goes_on = self.found(&folders).into_iter().flatten().filter(|repo| repo.share(&old, &new).is_ok()).count();
                        if goes_on > 0 {
                            let _ = kept::hand_on(&self.agent, &from, &to, &stay);
                        }
                    }
                    Did::GoesOn
                }
                Job::Count { session, all } => {
                    let changed = self.name(&session).ok().and_then(|name| {
                        let turn = self.found(std::slice::from_ref(&all.folder)).pop()?.ok()?.turn(&name, &all.before, all.head.as_deref(), &all.after, all.then.as_deref(), all.began).ok()?;
                        Some((turn.from, turn.counts))
                    });
                    Did::Counted { all, changed }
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

    /// The repositories of `folders`, in their order: where one is none, why
    /// it could not be read, if that is so.
    fn found(&mut self, folders: &[String]) -> Vec<Result<&mut Repo, Option<String>>> {
        let new: Vec<&String> = folders.iter().filter(|folder| !self.repos.contains_key(*folder)).collect();
        let mut not = HashMap::new();
        for (folder, found) in new.iter().zip(each(new.clone(), |folder| Repo::found(Path::new(folder)))) {
            match found {
                Ok(Some(repo)) => drop(self.repos.insert((*folder).clone(), repo)),
                Ok(None) => {}
                Err(why) => drop(not.insert(*folder, unread(why))),
            }
        }
        let mut repos: HashMap<&String, &mut Repo> = self.repos.iter_mut().collect();
        folders.iter().map(|folder| repos.remove(folder).ok_or_else(|| not.remove(folder))).collect()
    }

    /// The repositories whose files go the `ways`, each kept as its `parts`
    /// says; else why they cannot.
    fn all(&mut self, ways: &[Way], parts: &[Part]) -> Result<Vec<&mut Repo>, String> {
        let folders: Vec<String> = parts.iter().map(|part| part.folder.clone()).collect();
        let not = |way: &Way, why: Option<String>| match &way.place {
            None => none(None, why.as_deref()),
            Some(_) => turns::refused(way, why.unwrap_or_else(|| NO_GIT.to_owned())),
        };
        self.found(&folders).into_iter().zip(ways).map(|(repo, way)| repo.map_err(|why| not(way, why))).collect()
    }

    fn parts(&self, ways: &[Way]) -> Vec<Part> {
        ways.iter().map(|way| Part::of(&self.folder, way.place.clone())).collect()
    }

    fn undo(&mut self, session: &str, ways: &[Way], what: &str, check: Option<Check>) -> Result<Backs, String> {
        check.map_or(Ok(()), |check| (check.0)())?;
        let (name, parts) = (self.name(session)?, self.parts(ways));
        turns::go_all(&name, ways, self.all(ways, &parts)?, what)
    }

    fn over(&mut self, over: Over) -> Result<Backs, String> {
        let Over { session, told, first, ways, what, check, kept, .. } = over;
        let (name, parts) = (self.name(&session)?, self.parts(&ways));
        let until = Instant::now() + LAST_MOST;
        let record = loop {
            match kept::read(&self.agent, &session) {
                Ok(record) if kept::whole(&told, &record, &parts) => break record,
                read if Instant::now() > until => return Err(read.err().unwrap_or_else(|| LAST.to_owned())),
                _ => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        check.map_or(Ok(()), |check| (check.0)())?;
        let ready = |repo: &Repo, n: usize| repo.taking_back(&name, &kept::works(&told, &record, &parts[n], first)?, &what);
        let tells = |all: &[TakingBack]| {
            let trees = ways.iter().zip(all).map(|(way, one)| Trees { place: way.place.clone(), before: one.before.clone(), back: one.to.clone() }).collect();
            (kept.0)(trees).map_err(|why| format!("The way back could not be kept, so nothing was taken back ({why})."))
        };
        turns::in_all(&name, &ways, self.all(&ways, &parts)?, ready, tells, Repo::take_back)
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

    /// Conversation `to` is a copy of all of the one shown (0.52): what is kept
    /// of the files of its turns is kept for that too.
    pub(super) fn files_go_to(&mut self, to: &str) {
        let stay = self.talk.times_there();
        if let (Some(there), Some(from)) = (self.taking.there.as_mut(), self.talk.head.str("session")) {
            there.goes_on(from, to, stay);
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
