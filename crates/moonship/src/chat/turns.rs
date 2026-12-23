//! The checkpoints of a conversation's turns, taken on a thread of their
//! own so that the program of the chat never waits for Git: one as a turn
//! begins, one as it ends, and what the turn changed between them. Taking
//! files back runs there too, one thing at a time, in order.

use super::checkpoint::{Repo, Restored, TOO_MANY, Taken};
use super::js::J;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, OnceLock};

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
    began: std::time::SystemTime,
    done: std::time::SystemTime,
}

/// What must hold before files are written, asked on the thread, as it
/// may wait: why they are not, if they are not to be.
pub struct Check(pub Box<dyn FnOnce() -> Result<(), String> + Send>);

impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Check")
    }
}

/// Told the checkpoint of the files as they are, before any of them is
/// written: none is where it refuses.
pub struct Kept(pub Box<Keeper>);

type Keeper = dyn FnOnce(&str) -> Result<(), String> + Send;

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Kept")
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
    Began { turn: String, start: Start, seen: std::time::SystemTime },
    Ended { turn: String, checkpoint: J, began: f64 },
    /// Files back to tree `to`, for the request `key`.
    Restore { key: String, to: String, what: String, check: Option<Check>, kept: Option<Kept> },
    /// A going back from tree `back` to tree `to` undone, for the request
    /// `key`: only what it changed, where it is still as it left it.
    Undo { key: String, back: String, to: String, what: String, check: Option<Check> },
}

/// What the thread did.
#[derive(Debug)]
pub enum Done {
    /// A turn's checkpoint, as its item tells it, and what the turn changed
    /// once it ended: files, lines added and removed; `unkept`: its new
    /// files were too many or too large to keep, and the turn before's were
    /// not.
    Turn { turn: String, checkpoint: J, counts: Option<(u64, u64, u64)>, unkept: bool },
    /// The checkpoint of turn `turn`'s beginning, or of its `end`, could
    /// not be made, for `why`.
    Unrecorded { turn: String, why: String, end: bool },
    Restored { key: String, result: Result<Restored, String> },
    /// The files are kept ahead of a turn; whether that took long.
    Ahead { slow: bool },
    /// Nothing to tell: no Git here, or Git could not keep the files.
    Nothing,
}

#[derive(Debug)]
pub struct Turns {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// Asked and not done yet.
    owed: usize,
    /// Why no checkpoints are kept in a repository that is in Git, once
    /// the thread found that none are.
    off: Arc<OnceLock<String>>,
}

