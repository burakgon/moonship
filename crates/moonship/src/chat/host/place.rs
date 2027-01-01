//! Where the conversation works (0.53): that its folder is gone, or that another
//! branch is checked out there than its last turn worked on. Both are said
//! before the next message goes, as long as they are so. Looked at now and
//! then while somebody has the chat open and nothing runs, on a thread of its
//! own: a folder may lie on a drive that does not answer.

use super::turning::answer;
use super::*;
use crate::chat::drive::Event;
use crate::chat::holds;
use crate::review::ship;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const EVERY: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_millis(250);

/// The notes, by their ids: one at a time.
const NO_FOLDER: &str = "no-folder";
/// Not `branch`: that one says which was made for the conversation.
const BRANCH: &str = "other-branch";

const INSIDE: &str = "Do it in a window or on a phone: nothing inside a Terminal can.";
const WORKS: &str = "It works now: stop it first.";

#[derive(Default)]
pub(super) struct Place {
    next: Option<Instant>,
    asked: Option<Receiver<Looked>>,
    works: bool,
    /// Git goes back to the branch of before: whose answer it is.
    back: Option<Back>,
}

/// Who asked to go back, by which key, and what Git comes to.
type Back = (RawFd, String, Receiver<Result<String, String>>);

/// What a look found.
#[derive(Debug, PartialEq)]
struct Looked {
    folder: String,
    there: bool,
    /// What is checked out, and whether the branch of before is there still.
    branch: Option<String>,
    before: Option<String>,
}

