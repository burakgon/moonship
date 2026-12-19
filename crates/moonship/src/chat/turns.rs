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
/// began with no message from here, has no checkpoint of before it: one
/// made while the agent works may hold its first changes, which taking the
/// turn back could then not undo.
pub const NOT_YET: &str = "its files were not yet kept when it began.";

/// What must hold before files are written, asked on the thread, as it
/// may wait: why they are not, if they are not to be.
pub struct Check(pub Box<dyn FnOnce() -> Result<(), String> + Send>);

impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Check")
    }
}

/// What the thread is asked.
#[derive(Debug)]
enum Job {
    /// The files as they are before a message goes that begins a turn.
    Ahead,
    /// Turn `turn` began; `kept_first`: the files kept ahead of its message
    /// were kept before the message went, so the agent changed nothing yet.
    Began { turn: String, kept_first: bool },
    Ended { turn: String, checkpoint: J, began: f64 },
    /// Files back to tree `to`, for the request `key`.
    Restore { key: String, to: String, what: String, check: Option<Check> },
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
            let mut repo = refused.is_none().then(|| Repo::of(&folder)).flatten().filter(|repo| match repo.keeps(home.as_deref()) {
                Ok(()) => true,
                Err(why) => {
                    let _ = found.set(why);
                    false
                }
            });
            let mut began: std::collections::HashMap<String, (Taken, u64)> = std::collections::HashMap::new();
            let mut ahead: Option<(Taken, std::time::Instant)> = None;
            // Why the files could not be kept ahead of the last message.
            let mut ahead_failed: Option<String> = None;
            // The last turn's new files were too many or too large to keep.
            let mut unkept = false;
            // A repository too large to list at every message: no more
            // checkpoints are tried.
            let too_many = std::cell::Cell::new(false);
            let take = |repo: &Repo, what: &str| {
                repo.take(&conversation, what).inspect_err(|why| too_many.set(why == TOO_MANY))
            };
            // A checkpoint that could not be made is told, but where the
            // repository is too large for any: that is told once, as such.
            let unrecorded = |turn: String, why: String, end: bool| (why != TOO_MANY).then_some(Done::Unrecorded { turn, why, end });
            for job in asked {
                let done = (|| match job {
                    Job::Ahead => {
                        let start = std::time::Instant::now();
                        (ahead, ahead_failed) = match repo.as_ref().map(|repo| take(repo, "before a message")) {
                            Some(Ok(taken)) => (Some((taken, start)), None),
                            Some(Err(why)) => (None, Some(why)),
                            None => (None, None),
                        };
                        Some(Done::Ahead { slow: start.elapsed() > AHEAD_MOST })
                    }
                    Job::Began { turn, kept_first } => {
                        repo.as_ref()?;
                        // Only as kept before its message went: one kept now
                        // may hold what the agent already changed.
                        let kept = ahead.take().filter(|(_, at)| at.elapsed() < AHEAD_KEPT).map(|(taken, _)| taken);
                        let failed = ahead_failed.take();
                        let taken = match kept {
                            Some(taken) if kept_first => taken,
                            _ => return unrecorded(turn, failed.unwrap_or_else(|| NOT_YET.to_owned()), false),
                        };
                        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                        let checkpoint = told(&taken, "before", "head");
                        began.insert(turn.clone(), (taken, at));
                        Some(Done::Turn { turn, checkpoint, counts: None, unkept: false })
                    }
                    Job::Ended { turn, checkpoint, began: began_ms } => {
                        let repo = repo.as_ref()?;
                        let after = match take(repo, &format!("turn {turn} ended")) {
                            Ok(after) => after,
                            Err(why) => return unrecorded(turn, why, true),
                        };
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
                    Job::Restore { key, to, what, check } => {
                        let result = match &repo {
                            Some(repo) => check.map_or(Ok(()), |check| (check.0)()).and_then(|()| repo.restore(&conversation, &to, &what)),
                            None => Err(none(&found)),
                        };
                        Some(Done::Restored { key, result })
                    }
                    Job::Undo { key, back, to, what, check } => {
                        let result = match &repo {
                            Some(repo) => check.map_or(Ok(()), |check| (check.0)()).and_then(|()| repo.undo(&conversation, &back, &to, &what)),
                            None => Err(none(&found)),
                        };
                        Some(Done::Restored { key, result })
                    }
                })();
                if too_many.get() {
                    let _ = found.set(TOO_MANY.to_owned());
                    repo = None;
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

    /// Turn `turn` began; `kept_first`: as the files kept ahead of its
    /// message were, before the message went.
    pub fn began(&mut self, turn: &str, kept_first: bool) {
        self.ask(Job::Began { turn: turn.to_owned(), kept_first });
    }

    /// The files kept ahead of a message, and turn `turn` begun by it once
    /// they were: as a message that waited for them.
    #[cfg(test)]
    pub fn began_as_kept(&mut self, turn: &str) {
        self.ahead();
        self.began(turn, true);
    }

    pub fn ended(&mut self, turn: &str, checkpoint: J, began: f64) {
        self.ask(Job::Ended { turn: turn.to_owned(), checkpoint, began });
    }

    /// Takes the files back to tree `to`, once `check` holds; told as
    /// `Done::Restored` with `key`.
    pub fn restore(&mut self, key: &str, to: &str, what: &str, check: Option<Check>) {
        self.ask(Job::Restore { key: key.to_owned(), to: to.to_owned(), what: what.to_owned(), check });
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

/// Why files cannot be taken back where there are no checkpoints.
fn none(off: &OnceLock<String>) -> String {
    match off.get() {
        Some(why) => format!("This conversation keeps no checkpoints of its files. {why}"),
        None => "This folder is not in a Git repository, so it has no checkpoints.".into(),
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
    fn a_turn_whose_files_were_not_kept_before_its_message_went_has_no_checkpoint_of_before_it() {
        let lab = Lab::new("late");
        let mut turns = Turns::new("c51", lab.dir.to_str().unwrap());
        // Kept ahead, but the message went before they were.
        turns.ahead();
        turns.began("t1", false);
        let [Done::Unrecorded { turn, why, end: false }] = &wait(&mut turns, 1)[..] else { panic!("not told") };
        assert_eq!((turn.as_str(), why.as_str()), ("t1", NOT_YET));
        // A turn that began with no message from here: the same.
        turns.began("t2", true);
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
        turns.began("t1", false);
        turns.ended("t1", J::Null, 0.0);
        turns.restore("k", "0000000000000000000000000000000000000000", "back", None);
        let done = wait(&mut turns, 3);
        assert!(matches!(done[..], [Done::Nothing, Done::Nothing, Done::Restored { result: Err(_), .. }]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
