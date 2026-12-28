//! The checkpoints of a conversation's turns, taken on a thread of their
//! own so that the program of the chat never waits for Git: one as a turn
//! begins, one as it ends, and what the turn changed between them, in each
//! repository of the project. Taking files back runs there too, one thing at
//! a time, in order: in every repository it is asked for, or in none.

use super::checkpoint::{Counts, Going, Repo, Restored, TOO_MANY, Taken, TakingBack, Work};
use super::js::{J, now_ms};
use super::ran::Look;
use super::several::{self, Backs, Place, each};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

/// How long a message waits for the files to be kept before it goes
/// anyway; one that waited longer may find the agent's first changes in the
/// checkpoint of before its turn.
pub const AHEAD_MOST: std::time::Duration = std::time::Duration::from_secs(5);
/// How long the files kept ahead of a message count for the turn it begins.
const AHEAD_KEPT: std::time::Duration = std::time::Duration::from_secs(60);
/// Why a turn whose files were not kept before its message went, or that
/// began with no message from here, has no checkpoint of before it where
/// none taken before it tells what they were: one made while the agent
/// works may hold its first changes, which taking the turn back could then
/// not undo.
pub const NOT_YET: &str = "its files were not yet kept when it began.";
/// Why such a turn has none where its files changed since the last
/// checkpoint taken before it began.
pub const CHANGED: &str = "its files were not kept when it began, and some had changed since they last were.";
/// Why a turn begun and ended in the agent's own program in the Terminal
/// has none: the chat reads it once it is back, when the files are as the
/// turn left them.
pub const TYPED: &str = "it was typed in the Terminal, where its files are not kept as a turn begins.";
/// Why a turn has none where Git took too long to list the repository's
/// settings, which the next turn asks again.
const SLOW: &str = "Git took longer than 8 seconds to list this repository’s settings, so Moonship ran no Git there as the turn began. The next turn tries again.";

/// Why one of several repositories has none where its folder is still there.
pub const NO_GIT: &str = "Git finds no repository there.";
/// Why one has none where the Core did not say whether another agent worked in
/// it at the same time.
const NOBODY_SAYS: &str = "Moonship could not tell whether another agent worked in this folder at the same time.";

/// Why no checkpoint was made where `why` is what the repository's settings
/// could not be read for.
pub fn unread(why: String) -> String {
    if why == crate::review::ship::programs::SLOW { SLOW.to_owned() } else { why }
}

/// How the files of a turn were kept as it began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Before its message went: the agent changed nothing yet.
    Kept,
    /// Not before it began: its message went after waiting long enough for
    /// them, or it began with no message from here (typed in the agent's
    /// Terminal). Kept then all the same, they are the files before it only
    /// where nothing changed since the last checkpoint taken before it.
    Late,
    /// Not at all: the folder rests from checkpoints too slow to wait for.
    Resting,
}

/// A checkpoint taken before a turn began: its tree, when its taking began
/// and when it was done.
struct Quiet {
    tree: String,
    began: SystemTime,
    done: SystemTime,
}

/// What must hold before files are written, asked on the thread, as it
/// may wait: why they are not, if they are not to be.
pub struct Check(pub Box<dyn FnOnce() -> Result<(), String> + Send>);

impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Check")
    }
}

/// A going back of the files of one repository, or its undo.
#[derive(Debug, Clone)]
pub struct Way {
    /// Which it is, where the project has several.
    pub place: Option<Place>,
    /// The checkpoint its files go to.
    pub to: String,
    /// Of an undo: the one the going back took them to. Only what differs
    /// between the two goes, each file where it is still as that left it.
    pub from: Option<String>,
    /// Of a repository beside the conversation's own what each of the turns
    /// that go did there: that alone goes back, file by file.
    pub works: Vec<Work>,
}

/// Tells in which of these folders another agent than the conversation's own
/// worked between two times, in milliseconds since 1970; an error where that
/// is not known.
type Others = Box<dyn Fn(f64, f64, &[String]) -> Result<Vec<bool>, ()> + Send>;

/// The Core of this computer is asked, as the agent in this program's
/// Terminal.
fn others() -> Others {
    #[cfg(test)]
    {
        let told = tests::OTHERS.with(Arc::clone);
        Box::new(move |_, _, folders| told.lock().unwrap().as_ref().map(|there| folders.iter().map(|folder| there.contains(folder)).collect()).ok_or(()))
    }
    #[cfg(not(test))]
    {
        let own = std::env::var("MOONSHIP_TERMINAL").ok().and_then(|id| id.parse().ok()).unwrap_or(0);
        Box::new(move |since, until, folders| super::kept::beside::others_worked(own, since, until, folders))
    }
}

/// What the thread is asked.
#[derive(Debug)]
enum Job {
    /// The files as they are before a message goes that begins a turn.
    Ahead,
    /// The files as they are while no turn is known to run, for telling
    /// later whether they changed before a turn whose files were kept late.
    Quiet,
    /// Turn `turn` began, its files kept as `start` says; `seen`: when.
    Began { turn: String, start: Start, seen: SystemTime },
    Ended { turn: String, checkpoint: J, began: f64 },
    /// Files go each of the `ways`, for the request `key`.
    Back { key: String, ways: Vec<Way>, what: String, check: Option<Check> },
}

/// What the thread did.
#[derive(Debug)]
pub enum Done {
    /// A turn's checkpoint, as its item tells it, and what the turn changed
    /// once it ended, in the first repository: files, lines added and
    /// removed; `unkept`: the repositories in which its new files were too
    /// many or too large to keep, and the turn before's were not; `look`:
    /// what the files after it say of when they changed.
    Turn { turn: String, checkpoint: J, counts: Option<Counts>, unkept: Vec<Option<Place>>, look: Option<Look> },
    /// The checkpoint of turn `turn`'s beginning, or of its `end`, could
    /// not be made in the repository `place`, or in any, for `why`.
    Unrecorded { turn: String, place: Option<Place>, why: String, end: bool },
    Restored { key: String, result: Result<Backs, String> },
    /// The files are kept ahead of a turn; whether that took long.
    Ahead { slow: bool },
    /// Nothing to tell: no Git here, or Git could not keep the files.
    Nothing,
}

/// Why no checkpoints are kept in repositories that are in Git, as the
/// thread found out since it was asked last; and whether none are kept in any.
#[derive(Debug, Default)]
struct Off {
    found: Vec<(Option<Place>, String)>,
    all: bool,
}

#[derive(Debug)]
pub struct Turns {
    jobs: Sender<Job>,
    done: Receiver<Vec<Done>>,
    /// Asked and not done yet.
    owed: usize,
    off: Arc<Mutex<Off>>,
}