fn look(folder: String, worked: Option<String>) -> Looked {
    // A folder that cannot be looked into is there, and a drive that is asleep
    // comes back.
    let there = !matches!(Path::new(&folder).metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    let branch = if there { holds::branch(&folder) } else { None };
    let before = worked.filter(|worked| branch.is_some() && branch.as_ref() != Some(worked) && has(&folder, worked));
    Looked { folder, there, branch, before }
}

/// Whether Git can go back to `branch` and has a reason to: it is there, holds
/// something the one checked out now has not, and no other folder has it. In
/// the repository's own folder alone: a worktree is made for its one branch.
fn has(folder: &str, branch: &str) -> bool {
    if !Path::new(folder).ancestors().map(|at| at.join(".git")).find(|git| git.exists()).is_some_and(|git| git.is_dir()) {
        return false;
    }
    let git = crate::review::ship::programs::git(Path::new(folder)).ok();
    let told = git.and_then(|mut git| git.args(["for-each-ref", "--no-merged=HEAD", "--format=%(worktreepath)\t%(refname)", &format!("refs/heads/{branch}")]).output().ok());
    told.is_some_and(|told| String::from_utf8_lossy(&told.stdout).lines().any(|line| line == format!("\trefs/heads/{branch}")))
}

/// The note there is to be for that.
fn note(looked: &Looked) -> Option<J> {
    let note = |id: &str, tone: &str, text: String, action: &str, name: &str| {
        let action = J::obj().with("id", action).with("name", name);
        J::obj().with("id", id).with("kind", "note").with("tone", tone).with("of", id).with("text", text).with("action", action.clone()).with("actions", J::Arr(vec![action]))
    };
    if !looked.there {
        let folder = holds::homely(Path::new(&looked.folder));
        return Some(note(NO_FOLDER, "warn", format!("The folder {folder} is no longer there."), "look-again", "Look Again").with("folder", looked.folder.as_str()));
    }
    let (branch, before) = (looked.branch.as_ref()?, looked.before.as_ref()?);
    Some(note(BRANCH, "plain", format!("The folder is on {branch} now. The last turn worked on {before}."), "branch-back", "Switch Back").with("branch", branch.as_str()).with("before", before.as_str()))
}

fn switch_back(folder: &str, to: &str) -> Result<String, String> {
    // It may work in a folder within the repository.
    let top = crate::review::ship::programs::git(Path::new(folder))?.args(["rev-parse", "--show-toplevel"]).output().map_err(|e| e.to_string())?;
    let top = String::from_utf8_lossy(&top.stdout).trim_end().to_owned();
    let folder = if top.is_empty() { folder } else { top.as_str() };
    ship::switch(ship::branches(folder)?, to, false, false)
}

impl Place {
    pub(super) fn wake(&self, clients: usize) -> Option<Instant> {
        (clients > 0 || self.back.is_some()).then_some(self.next).flatten()
    }
}

impl Host {
    pub(super) fn looks_at_its_place(&mut self, now: Instant) {
        if let Some((fd, key, told)) = &self.place.back {
            let (fd, key) = (*fd, key.clone());
            let told = match told.try_recv() {
                Ok(told) => Some(told.map(|words| J::obj().with("text", words))),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("Git did not switch.".into())),
            };
            if let Some(told) = told {
                self.place.back = None;
                self.answers(Some(fd), &answer(&key, told));
                self.place.next = Some(now);
            }
        }
        let works = self.talk.working();
        if std::mem::replace(&mut self.place.works, works) != works {
            // Who sends a message has read it.
            if works {
                self.no_longer(&[BRANCH, NO_FOLDER]);
            }
            (self.place.next, self.place.asked) = (Some(now), None);
        }
        let folder = self.talk.folder().to_owned();
        let seen = !self.clients.is_empty() || self.place.back.is_some();
        if works || !seen || !folder.starts_with('/') || self.talk.leaves() {
            // Nothing is waited for: the end of its turn looks at once.
            if self.place.back.is_none() {
                self.place.next = None;
            }
            return;
        }
        if self.place.next.is_some_and(|next| now < next) {
            return;
        }
        self.place.next = Some(now + if self.place.back.is_some() { ANSWER } else { EVERY });
        match self.place.asked.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => self.place.next = Some(now + ANSWER),
            Some(Ok(looked)) => {
                self.place.asked = None;
                self.found(&looked, &folder);
            }
            Some(Err(TryRecvError::Disconnected)) => self.place.asked = None,
            None => {
                let (tells, asked) = channel();
                let worked = self.talk.last_branch();
                let looks = move || drop(tells.send(look(folder, worked)));
                if std::thread::Builder::new().name("chat-place".into()).spawn(looks).is_ok() {
                    (self.place.asked, self.place.next) = (Some(asked), Some(now + ANSWER));
                }
            }
        }
    }

    fn found(&mut self, looked: &Looked, folder: &str) {
        if looked.folder != *folder {
            return;
        }
        let note = note(looked);
        let id = note.as_ref().and_then(|note| note.str("id")).unwrap_or_default().to_owned();
        self.no_longer(&[BRANCH, NO_FOLDER].into_iter().filter(|known| *known != id).collect::<Vec<_>>());
        if let Some(note) = note.filter(|note| self.talk.item(&id).is_none_or(|item| item.str("text") != note.str("text"))) {
            // Another branch than was said: it stands at the end again.
            self.no_longer(&[&id]);
            self.talk.apply(Event::Set(note), self.driver.as_mut());
            self.settle();
        }
    }

    fn no_longer(&mut self, ids: &[&str]) {
        let gone: Vec<String> = ids.iter().filter(|id| self.talk.item(id).is_some()).map(|id| (*id).to_owned()).collect();
        if !gone.is_empty() {
            self.talk.apply(Event::Gone(gone), self.driver.as_mut());
            self.settle();
        }
    }

    /// What is pressed on one of the notes: its answer now, or none where that
    /// comes later.
    pub(super) fn placed(&mut self, fd: RawFd, value: &J, who: &Who) -> Option<Option<String>> {
        let id = value.str("id").filter(|id| [NO_FOLDER, BRANCH].contains(id) && value.str("do") == Some("act"))?.to_owned();
        let key = value.str("key").filter(|key| crate::chat::talk::valid_key(key))?;
        let now = Instant::now();
        let told = match value.str("action") {
            _ if who.inside => Err(INSIDE.to_owned()),
            Some("look-again") => {
                (self.place.next, self.place.asked) = (Some(now), None);
                Ok(true)
            }
            _ if self.talk.working() => Err(WORKS.into()),
            Some("branch-back") => self.goes_back_to_its_branch(fd, key, &id).map(|()| false),
            Some("folder") if self.driver.follows() => Err("It goes on in the Terminal: open it in the other folder there.".into()),
            Some("folder") => match value.str("folder").filter(|folder| folder.starts_with('/') && Path::new(folder).is_dir()) {
                Some(folder) => {
                    let plan = J::obj().with("folder", folder).with("from", self.talk.folder()).with(super::turning::LOST, true);
                    self.sets_out(fd, key, &J::obj().with("plan", plan), false).map(|()| false)
                }
                None => Err("Choose a folder that is there.".into()),
            },
            _ => Err("There is no such step.".into()),
        };
        Some(match told {
            Ok(false) => None,
            Ok(true) => Some(answer(key, Ok(J::obj()))),
            Err(why) => Some(answer(key, Err(why))),
        })
    }

    fn goes_back_to_its_branch(&mut self, fd: RawFd, key: &str, id: &str) -> Result<(), String> {
        let to = self.talk.item(id).and_then(|note| note.str("before").map(str::to_owned)).ok_or("It is on that branch already.")?;
        if self.place.back.is_some() {
            return Err("It switches already: a moment.".into());
        }
        let folder = self.talk.folder().to_owned();
        let (tells, told) = channel();
        let switches = move || drop(tells.send(switch_back(&folder, &to)));
        std::thread::Builder::new().name("chat-branch".into()).spawn(switches).map_err(|e| e.to_string())?;
        (self.place.back, self.place.next) = (Some((fd, key.to_owned(), told)), Some(Instant::now() + ANSWER));
        Ok(())
    }

    /// It goes on in another folder: nothing of the one before is said any more.
    pub(super) fn has_another_place(&mut self) {
        self.no_longer(&[BRANCH, NO_FOLDER]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_gone_or_on_another_branch_is_said_and_the_branch_goes_back() {
        let folder = std::env::temp_dir().join(format!("ms-place-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let place = folder.to_string_lossy().into_owned();
        let git = |args: &[&str]| {
            let fixed = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
            assert!(std::process::Command::new(crate::review::ship::which::git()).current_dir(&folder).args(fixed).args(args).output().unwrap().status.success(), "{args:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(folder.join("a"), "one").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "one"]);
        git(&["switch", "-qc", "ms/login"]);
        git(&["commit", "-qm", "two", "--allow-empty"]);
        git(&["branch", "ms/merged", "main"]);
        let looks = |worked: &str| look(place.clone(), Some(worked.into()));
        assert_eq!(note(&looks("ms/login")), None);
        git(&["switch", "-q", "main"]);
        let said = note(&looks("ms/login")).unwrap();
        assert_eq!((said.str("id"), said.str("text")), (Some("other-branch"), Some("The folder is on main now. The last turn worked on ms/login.")));
        // One that is gone or merged is no place to go back to, nor is one
        // that another folder has; and a worktree is where it is to be.
        assert_eq!((note(&looks("ms/gone")), note(&looks("ms/merged"))), (None, None));
        git(&["worktree", "add", "-q", "tree", "ms/login"]);
        assert_eq!(note(&looks("ms/login")), None);
        git(&["-C", "tree", "switch", "-q", "ms/merged"]);
        assert_eq!(note(&look(format!("{place}/tree"), Some("ms/login".into()))), None);
        switch_back(&place, "ms/login").unwrap();
        assert_eq!(note(&looks("ms/login")), None);
        std::fs::remove_dir_all(&folder).unwrap();
        let said = note(&looks("ms/login")).unwrap();
        assert_eq!((said.str("id"), said.get("action").and_then(|a| a.str("id"))), (Some("no-folder"), Some("look-again")));
        assert!(said.str("text").unwrap().ends_with(" is no longer there."));
    }
}