impl Turns {
    /// The checkpoints of conversation `conversation`, whose files are in
    /// `folder`. A folder outside Git has none: nothing is ever done.
    pub fn new(conversation: &str, folder: &str) -> Turns {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|h| h.is_absolute());
        Turns::at(conversation, folder, home)
    }

    /// As `new`, with `home` as the home folder: a repository whose work
    /// tree is it, or the whole disk, has no checkpoints (`off` says why).
    pub fn at(conversation: &str, folder: &str, home: Option<std::path::PathBuf>) -> Turns {
        let (jobs, asked) = channel::<Job>();
        let (tell, done) = channel();
        let off = Arc::new(OnceLock::new());
        let found = off.clone();
        let (conversation, folder) = (conversation.to_owned(), std::path::PathBuf::from(folder));
        let spawned = std::thread::Builder::new().name("chat-checkpoints".into()).spawn(move || {
            // What a program of before that ended part way left.
            super::checkpoint::sweep_scratch();
            // No folder for temporary files: no checkpoint at all, said
            // where the folder is in Git.
            let refused = super::checkpoint::scratch_refused();
            if let Some(why) = &refused
                && folder.ancestors().any(|f| f.join(".git").symlink_metadata().is_ok())
            {
                let _ = found.set(why.clone());
            }
            // Where the repository's settings could not be read, why: they
            // are asked again at every job, and the checkpoints begin as soon
            // as they can be.
            let find = |unread: &mut Option<String>| match Repo::found(&folder) {
                Ok(repo) => {
                    *unread = None;
                    repo.filter(|repo| match repo.keeps(home.as_deref()) {
                        Ok(()) => true,
                        Err(why) => {
                            let _ = found.set(why);
                            false
                        }
                    })
                }
                Err(why) => {
                    *unread = Some(self::unread(why));
                    None
                }
            };
            let mut unread = None;
            let mut repo = if refused.is_none() { find(&mut unread) } else { None };
            let mut began: std::collections::HashMap<String, (Taken, u64)> = std::collections::HashMap::new();
            let mut ahead: Option<(Taken, std::time::Instant)> = None;
            // Why the files could not be kept ahead of the last message.
            let mut ahead_failed: Option<String> = None;
            // The last turn's new files were too many or too large to keep.
            let mut unkept = false;
            // The last checkpoint done before a turn began, as far as is
            // known: kept at the program's start, at each turn's end and
            // after files were taken back.
            let mut quiet: Option<Quiet> = None;
            // A repository too large to list at every message: no more
            // checkpoints are tried.
            let too_many = std::cell::Cell::new(false);
            let take = |repo: &Repo, what: &str| {
                repo.take(&conversation, what).inspect_err(|why| too_many.set(why == TOO_MANY))
            };
            // A checkpoint that could not be made is told, but where the
            // repository is too large for any: that is told once, as such.
            let unrecorded = |turn: String, why: String, end: bool| (why != TOO_MANY).then_some(Done::Unrecorded { turn, why, end });
            let quietly = |repo: &Repo, what: &str| {
                let began = std::time::SystemTime::now();
                take(repo, what).ok().map(|taken| Quiet { tree: taken.tree, began, done: std::time::SystemTime::now() })
            };
            for job in asked {
                if repo.is_none() && unread.is_some() {
                    repo = find(&mut unread);
                }
                // Files taken back: kept again once that is done.
                let taking_back = matches!(job, Job::Restore { .. } | Job::Undo { .. });
                let done = (|| match job {
                    Job::Quiet => {
                        quiet = quietly(repo.as_ref()?, "while no turn ran");
                        None
                    }
                    Job::Ahead => {
                        let start = std::time::Instant::now();
                        (ahead, ahead_failed) = match repo.as_ref().map(|repo| take(repo, "before a message")) {
                            Some(Ok(taken)) => (Some((taken, start)), None),
                            Some(Err(why)) => (None, Some(why)),
                            None => (None, None),
                        };
                        Some(Done::Ahead { slow: start.elapsed() > AHEAD_MOST })
                    }
                    Job::Began { turn, start, seen } => {
                        let Some(repo) = repo.as_ref() else { return unrecorded(turn, unread.clone()?, false) };
                        let kept = ahead.take().filter(|(_, at)| at.elapsed() < AHEAD_KEPT).map(|(taken, _)| taken);
                        let failed = ahead_failed.take();
                        let taken = match (start, kept) {
                            (Start::Kept, Some(taken)) => taken,
                            (Start::Kept, None) => return unrecorded(turn, failed.unwrap_or_else(|| NOT_YET.to_owned()), false),
                            (Start::Resting, _) => return unrecorded(turn, NOT_YET.to_owned(), false),
                            // Kept late, or now: the agent may have changed
                            // files already. They are the files before the
                            // turn only where they are the tree of the last
                            // checkpoint done before it was seen to begin and
                            // no file of them changed in any way since that
                            // one began: then nothing did meanwhile, by the
                            // agent or anyone.
                            (Start::Late, kept) => {
                                let taken = match kept {
                                    Some(taken) => taken,
                                    None => match take(repo, &format!("turn {turn} began")) {
                                        Ok(taken) => taken,
                                        Err(why) => return unrecorded(turn, why, false),
                                    },
                                };
                                let since = |at: std::time::SystemTime| at.duration_since(std::time::UNIX_EPOCH).map_or((0, 0), |d| (d.as_secs() as i64, i64::from(d.subsec_nanos())));
                                match &quiet {
                                    // None was done before it began (one
                                    // turn right after another).
                                    Some(q) if q.done > seen => return unrecorded(turn, NOT_YET.to_owned(), false),
                                    Some(q) if q.tree == taken.tree && taken.latest < since(q.began) => taken,
                                    Some(_) => return unrecorded(turn, CHANGED.to_owned(), false),
                                    None => return unrecorded(turn, NOT_YET.to_owned(), false),
                                }
                            }
                        };
                        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                        let checkpoint = told(&taken, "before", "head");
                        began.insert(turn.clone(), (taken, at));
                        Some(Done::Turn { turn, checkpoint, counts: None, unkept: false })
                    }
                    Job::Ended { turn, checkpoint, began: began_ms } => {
                        let repo = repo.as_ref()?;
                        let taking = std::time::SystemTime::now();
                        let after = match take(repo, &format!("turn {turn} ended")) {
                            Ok(after) => after,
                            Err(why) => return unrecorded(turn, why, true),
                        };
                        quiet = Some(Quiet { tree: after.tree.clone(), began: taking, done: std::time::SystemTime::now() });
                        let mut told_now = told(&after, "after", "then");
                        if after.new_left {
                            told_now.set("unkept", true);
                        }
                        let newly = after.new_left && !unkept;
                        unkept = after.new_left;
                        // Its beginning, as kept here or as its item says.
                        let start = began.remove(&turn).map(|(taken, at)| (taken.tree, taken.head, at)).or_else(|| {
                            let tree = checkpoint.str("before")?.to_owned();
                            Some((tree, checkpoint.str("head").map(str::to_owned), (began_ms / 1000.0) as u64))
                        });
                        let mut counts = None;
                        if let Some((tree, head, at)) = start
                            && let Ok(changed) = repo.turn(&conversation, &tree, head.as_deref(), &after.tree, after.head.as_deref(), at)
                        {
                            if changed.from != tree {
                                told_now.set("base", changed.from.as_str());
                            }
                            counts = Some((changed.files, changed.add, changed.del));
                        }
                        Some(Done::Turn { turn, checkpoint: told_now, counts, unkept: newly })
                    }
                    Job::Restore { key, to, what, check, kept } => {
                        let result = match &repo {
                            Some(repo) => check.map_or(Ok(()), |check| (check.0)()).and_then(|()| repo.restore_kept(&conversation, &to, &what, |before| kept.map_or(Ok(()), |kept| (kept.0)(before)))),
                            None => Err(none(&found, unread.as_deref())),
                        };
                        Some(Done::Restored { key, result })
                    }
                    Job::Undo { key, back, to, what, check } => {
                        let result = match &repo {
                            Some(repo) => check.map_or(Ok(()), |check| (check.0)()).and_then(|()| repo.undo(&conversation, &back, &to, &what)),
                            None => Err(none(&found, unread.as_deref())),
                        };
                        Some(Done::Restored { key, result })
                    }
                })();
                if too_many.get() {
                    let _ = found.set(TOO_MANY.to_owned());
                    repo = None;
                }
                // Taken back: kept again before that is told, while nothing
                // else is sent.
                if taking_back
                    && matches!(done, Some(Done::Restored { result: Ok(_), .. }))
                    && let Some(repo) = repo.as_ref()
                {
                    quiet = quietly(repo, "after taking files back");
                }
                if tell.send(done.unwrap_or(Done::Nothing)).is_err() {
                    return;
                }
            }
        });
        // No checkpoint is made without its thread: said, as for a folder
        // that keeps none.
        if let Err(e) = spawned {
            let _ = off.set(format!("Moonship could not start keeping its files ({e})."));
        }
        Turns { jobs, done, owed: 0, off }
    }

    /// Why this conversation keeps no checkpoints though its folder is in
    /// Git, once that is known.
    pub fn off(&self) -> Option<&str> {
        self.off.get().map(String::as_str)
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
        self.ask(Job::Began { turn: turn.to_owned(), start, seen: std::time::SystemTime::now() });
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

    /// Takes the files back to tree `to`, once `check` holds; told as
    /// `Done::Restored` with `key`.
    pub fn restore(&mut self, key: &str, to: &str, what: &str, check: Option<Check>) {
        self.ask(Job::Restore { key: key.to_owned(), to: to.to_owned(), what: what.to_owned(), check, kept: None });
    }

    /// As `restore`, once `kept` was told which checkpoint has the files as
    /// they are.
    pub fn restore_kept(&mut self, key: &str, to: &str, what: &str, check: Option<Check>, kept: Kept) {
        self.ask(Job::Restore { key: key.to_owned(), to: to.to_owned(), what: what.to_owned(), check, kept: Some(kept) });
    }

    /// Undoes a going back that took the files from tree `back` to tree
    /// `to`, once `check` holds; told as `Done::Restored` with `key`.
    pub fn undo(&mut self, key: &str, back: &str, to: &str, what: &str, check: Option<Check>) {
        self.ask(Job::Undo { key: key.to_owned(), back: back.to_owned(), to: to.to_owned(), what: what.to_owned(), check });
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
                    all.push(done);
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

/// Why files cannot be taken back where there are no checkpoints: also
/// where the repository's settings cannot be read now.
fn none(off: &OnceLock<String>, unread: Option<&str>) -> String {
    match (off.get(), unread) {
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
    use crate::chat::checkpoint::tests::Lab;

    /// What the thread did, once it did `count` things, within half a minute;
    /// the files kept ahead of a message not counted.
    fn wait(turns: &mut Turns, count: usize) -> Vec<Done> {
        let mut all = Vec::new();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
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
        let [Done::Unrecorded { turn, why, end: false }] = &wait(&mut turns, 1)[..] else { panic!("not told") };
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
        let [Done::Unrecorded { turn, why, end: false }] = &wait(&mut turns, 1)[..] else { panic!("not told") };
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
        assert_eq!((turn.as_str(), *counts), ("t1", Some((2, 2, 1))));
        assert!(ended.str("after").is_some_and(|after| after != before) && ended.get("base").is_none());
        turns.restore("k1", &before, "back", None);
        let [Done::Restored { key, result: Ok(restored) }] = &wait(&mut turns, 1)[..] else { panic!("not restored") };
        assert_eq!((key.as_str(), restored.changed), ("k1", 2));
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
        assert!(lab.read("src/new.rs").is_none());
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