impl Turns {
    /// The checkpoints of conversation `conversation`, whose files are in
    /// `folder` and in the other repositories of its project. A folder
    /// outside Git that has none has no checkpoints: nothing is ever done.
    pub fn new(conversation: &str, folder: &str) -> Turns {
        let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute());
        Turns::at(conversation, folder, home)
    }

    /// As `new`, with `home` as the home folder: a repository whose work
    /// tree is it, or the whole disk, has no checkpoints (`off` says why).
    pub fn at(conversation: &str, folder: &str, home: Option<PathBuf>) -> Turns {
        let (jobs, asked) = channel::<Job>();
        let (tell, done) = channel();
        let off = Arc::<Mutex<Off>>::default();
        let (conversation, folder, found) = (conversation.to_owned(), PathBuf::from(folder), off.clone());
        let (places, others) = (several::reader(&folder), others());
        let spawned = std::thread::Builder::new().name("chat-checkpoints".into()).spawn(move || {
            // What a program of before that ended part way left.
            super::checkpoint::sweep_scratch();
            let mut keeper = Keeper {
                all: vec![One::of(folder)],
                over: vec![(None, 0)],
                turns: HashMap::new(),
                refused: super::checkpoint::scratch_refused(),
                conversation,
                home,
                places: Box::new(places),
                others,
                ahead: 0.0,
                off: found,
            };
            keeper.find();
            keeper.look_over();
            for job in asked {
                keeper.find();
                let mut done = keeper.does(job);
                keeper.tell_off();
                if done.is_empty() {
                    done.push(Done::Nothing);
                }
                if tell.send(done).is_err() {
                    return;
                }
            }
        });
        // No checkpoint is made without its thread: said, as for a folder
        // that keeps none.
        if let Err(e) = spawned {
            let why = format!("Moonship could not start keeping its files ({e}).");
            *off.lock().unwrap_or_else(|held| held.into_inner()) = Off { found: vec![(None, why)], all: true };
        }
        Turns { jobs, done, owed: 0, off }
    }

    /// Why this conversation keeps no checkpoints though a repository is in
    /// Git: each reason once, with the repository where there are several.
    pub fn off(&mut self) -> Vec<(Option<Place>, String)> {
        std::mem::take(&mut self.off.lock().unwrap_or_else(|held| held.into_inner()).found)
    }

    /// Whether it is known that it keeps none at all, though it is in Git.
    pub fn none(&self) -> bool {
        self.off.lock().unwrap_or_else(|held| held.into_inner()).all
    }

    /// Keeps the files as they are, for the turn a message about to go
    /// begins: told as `Done::Ahead`.
    pub fn ahead(&mut self) {
        self.ask(Job::Ahead);
    }

    /// The files kept as they are, while no turn is known to run: told as
    /// `Done::Nothing`.
    pub fn quiet(&mut self) {
        self.ask(Job::Quiet);
    }

    /// Turn `turn` began, its files kept as `start` says.
    pub fn began(&mut self, turn: &str, start: Start) {
        self.ask(Job::Began { turn: turn.to_owned(), start, seen: SystemTime::now() });
    }

    /// The files kept ahead of a message, and turn `turn` begun by it once
    /// they were: as a message that waited for them.
    #[cfg(test)]
    pub fn began_as_kept(&mut self, turn: &str) {
        self.ahead();
        self.began(turn, Start::Kept);
    }

    pub fn ended(&mut self, turn: &str, checkpoint: J, began: f64) {
        self.ask(Job::Ended { turn: turn.to_owned(), checkpoint, began });
    }

    /// Takes the files each of the `ways`, once `check` holds: all of them,
    /// or none and says why; told as `Done::Restored` with `key`.
    pub fn back(&mut self, key: &str, ways: Vec<Way>, what: &str, check: Option<Check>) {
        self.ask(Job::Back { key: key.to_owned(), ways, what: what.to_owned(), check });
    }

    /// Takes the files of a project's one repository back to tree `to`.
    #[cfg(test)]
    pub fn restore(&mut self, key: &str, to: &str, what: &str, check: Option<Check>) {
        self.back(key, vec![Way { place: None, to: to.to_owned(), from: None, works: Vec::new() }], what, check);
    }

    fn ask(&mut self, job: Job) {
        if self.jobs.send(job).is_ok() {
            self.owed += 1;
        }
    }

    /// Whether something was asked that is not done yet: the program looks
    /// again soon.
    pub fn owed(&self) -> bool {
        self.owed > 0
    }

    /// What was done since the last look.
    pub fn take(&mut self) -> Vec<Done> {
        let mut all = Vec::new();
        loop {
            match self.done.try_recv() {
                Ok(done) => {
                    self.owed = self.owed.saturating_sub(1);
                    all.extend(done);
                }
                Err(TryRecvError::Empty) => break,
                // The thread is gone, or there is no Git here: nothing more
                // comes.
                Err(TryRecvError::Disconnected) => {
                    self.owed = 0;
                    break;
                }
            }
        }
        all
    }
}

/// A repository whose files the thread keeps.
struct One {
    /// Where Git is asked about it: of the conversation's own its folder,
    /// so that only the files in that are kept; of another its top.
    folder: PathBuf,
    /// None until it was looked for, where there is none, and where no
    /// checkpoints are kept.
    repo: Option<Repo>,
    looked: bool,
    /// Its top as the disk names it, once found, checkpoints or not.
    top: Option<PathBuf>,
    /// Why its settings could not be read: they are asked again at every
    /// job, and the checkpoints begin as soon as they can be.
    unread: Option<String>,
    /// Why no checkpoints are kept of it; and whether that was told.
    off: Option<String>,
    told_off: bool,
    ahead: Option<(Taken, Instant)>,
    /// Why the files could not be kept ahead of the last message.
    ahead_failed: Option<String>,
    /// The last turn's new files were too many or too large to keep.
    unkept: bool,
    /// The last checkpoint done before a turn began, as far as is known:
    /// kept at the program's start, at each turn's end and after files were
    /// taken back.
    quiet: Option<Quiet>,
}

/// What a turn's end was in a repository.
struct End {
    /// As its item tells it.
    told: J,
    counts: Option<Counts>,
    unkept: bool,
    look: Look,
}

impl One {
    fn of(folder: PathBuf) -> One {
        One { folder, repo: None, looked: false, top: None, unread: None, off: None, told_off: false, ahead: None, ahead_failed: None, unkept: false, quiet: None }
    }

    /// Looks for the repository. `refused`: Moonship has no folder for
    /// temporary files, so there is no checkpoint at all.
    fn find(&mut self, home: Option<&Path>, refused: Option<&str>) {
        self.looked = true;
        if let Some(why) = refused {
            let git = self.folder.ancestors().any(|f| f.join(".git").symlink_metadata().is_ok());
            self.off = git.then(|| why.to_owned());
            return;
        }
        (self.repo, self.unread) = match Repo::found(&self.folder) {
            Ok(repo) => (repo, None),
            Err(why) => (None, Some(unread(why))),
        };
        self.top = self.repo.as_ref().map(|repo| real(&repo.top));
        if let Some(Err(why)) = self.repo.as_ref().map(|repo| repo.keeps(home)) {
            (self.repo, self.off) = (None, Some(why));
        }
    }

    /// A checkpoint of its files as they are. One too large to list at
    /// every message is tried no more (`off`).
    fn take(&mut self, conversation: &str, what: &str) -> Result<Taken, String> {
        let taken = self.repo.as_ref().ok_or(NOT_YET)?.take(conversation, what);
        if taken.as_ref().is_err_and(|why| why == TOO_MANY) {
            (self.repo, self.off) = (None, Some(TOO_MANY.to_owned()));
        }
        taken
    }

    fn quietly(&mut self, conversation: &str, what: &str) {
        let began = SystemTime::now();
        if self.repo.is_some() {
            self.quiet = self.take(conversation, what).ok().map(|taken| Quiet { tree: taken.tree, began, done: SystemTime::now() });
        }
    }

    fn keep_ahead(&mut self, conversation: &str) {
        let start = Instant::now();
        (self.ahead, self.ahead_failed) = match self.repo.is_some().then(|| self.take(conversation, "before a message")) {
            Some(Ok(taken)) => (Some((taken, start)), None),
            Some(Err(why)) => (None, Some(why)),
            None => (None, None),
        };
    }

    /// The files as they were before turn `turn`, or why that is not known;
    /// none where none are kept of it.
    fn began(&mut self, conversation: &str, turn: &str, start: Start, seen: SystemTime) -> Option<Result<Taken, String>> {
        if self.repo.is_none() {
            return self.unread.clone().map(Err);
        }
        let kept = self.ahead.take().filter(|(_, at)| at.elapsed() < AHEAD_KEPT).map(|(taken, _)| taken);
        let failed = self.ahead_failed.take();
        let taken = match (start, kept) {
            (Start::Kept, Some(taken)) => return Some(Ok(taken)),
            (Start::Kept, None) => return Some(Err(failed.unwrap_or_else(|| NOT_YET.to_owned()))),
            (Start::Resting, _) => return Some(Err(NOT_YET.to_owned())),
            (Start::Late, Some(taken)) => taken,
            (Start::Late, None) => match self.take(conversation, &format!("turn {turn} began")) {
                Ok(taken) => taken,
                Err(_) if self.off.is_some() => return None,
                Err(why) => return Some(Err(why)),
            },
        };
        // Kept late, or now: the agent may have changed files already. They
        // are the files before the turn only where they are the tree of the
        // last checkpoint done before it was seen to begin and no file of
        // them changed in any way since that one began: then nothing did
        // meanwhile, by the agent or anyone.
        let since = |at: SystemTime| at.duration_since(std::time::UNIX_EPOCH).map_or((0, 0), |d| (d.as_secs() as i64, i64::from(d.subsec_nanos())));
        Some(match &self.quiet {
            // None was done before it began (one turn right after another).
            Some(q) if q.done > seen => Err(NOT_YET.to_owned()),
            Some(q) if q.tree == taken.tree && taken.latest < since(q.began) => Ok(taken),
            Some(_) => Err(CHANGED.to_owned()),
            None => Err(NOT_YET.to_owned()),
        })
    }

    /// The files as turn `turn` left them, which began `at` (s) with them as
    /// `told` says; or why they could not be kept; none where none are.
    fn ended(&mut self, conversation: &str, turn: &str, told: &J, at: u64) -> Option<Result<End, String>> {
        self.repo.as_ref()?;
        let taking = SystemTime::now();
        let after = match self.take(conversation, &format!("turn {turn} ended")) {
            Ok(after) => after,
            Err(_) if self.off.is_some() => return None,
            Err(why) => return Some(Err(why)),
        };
        self.quiet = Some(Quiet { tree: after.tree.clone(), began: taking, done: SystemTime::now() });
        let mut end = self::told(&after, "after", "then");
        if after.new_left {
            end.set("unkept", true);
        }
        let unkept = after.new_left && !std::mem::replace(&mut self.unkept, after.new_left);
        let repo = self.repo.as_ref()?;
        let mut counts = None;
        if let Some(tree) = told.str("before")
            && let Ok(changed) = repo.turn(conversation, tree, told.str("head"), &after.tree, after.head.as_deref(), at)
        {
            if changed.from != tree {
                end.set("base", changed.from.as_str());
            }
            if let Some(file) = &changed.file {
                end.set("file", file.as_str());
            }
            counts = Some(changed.counts);
        }
        Some(Ok(End { told: end, counts, unkept, look: repo.look(&after, None) }))
    }
}

/// A repository of a turn: where it is among all, and what was told of it.
struct Of {
    place: Option<Place>,
    one: usize,
    told: J,
}

/// What the thread has.
struct Keeper {
    conversation: String,
    home: Option<PathBuf>,
    /// Why no checkpoint can be made of anything.
    refused: Option<String>,
    /// The repositories the project has now.
    places: Box<dyn Fn() -> Vec<Place> + Send>,
    /// Every one it had: first that of the conversation's folder.
    all: Vec<One>,
    /// Those it had when it was last asked, each by where it is among all.
    over: Vec<(Option<Place>, usize)>,
    /// Who else works in them.
    others: Others,
    /// When the files kept ahead of the last message were looked at, in
    /// milliseconds since 1970.
    ahead: f64,
    /// The turns that run.
    turns: HashMap<String, Runs>,
    off: Arc<Mutex<Off>>,
}

/// A turn that runs.
struct Runs {
    /// When it began (s).
    at: u64,
    /// Since when files may have changed that are not as they were before it,
    /// in milliseconds since 1970.
    since: f64,
    /// Its repositories, which stay the same through it.
    of: Vec<Of>,
}

impl Keeper {
    /// Looks for the repositories that were not found yet.
    fn find(&mut self) {
        let (home, refused) = (self.home.as_deref(), self.refused.as_deref());
        each(self.all.iter_mut().filter(|one| !one.looked || one.unread.is_some()).collect(), |one| one.find(home, refused));
    }

    /// Asks which repositories the project has now.
    fn look_over(&mut self) {
        let mut over: Vec<(Option<Place>, usize)> = Vec::new();
        for place in (self.places)() {
            let at = self.at(&place);
            if over.iter().all(|(_, known)| *known != at) {
                over.push((Some(place), at));
            }
        }
        if over.is_empty() {
            over.push((None, 0));
        }
        self.over = over;
        self.find();
    }

    /// Where the repository `place` is among all: the first is that of the
    /// conversation's folder, which may be a folder in it.
    fn at(&mut self, place: &Place) -> usize {
        let own = &self.all[0];
        // Not known yet, it is taken for the one its folder lies in.
        let is_own = match &own.top {
            Some(top) => *top == real(&place.folder),
            None => own.unread.is_some() && own.folder.starts_with(&place.folder),
        };
        if is_own {
            return 0;
        }
        self.all.iter().position(|one| one.folder == place.folder).unwrap_or_else(|| {
            self.all.push(One::of(place.folder.clone()));
            self.all.len() - 1
        })
    }

    fn does(&mut self, job: Job) -> Vec<Done> {
        match job {
            Job::Quiet => {
                self.look_over();
                let (of, conversation) = (self.over.iter().map(|(_, one)| *one).collect::<Vec<_>>(), &self.conversation);
                each(pick(&mut self.all, &of), |one| one.quietly(conversation, "while no turn ran"));
                Vec::new()
            }
            Job::Ahead => {
                let start = Instant::now();
                self.ahead = now_ms();
                self.look_over();
                let (of, conversation) = (self.over.iter().map(|(_, one)| *one).collect::<Vec<_>>(), &self.conversation);
                each(pick(&mut self.all, &of), |one| one.keep_ahead(conversation));
                vec![Done::Ahead { slow: start.elapsed() > AHEAD_MOST }]
            }
            Job::Began { turn, start, seen } => self.began(turn, start, seen),
            Job::Ended { turn, checkpoint, began } => self.ended(turn, &checkpoint, began),
            Job::Back { key, ways, what, check } => vec![Done::Restored { key, result: self.back(ways, &what, check) }],
        }
    }

    fn began(&mut self, turn: String, start: Start, seen: SystemTime) -> Vec<Done> {
        // Kept ahead of its message: in those there were then.
        if start != Start::Kept {
            self.look_over();
        }
        let (over, conversation) = (self.over.clone(), &self.conversation);
        let came = each(pick(&mut self.all, &over.iter().map(|(_, one)| *one).collect::<Vec<_>>()), |one| one.began(conversation, &turn, start, seen));
        let at = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let since = if start == Start::Kept { self.ahead } else { seen.duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0) };
        let mut failed = Vec::new();
        let mut of: Vec<Of> = Vec::new();
        for ((place, one), came) in over.into_iter().zip(came) {
            let mut told = place.as_ref().map_or_else(J::obj, Place::json);
            match came {
                Some(Ok(taken)) => merge(&mut told, &self::told(&taken, "before", "head")),
                Some(Err(why)) => failed.push((of.len(), why)),
                None => {}
            }
            of.push(Of { place, one, told });
        }
        self.say_why(&mut of, &failed);
        let mut done = Vec::new();
        if of.iter().any(|of| of.place.is_some() || of.told.get("before").is_some()) {
            done.push(Done::Turn { turn: turn.clone(), checkpoint: whole(&of), counts: None, unkept: Vec::new(), look: None });
        }
        done.extend(unrecorded(&turn, &of, failed, false));
        self.turns.insert(turn, Runs { at, since, of });
        done
    }

    fn ended(&mut self, turn: String, checkpoint: &J, began: f64) -> Vec<Done> {
        // Its beginning, as kept here or as its item says.
        let known = self.turns.remove(&turn);
        let Runs { at, since, mut of } = known.unwrap_or_else(|| Runs { at: (began / 1000.0) as u64, since: began - AHEAD_MOST.as_millis() as f64, of: self.told_of(checkpoint) });
        let conversation = &self.conversation;
        let work: Vec<(&mut One, &J)> = pick(&mut self.all, &of.iter().map(|of| of.one).collect::<Vec<_>>()).into_iter().zip(of.iter().map(|of| &of.told)).collect();
        let came = each(work, |(one, told)| one.ended(conversation, &turn, told, at));
        let shared = self.shared(&of, &came, since);
        let (mut failed, mut unkept, mut looks, mut counts, mut new) = (Vec::new(), Vec::new(), Vec::new(), None, None);
        for (n, came) in came.into_iter().enumerate() {
            match came {
                Some(Ok(mut end)) => {
                    if let Some(why) = &shared[n] {
                        // None of it is told as this turn's, nor goes back
                        // with it.
                        of[n].told.remove("before");
                        of[n].told.remove("head");
                        end.told.remove("base");
                        end.told.remove("file");
                        end.told.set("why", why.as_str());
                        end.counts = None;
                    }
                    merge(&mut of[n].told, &end.told);
                    if let Some(counts) = end.counts.as_ref().filter(|_| n > 0) {
                        counts.tell(&mut of[n].told);
                    }
                    if end.unkept {
                        unkept.push(of[n].place.clone());
                    }
                    if n == 0 {
                        (counts, new) = (end.counts, Some(end.told));
                    }
                    looks.push(end.look);
                }
                Some(Err(why)) => failed.push((n, why)),
                None => {}
            }
        }
        self.say_why(&mut of, &failed);
        // All of them after it: one that could not be looked at may have
        // changed at any time.
        let look = looks.iter().map(|look| look.latest).reduce(f64::max).map(|latest| Look { latest, whole: looks.len() == of.len() && looks.iter().all(|look| look.whole) });
        let checkpoint = if of.iter().any(|of| of.place.is_some()) { Some(whole(&of)) } else { new.map(|told| self.on_branch(told)) };
        let mut done: Vec<Done> = checkpoint.map(|checkpoint| Done::Turn { turn: turn.clone(), checkpoint, counts, unkept, look }).into_iter().collect();
        done.extend(unrecorded(&turn, &of, failed, true));
        done
    }

    /// With the branch the project's folder is on as the turn ends (0.53):
    /// the window says it where another one is checked out later.
    fn on_branch(&self, told: J) -> J {
        match self.all.first().and_then(|one| crate::chat::holds::branch(&one.folder.to_string_lossy())) {
            Some(branch) => told.with("branch", branch),
            None => told,
        }
    }

    /// Why files of a turn cannot be told from another agent's, for each of
    /// its repositories: they changed since `since`, and it worked there in
    /// that time too, or may have. In the conversation's own all that changed
    /// while a turn ran is the turn's, as in a project with one repository.
    fn shared(&self, of: &[Of], came: &[Option<Result<End, String>>], since: f64) -> Vec<Option<String>> {
        let until = now_ms();
        let changed = |n: &usize| {
            let after = came[*n].as_ref().and_then(|came| came.as_ref().ok()?.told.str("after"));
            of[*n].one != 0 && of[*n].told.str("before").zip(after).is_some_and(|(before, after)| before != after)
        };
        let mut why = vec![None; of.len()];
        let changed: Vec<usize> = (0..of.len()).filter(changed).collect();
        if changed.is_empty() {
            return why;
        }
        let folders: Vec<String> = changed.iter().map(|&n| real(&self.all[of[n].one].folder).display().to_string()).collect();
        let others = (self.others)(since, until, &folders);
        for (at, n) in changed.into_iter().enumerate() {
            let says = match &others {
                Ok(others) => others.get(at).copied().unwrap_or_default().then_some(super::kept::OTHERS),
                Err(()) => Some(NOBODY_SAYS),
            };
            why[n] = says.map(|says| if of[n].place.is_some() { several::of_it(says) } else { says.to_owned() });
        }
        why
    }

    /// The repositories of a turn that began before this program did, as its
    /// item tells them; where it tells none, those there are now.
    fn told_of(&mut self, checkpoint: &J) -> Vec<Of> {
        let Some(first) = Place::of(checkpoint) else {
            if checkpoint.get("before").is_some() {
                return vec![Of { place: None, one: 0, told: checkpoint.clone() }];
            }
            self.look_over();
            return self.over.iter().map(|(place, one)| Of { place: place.clone(), one: *one, told: place.as_ref().map_or_else(J::obj, Place::json) }).collect();
        };
        let mut own = checkpoint.clone();
        own.remove("others");
        let others = checkpoint.arr("others").iter().filter_map(|told| Some((Place::of(told)?, told.clone())));
        let mut of: Vec<Of> = Vec::new();
        for (place, told) in std::iter::once((first, own)).chain(others) {
            let one = self.at(&place);
            if of.iter().all(|of| of.one != one) {
                of.push(Of { place: Some(place), one, told });
            }
        }
        self.find();
        of
    }

    /// Says in what is told of a repository beside others why a checkpoint of
    /// it is not there.
    fn say_why(&self, of: &mut [Of], failed: &[(usize, String)]) {
        for (n, of) in of.iter_mut().enumerate() {
            if of.place.is_none() {
                continue;
            }
            let one = &self.all[of.one];
            let failed = failed.iter().find(|(at, _)| *at == n).map(|(_, why)| why.as_str());
            if let Some(why) = failed.or(one.off.as_deref()).or(one.repo.is_none().then_some(NO_GIT)) {
                of.told.set("why", several::of_it(&sentence(why)));
            }
        }
    }

    /// Takes the files each of the `ways`, in every repository or in none:
    /// all that can fail as a whole is done before the first file changes.
    fn back(&mut self, ways: Vec<Way>, what: &str, check: Option<Check>) -> Result<Backs, String> {
        // Each once: two would not be all or none.
        let mut at: Vec<usize> = Vec::new();
        let ways: Vec<Way> = ways
            .into_iter()
            .filter(|way| {
                let one = way.place.as_ref().map_or(0, |place| self.at(place));
                let new = !at.contains(&one);
                at.extend(new.then_some(one));
                new
            })
            .collect();
        self.find();
        for (way, &at) in ways.iter().zip(&at) {
            let one = &self.all[at];
            if one.repo.is_none() {
                let why = one.off.as_ref().or(one.unread.as_ref());
                return Err(refused(way, match way.place {
                    None => none(one.off.as_ref(), one.unread.as_deref()),
                    Some(_) => why.cloned().unwrap_or_else(|| NO_GIT.to_owned()),
                }));
            }
        }
        check.map_or(Ok(()), |check| (check.0)())?;
        let conversation = &self.conversation;
        let repos: Vec<&mut Repo> = pick(&mut self.all, &at).into_iter().filter_map(|one| one.repo.as_mut()).collect();
        let went = go_all(conversation, &ways, repos, what);
        // Kept again before that is told, while nothing else is sent.
        each(pick(&mut self.all, &at), |one| one.quietly(conversation, "after taking files back"));
        went
    }

    /// Tells why no checkpoints are kept in a repository, once found.
    fn tell_off(&mut self) {
        let mut new: Vec<(Option<Place>, String)> = Vec::new();
        for (place, one) in &self.over {
            let one = &mut self.all[*one];
            if let Some(why) = one.off.clone()
                && !std::mem::replace(&mut one.told_off, true)
            {
                new.push((place.clone(), why));
            }
        }
        // One reason for all of them is told once, of none by its name.
        if new.len() == self.over.len() && new.iter().all(|(_, why)| *why == new[0].1) {
            new.truncate(1);
            new[0].0 = None;
        }
        let mut off = self.off.lock().unwrap_or_else(|held| held.into_inner());
        off.all = self.over.iter().all(|(_, one)| self.all[*one].off.is_some());
        off.found.append(&mut new);
    }
}

/// `folder` as the disk names it.
fn real(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned())
}

/// The repositories at `at`, each told once, in that order.
fn pick<'a>(all: &'a mut [One], at: &[usize]) -> Vec<&'a mut One> {
    let mut all: Vec<Option<&mut One>> = all.iter_mut().map(Some).collect();
    at.iter().filter_map(|at| all.get_mut(*at)?.take()).collect()
}

/// Takes the files of each of `repos` its way of the `ways`, or none.
pub(super) fn go_all(conversation: &str, ways: &[Way], repos: Vec<&mut Repo>, what: &str) -> Result<Backs, String> {
    enum Ready {
        All(Going),
        Theirs(TakingBack),
    }
    let ready = |repo: &Repo, way: &Way| match &way.from {
        Some(from) => repo.undoing(conversation, &way.to, from, what).map(Ready::All),
        None if way.works.is_empty() => repo.restoring(conversation, &way.to, what).map(Ready::All),
        None => repo.taking_back(conversation, &way.works, what).map(Ready::Theirs),
    };
    let go = |repo: &Repo, ready| match ready {
        Ready::All(going) => repo.go(going),
        Ready::Theirs(taking) => repo.take_back(taking),
    };
    in_all(conversation, ways, repos, |repo, n| ready(repo, &ways[n]), |_| Ok(()), go)
}

/// Takes files back in all of `repos`, one for each of the `ways`, or in
/// none: what can fail as a whole is done everywhere first (`ready`, told
/// which of them it is), then `kept` is told of all and may refuse, and only
/// then the first file changes (`go`). Where not one file of a repository
/// could be written, as on a disk that is full or read only, the others are
/// put back as they were.
pub(super) fn in_all<G: Send>(
    conversation: &str,
    ways: &[Way],
    mut repos: Vec<&mut Repo>,
    ready: impl Fn(&Repo, usize) -> Result<G, String> + Sync,
    kept: impl FnOnce(&[G]) -> Result<(), String>,
    go: impl Fn(&Repo, G) -> Restored + Sync,
) -> Result<Backs, String> {
    let all = each(repos.iter_mut().enumerate().collect(), |(n, repo): (usize, &mut &mut Repo)| ready(repo, n));
    let all: Vec<G> = all.into_iter().zip(ways).map(|(ready, way)| ready.map_err(|why| refused(way, why))).collect::<Result<_, _>>()?;
    kept(&all)?;
    let mut went = each(repos.iter_mut().zip(all).collect(), |(repo, ready): (&mut &mut Repo, G)| go(repo, ready));
    for (went, way) in went.iter_mut().zip(ways) {
        went.to.get_or_insert_with(|| way.to.clone());
    }
    if ways.len() > 1
        && let Some(n) = went.iter().position(|one| one.changed == 0 && !one.failed.is_empty())
    {
        let mut stays = Vec::new();
        for ((way, repo), went) in ways.iter().zip(&repos).zip(&went).filter(|(_, went)| went.changed > 0) {
            let again = repo.undo(conversation, &went.before.tree, went.to.as_deref().unwrap_or(&way.to), "files put back as another repository could not follow");
            if !matches!(again, Ok(again) if again.failed.is_empty()) {
                stays.extend(way.place.as_ref().map(|place| place.name.as_str()));
            }
        }
        let why = refused(&ways[n], "none of its files could be written.".into());
        return Err(if stays.is_empty() { why } else { why.replace("Nothing was changed.", &format!("What went in {} could not all be put back.", several::named(stays))) });
    }
    Ok(Backs(ways.iter().map(|way| way.place.clone()).zip(went).collect()))
}

/// `why` no files go this way: of several repositories, with the name of the
/// one that cannot.
pub(super) fn refused(way: &Way, why: String) -> String {
    match &way.place {
        Some(place) => format!("{} could not be {}: {} Nothing was changed.", place.name, if way.from.is_some() { "put back" } else { "taken back" }, several::of_it(&sentence(&why))),
        None => why,
    }
}

pub(super) fn merge(told: &mut J, more: &J) {
    for (key, value) in more.members() {
        told.set(key, value.clone());
    }
}

/// A turn's checkpoint as its item tells it: the first repository's, and in
/// it the others'.
fn whole(of: &[Of]) -> J {
    let Some((first, others)) = of.split_first() else { return J::obj() };
    let mut told = first.told.clone();
    if !others.is_empty() {
        told.set("others", J::Arr(others.iter().map(|of| of.told.clone()).collect()));
    }
    told
}

/// What is said of the checkpoints of turn `turn` that could not be made:
/// for each repository, but once where all have none for one reason.
fn unrecorded(turn: &str, of: &[Of], failed: Vec<(usize, String)>, end: bool) -> Vec<Done> {
    let same = failed.len() == of.len() && failed.windows(2).all(|two| two[0].1 == two[1].1);
    let count = if same { 1 } else { failed.len() };
    let told = |(n, why): (usize, String)| Done::Unrecorded { turn: turn.to_owned(), place: of[n].place.clone().filter(|_| !same), why, end };
    failed.into_iter().take(count).map(told).collect()
}

/// `why` with a stop at its end.
pub fn sentence(why: &str) -> String {
    let why = why.trim();
    if why.ends_with(['.', '!', '?']) { why.to_owned() } else { format!("{why}.") }
}

/// Why files cannot be taken back where there are no checkpoints: also
/// where the repository's settings cannot be read now.
pub fn none(off: Option<&String>, unread: Option<&str>) -> String {
    match (off, unread) {
        (Some(why), _) => format!("This conversation keeps no checkpoints of its files. {why}"),
        (None, Some(why)) => format!("This conversation keeps no checkpoints of its files for now. {why}"),
        (None, None) => "This folder is not in a Git repository, so it has no checkpoints.".into(),
    }
}

/// A checkpoint as a turn's item tells it: its tree, and the commit HEAD
/// was at.
fn told(taken: &Taken, tree: &str, head: &str) -> J {
    let mut told = J::obj().with(tree, taken.tree.as_str());
    if let Some(at) = &taken.head {
        told.set(head, at.as_str());
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::checkpoint::Sums;
    use crate::chat::checkpoint::tests::Lab;
    use crate::chat::several::tests::{place, tell};

    thread_local! {
        /// The folders a test says another agent works in, for what it begins
        /// on its thread; none where the Core does not say.
        pub(super) static OTHERS: Arc<Mutex<Option<Vec<String>>>> = Arc::new(Mutex::new(Some(Vec::new())));
    }

    /// What the thread did, once it did `count` things, within half a minute;
    /// the files kept ahead of a message not counted.
    fn wait(turns: &mut Turns, count: usize) -> Vec<Done> {
        let mut all = Vec::new();
        let until = crate::patience::patience();
        while all.len() < count && std::time::Instant::now() < until {
            all.extend(turns.take().into_iter().filter(|done| !matches!(done, Done::Ahead { .. })));
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!turns.owed());
        all
    }

    #[test]
    fn a_turn_whose_files_were_not_kept_before_it_began_has_no_before_where_nothing_kept_earlier_tells_what_they_were() {
        let lab = Lab::new("late");
        let mut turns = Turns::new("c51", lab.dir.to_str().unwrap());
        // Kept ahead, but the message went before they were, and no
        // checkpoint was taken before.
        turns.ahead();
        turns.began("t1", Start::Late);
        let [Done::Unrecorded { turn, place: None, why, end: false }] = &wait(&mut turns, 1)[..] else { panic!("not told") };
        assert_eq!((turn.as_str(), why.as_str()), ("t1", NOT_YET));
        // In a folder resting from slow checkpoints: none is tried.
        turns.began("t2", Start::Resting);
        let [Done::Unrecorded { why, .. }] = &wait(&mut turns, 1)[..] else { panic!("not told") };
        assert_eq!(why, NOT_YET);
        // Its end is still kept, with nothing it changed told.
        turns.ended("t2", J::Null, 0.0);
        let [Done::Turn { checkpoint, counts: None, .. }] = &wait(&mut turns, 1)[..] else { panic!("no end") };
        assert!(checkpoint.str("after").is_some() && checkpoint.get("before").is_none());
        // Kept before its message went: recorded.
        turns.began_as_kept("t3");
        let [Done::Turn { checkpoint, .. }] = &wait(&mut turns, 1)[..] else { panic!("no beginning") };
        assert!(checkpoint.str("before").is_some());
    }

    /// The checkpoint of turn `turn`'s beginning, as the thread told it.
    fn before(turns: &mut Turns, turn: &str, start: Start) -> Result<String, String> {
        turns.began(turn, start);
        match &wait(turns, 1)[..] {
            [Done::Turn { checkpoint, .. }] => Ok(checkpoint.str("before").unwrap().to_owned()),
            [Done::Unrecorded { why, .. }] => Err(why.clone()),
            other => panic!("{other:?}"),
        }
    }

    /// Turn `turn` ended: the tree of its end.
    fn end(turns: &mut Turns, turn: &str) -> String {
        turns.ended(turn, J::Null, 0.0);
        let [Done::Turn { checkpoint, .. }] = &wait(turns, 1)[..] else { panic!("no end") };
        checkpoint.str("after").unwrap().to_owned()
    }

    #[test]
    fn a_turn_typed_in_the_terminal_in_a_quiet_folder_is_recorded_and_goes_back_with_its_files() {
        let lab = Lab::new("typed");
        let mut turns = Turns::new("c56", lab.dir.to_str().unwrap());
        turns.quiet();
        assert!(matches!(wait(&mut turns, 1)[..], [Done::Nothing]));
        // Typed in the agent's Terminal: kept as it began, and as nothing
        // changed since the files were kept while no turn ran, they are the
        // files before it.
        let first = before(&mut turns, "t1", Start::Late).unwrap();
        assert_eq!(first, lab.git(&["rev-parse", "HEAD^{tree}"]));
        lab.write("src/a.rs", "fn a() { by the agent }\n");
        lab.write("src/made.rs", "fn made() {}\n");
        let after = end(&mut turns, "t1");
        // The next one typed: its beginning is the end of the one before.
        assert_eq!(before(&mut turns, "t2", Start::Late).unwrap(), after);
        lab.write("src/a.rs", "fn a() { again }\n");
        end(&mut turns, "t2");
        turns.restore("k1", &first, "back to before t1", None);
        let [Done::Restored { result: Ok(_), .. }] = &wait(&mut turns, 1)[..] else { panic!("not taken back") };
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
        assert!(!lab.dir.join("src/made.rs").exists());
        // Kept again once taken back: one typed now is recorded too.
        assert_eq!(before(&mut turns, "t3", Start::Late).unwrap(), first);
    }

    #[test]
    fn a_turn_typed_after_the_person_changed_a_file_has_no_before() {
        let lab = Lab::new("between");
        let mut turns = Turns::new("c57", lab.dir.to_str().unwrap());
        turns.quiet();
        wait(&mut turns, 1);
        before(&mut turns, "t1", Start::Late).unwrap();
        end(&mut turns, "t1");
        lab.write("README", "changed by the person\n");
        assert_eq!(before(&mut turns, "t2", Start::Late).err().as_deref(), Some(CHANGED));
        end(&mut turns, "t2");
        // Written again as it was: changed all the same, as far as can be
        // told, and as unsure.
        lab.write("README", "changed by the person\n");
        assert_eq!(before(&mut turns, "t3", Start::Late).err().as_deref(), Some(CHANGED));
    }

    #[test]
    fn a_turn_whose_late_checkpoint_holds_what_the_agent_wrote_has_no_before() {
        let lab = Lab::new("late-written");
        let mut turns = Turns::new("c58", lab.dir.to_str().unwrap());
        turns.quiet();
        wait(&mut turns, 1);
        // The message went after its five seconds, and the agent wrote
        // before the checkpoint read the file.
        lab.write("src/a.rs", "fn a() { by the agent }\n");
        turns.ahead();
        assert_eq!(before(&mut turns, "t1", Start::Late).err().as_deref(), Some(CHANGED));
        let after = end(&mut turns, "t1");
        // Late again, with nothing written before it was done: recorded.
        turns.ahead();
        assert_eq!(before(&mut turns, "t2", Start::Late).unwrap(), after);
        // One seen to begin before the end of the one before it was kept:
        // the agent may have worked already, and nothing tells.
        turns.ended("t2", J::Null, 0.0);
        turns.began("t3", Start::Late);
        let dones = wait(&mut turns, 2);
        assert!(matches!(&dones[..], [Done::Turn { .. }, Done::Unrecorded { why, .. }] if why == NOT_YET), "{dones:?}");
    }

    #[test]
    fn a_checkpoint_that_could_not_be_made_is_told_with_its_reason() {
        let lab = Lab::new("unrecorded");
        // A file where Git keeps the checkpoints' folder: none can be kept.
        lab.write(".git/refs/moonship", "in the way\n");
        let mut turns = Turns::new("c48", lab.dir.to_str().unwrap());
        turns.began_as_kept("t1");
        let [Done::Unrecorded { turn, place: None, why, end: false }] = &wait(&mut turns, 1)[..] else { panic!("not told") };
        assert_eq!(turn, "t1");
        assert!(!why.is_empty());
        turns.ended("t1", J::Null, 0.0);
        let [Done::Unrecorded { end: true, .. }] = &wait(&mut turns, 1)[..] else { panic!("not told") };
    }

    #[test]
    fn a_turn_is_told_its_checkpoints_and_changes_in_order_and_its_files_go_back_on_the_same_thread() {
        let lab = Lab::new("turns");
        let mut turns = Turns::new("c9", lab.dir.to_str().unwrap());
        turns.began_as_kept("t1");
        let [Done::Turn { checkpoint: began, counts: None, .. }] = &wait(&mut turns, 1)[..] else { panic!("no beginning") };
        let before = began.str("before").unwrap().to_owned();
        assert!(began.str("head").is_some());
        lab.write("src/a.rs", "fn a() { changed }\n");
        lab.write("src/new.rs", "fn new() {}\n");
        // Told how it ended before the thread told how it began: the same.
        turns.ended("t1", J::Null, 0.0);
        let [Done::Turn { turn, checkpoint: ended, counts, .. }] = &wait(&mut turns, 1)[..] else { panic!("no end") };
        assert_eq!((turn.as_str(), counts.sums()), ("t1", Some((2, 2, 1))));
        assert!(ended.str("after").is_some_and(|after| after != before) && ended.get("base").is_none());
        turns.restore("k1", &before, "back", None);
        let [Done::Restored { key, result: Ok(restored) }] = &wait(&mut turns, 1)[..] else { panic!("not restored") };
        assert_eq!((key.as_str(), restored.joined(&[]).changed), ("k1", 2));
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
        assert!(lab.read("src/new.rs").is_none());
    }

    /// Two repositories side by side, `web` and `server`, as the project of
    /// what the test begins from here on.
    fn two(name: &str) -> (Lab, Lab) {
        let (web, server) = (Lab::new(&format!("{name}-web")), Lab::new(&format!("{name}-server")));
        tell(&[place("a1", "web", &web.dir), place("b2", "server", &server.dir)]);
        (web, server)
    }

    /// The checkpoint the thread told next.
    fn told(turns: &mut Turns) -> J {
        match &wait(turns, 1)[..] {
            [Done::Turn { checkpoint, .. }] => checkpoint.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// The way the files of the repository `told` go to the checkpoint its
    /// `key` names; of an undo, from the one `from` names.
    fn way(told: &J, key: &str, from: Option<&str>) -> Way {
        Way { place: Place::of(told), to: told.str(key).unwrap().to_owned(), from: from.map(|from| told.str(from).unwrap().to_owned()), works: Vec::new() }
    }

    fn back(turns: &mut Turns, ways: Vec<Way>) -> Result<Backs, String> {
        turns.back("k", ways, "back", None);
        let [Done::Restored { result, .. }] = &wait(turns, 1)[..] else { panic!("not answered") };
        result.clone()
    }

    const AS_IT_WAS: &str = "fn a() {}\n";
    const TURNED: &str = "fn a() { by the turn }\n";

    #[test]
    fn a_turn_is_kept_and_counted_in_each_repository_and_its_files_go_back_and_come_again_in_all_of_them() {
        let (web, server) = two("each");
        let mut turns = Turns::new("c60", web.dir.join("src").to_str().unwrap());
        turns.began_as_kept("t1");
        let began = told(&mut turns);
        // The first where it always was, though the conversation is in a
        // folder of it; the other beside it, each with its own.
        assert_eq!((began.str("id"), began.str("name"), began.str("folder")), (Some("a1"), Some("web"), web.dir.to_str()));
        let [other] = began.arr("others") else { panic!("{}", began.text()) };
        assert_eq!((other.str("name"), other.str("folder"), other.str("before")), (Some("server"), server.dir.to_str(), Some(server.git(&["rev-parse", "HEAD^{tree}"]).as_str())));
        assert_eq!(other.str("head"), Some(server.git(&["rev-parse", "HEAD"]).as_str()));
        web.write("src/a.rs", TURNED);
        server.write("src/a.rs", TURNED);
        server.write("src/new.rs", "fn new() {}\n");
        turns.ended("t1", J::Null, 0.0);
        let [Done::Turn { checkpoint, counts, look, .. }] = &wait(&mut turns, 1)[..] else { panic!("no end") };
        assert_eq!((counts.sums(), look.is_some_and(|look| look.whole)), (Some((1, 1, 1)), true));
        let [other] = checkpoint.arr("others") else { panic!("{}", checkpoint.text()) };
        assert_eq!((other.num("files"), other.num("add"), other.num("del")), (Some(2.0), Some(2.0), Some(1.0)));
        // Whole each time, the beginning with the end.
        assert!([checkpoint, other].iter().all(|told| told.str("before").is_some() && told.str("after").is_some() && told.str("before") != told.str("after")));
        let went = back(&mut turns, vec![way(checkpoint, "before", None), way(other, "before", None)]).unwrap();
        assert_eq!((went.joined(&[]).changed, went.names(|_| true).as_deref()), (3, Some("web and server")));
        assert_eq!((web.read("src/a.rs").as_deref(), server.read("src/a.rs").as_deref(), server.read("src/new.rs")), (Some(AS_IT_WAS), Some(AS_IT_WAS), None));
        let again = went.again();
        assert_eq!(back(&mut turns, again).unwrap().joined(&[]).changed, 3);
        assert_eq!((web.read("src/a.rs").as_deref(), server.read("src/a.rs").as_deref()), (Some(TURNED), Some(TURNED)));
        assert!(server.read("src/new.rs").is_some());
        // The first alone, as whoever shows no other asks.
        back(&mut turns, vec![way(checkpoint, "before", None)]).unwrap();
        assert_eq!((web.read("src/a.rs").as_deref(), server.read("src/a.rs").as_deref()), (Some(AS_IT_WAS), Some(TURNED)));
    }

    #[test]
    fn what_changed_in_another_repository_while_another_agent_worked_there_is_not_the_turns() {
        let (web, server) = two("theirs");
        let both = [&web, &server].map(|lab| real(&lab.dir).display().to_string());
        let works = |there: Option<&[String]>| OTHERS.with(|told| *told.lock().unwrap() = there.map(<[String]>::to_vec));
        let mut turns = Turns::new("c64", web.dir.to_str().unwrap());
        let mut n = 0;
        let mut turned = |files: &[&Lab]| {
            n += 1;
            let turn = format!("t{n}");
            turns.began_as_kept(&turn);
            told(&mut turns);
            for lab in files {
                lab.write("src/a.rs", &format!("fn a() {{ {n} }}\n"));
            }
            turns.ended(&turn, J::Null, 0.0);
            let [Done::Turn { checkpoint, counts, .. }] = &wait(&mut turns, 1)[..] else { panic!("no end") };
            let other = checkpoint.arr("others")[0].clone();
            (checkpoint.clone(), counts.as_ref().map(|counts| counts.files), other)
        };
        // In both, but nothing changed in the other: there is nothing to tell
        // apart, and in the conversation's own all of it is the turn's.
        works(Some(&both));
        let (own, files, other) = turned(&[&web]);
        assert_eq!((files, other.num("files")), (Some(1), Some(0.0)));
        assert!([&own, &other].iter().all(|told| told.get("why").is_none() && told.str("before").is_some()), "{}", own.text());
        let (own, files, other) = turned(&[&web, &server]);
        assert_eq!((files, own.get("why"), other.str("why")), (Some(1), None, Some("another agent worked in it at the same time.")));
        assert_eq!(other.members().iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["id", "name", "folder", "after", "then", "why"]);
        // Nobody did, and nobody knows.
        works(Some(&both[..1]));
        let (_, _, other) = turned(&[&server]);
        assert_eq!((other.get("why"), other.num("files")), (None, Some(1.0)));
        works(None);
        let (_, _, other) = turned(&[&server]);
        assert_eq!((other.str("why"), other.get("before")), (Some("Moonship could not tell whether another agent worked in it at the same time."), None));
    }

    #[test]
    fn files_go_back_in_every_repository_or_in_none() {
        let (web, server) = two("none");
        let mut turns = Turns::new("c61", web.dir.to_str().unwrap());
        turns.began_as_kept("t1");
        let began = told(&mut turns);
        web.write("src/a.rs", TURNED);
        server.write("src/a.rs", TURNED);
        let ways = || vec![way(&began, "before", None), way(&began.arr("others")[0], "before", None)];
        // One that Git cannot give back: nothing is written in the other.
        let mut lost = ways();
        lost[1].to = "0".repeat(40);
        let why = back(&mut turns, lost).unwrap_err();
        assert!(why.starts_with("server could not be taken back: ") && why.ends_with(". Nothing was changed."), "{why}");
        // One in which nothing can be written: the other is put back.
        let locked = |mode: u32| std::fs::set_permissions(server.dir.join("src"), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        locked(0o555);
        // As root nothing is refused.
        let refused = std::fs::write(server.dir.join("src/probe"), "").is_err();
        let went = refused.then(|| back(&mut turns, ways()));
        locked(0o755);
        if let Some(went) = went {
            assert_eq!(went.unwrap_err(), "server could not be taken back: none of its files could be written. Nothing was changed.");
        }
        assert_eq!((web.read("src/a.rs").as_deref(), server.read("src/a.rs").as_deref()), (Some(TURNED), Some(TURNED)));
        // One whose folder went meanwhile.
        std::fs::remove_dir_all(&server.dir).unwrap();
        let why = back(&mut turns, ways()).unwrap_err();
        assert!(why.starts_with("server could not be taken back: ") && why.ends_with("Nothing was changed."), "{why}");
        assert_eq!(web.read("src/a.rs").as_deref(), Some(TURNED));
    }

    #[test]
    fn a_repository_whose_files_cannot_be_kept_is_named_and_the_others_are() {
        let (web, server) = two("named");
        // A file where Git keeps the checkpoints' folder: none can be kept.
        server.write(".git/refs/moonship", "in the way\n");
        let mut turns = Turns::new("c62", web.dir.to_str().unwrap());
        turns.began_as_kept("t1");
        let [Done::Turn { checkpoint, .. }, Done::Unrecorded { place: Some(place), why, end: false, .. }] = &wait(&mut turns, 2)[..] else { panic!("not told") };
        assert_eq!(place.name, "server");
        let [other] = checkpoint.arr("others") else { panic!("{}", checkpoint.text()) };
        assert!(checkpoint.str("before").is_some() && checkpoint.get("why").is_none());
        assert!(other.get("before").is_none() && other.str("why").is_some_and(|told| told.starts_with(why.as_str()) && told.ends_with('.')), "{}", other.text());
        web.write("src/a.rs", TURNED);
        turns.ended("t1", checkpoint.clone(), 0.0);
        let [Done::Turn { counts: Some(Counts { files: 1, add: 1, del: 1, .. }), look: Some(look), .. }, Done::Unrecorded { place: Some(_), end: true, .. }] = &wait(&mut turns, 2)[..] else { panic!("not told") };
        // What changed in the one nobody could look at is not known.
        assert!(!look.whole);
        // In none of them, for one reason: told once, of none by its name.
        turns.began("t2", Start::Resting);
        let [Done::Turn { .. }, Done::Unrecorded { place: None, why, .. }] = &wait(&mut turns, 2)[..] else { panic!("not told once") };
        assert_eq!(why, NOT_YET);
    }

    #[test]
    fn a_repository_that_joins_is_in_the_turns_that_begin_from_then_on() {
        let (web, server) = two("joins");
        tell(&[]);
        let mut turns = Turns::new("c63", web.dir.to_str().unwrap());
        turns.began_as_kept("t1");
        let alone = told(&mut turns);
        // Of the only one nothing more is told than ever.
        assert_eq!(alone.members().iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["before", "head"]);
        tell(&[place("a1", "web", &web.dir), place("b2", "server", &server.dir)]);
        server.write("src/a.rs", TURNED);
        turns.ended("t1", J::Null, 0.0);
        let ended = told(&mut turns);
        assert!(ended.get("others").is_none() && ended.get("name").is_none(), "{}", ended.text());
        turns.began_as_kept("t2");
        let both = told(&mut turns);
        assert_eq!((both.str("name"), both.arr("others").len()), (Some("web"), 1));
        web.write("src/a.rs", TURNED);
        // Its end is found by what its item tells, also by a program that did
        // not see it begin, and though the project has the one no longer.
        tell(&[]);
        drop(turns);
        let mut turns = Turns::new("c63", web.dir.to_str().unwrap());
        turns.ended("t2", both, 0.0);
        let ended = told(&mut turns);
        let [other] = ended.arr("others") else { panic!("{}", ended.text()) };
        assert_eq!((other.str("name"), other.num("files"), other.str("after").is_some()), (Some("server"), Some(0.0), true));
    }

    #[test]
    fn a_repository_inside_another_is_left_alone_by_its_and_goes_back_with_its_own() {
        let web = Lab::new("inside");
        let engine = web.inside("engine");
        tell(&[place("a1", "web", &web.dir), place("c3", "engine", &engine.dir)]);
        let mut turns = Turns::new("c64", web.dir.to_str().unwrap());
        turns.began_as_kept("t1");
        let began = told(&mut turns);
        assert!(!web.git(&["ls-tree", "-r", "--name-only", began.str("before").unwrap()]).contains("engine"));
        web.write("src/a.rs", TURNED);
        engine.write("src/a.rs", TURNED);
        engine.write("made.rs", "fn made() {}\n");
        turns.ended("t1", J::Null, 0.0);
        let [Done::Turn { counts, .. }] = &wait(&mut turns, 1)[..] else { panic!("no end") };
        assert_eq!(counts.sums(), Some((1, 1, 1)));
        // The outer one alone: not a file of the inner one is touched.
        let outer = back(&mut turns, vec![way(&began, "before", None)]).unwrap();
        assert_eq!((web.read("src/a.rs").as_deref(), engine.read("src/a.rs").as_deref(), engine.read("made.rs").is_some()), (Some(AS_IT_WAS), Some(TURNED), true));
        assert_eq!(outer.joined(&[]).left_out, ["web/engine/"]);
        // Both: each its own, and the outer one says nothing of the inner.
        web.write("src/a.rs", TURNED);
        let both = back(&mut turns, vec![way(&began, "before", None), way(&began.arr("others")[0], "before", None)]).unwrap();
        assert_eq!((web.read("src/a.rs").as_deref(), engine.read("src/a.rs").as_deref(), engine.read("made.rs")), (Some(AS_IT_WAS), Some(AS_IT_WAS), None));
        assert!(both.joined(&[]).left_out.is_empty());
        assert!(engine.git(&["status", "--porcelain"]).is_empty());
    }

    #[test]
    fn a_folder_without_git_keeps_the_repositories_in_it() {
        let (web, server) = two("above");
        let above = web.dir.parent().unwrap().parent().unwrap().to_owned();
        let mut turns = Turns::new("c65", above.to_str().unwrap());
        turns.quiet();
        assert!(matches!(wait(&mut turns, 1)[..], [Done::Nothing]));
        turns.began("t1", Start::Late);
        let began = told(&mut turns);
        assert_eq!((began.str("name"), began.arr("others").len()), (Some("web"), 1));
        server.write("src/a.rs", TURNED);
        turns.ended("t1", J::Null, 0.0);
        assert_eq!(told(&mut turns).arr("others")[0].num("files"), Some(1.0));
        back(&mut turns, vec![way(&began.arr("others")[0], "before", None)]).unwrap();
        assert_eq!(server.read("src/a.rs").as_deref(), Some(AS_IT_WAS));
        assert!(turns.off().is_empty() && !turns.none());
    }

    #[test]
    fn a_folder_without_git_is_told_nothing_and_waits_for_nothing() {
        let dir = std::env::temp_dir().join(format!("ms-turns-plain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut turns = Turns::new("c10", dir.to_str().unwrap());
        turns.began("t1", Start::Late);
        turns.ended("t1", J::Null, 0.0);
        turns.restore("k", "0000000000000000000000000000000000000000", "back", None);
        let done = wait(&mut turns, 3);
        assert!(matches!(done[..], [Done::Nothing, Done::Nothing, Done::Restored { result: Err(_), .. }]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
