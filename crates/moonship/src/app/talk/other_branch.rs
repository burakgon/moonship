//! That another branch is checked out in the project's own folder than when
//! this conversation last worked there (0.53): what it goes on with are other
//! files than it knows. Said over the field, with the way back, while that
//! branch is still there and has something of its own. One that was merged or
//! is gone is left behind as it should be, and nothing is said of it; nor
//! while an agent works in the folder, whose branch this may be.

use super::view::Talk;
use crate::app::{connection::Connection, projects::Workspace, shipping};
use std::sync::mpsc;

/// The branch a conversation was on, and the one that is checked out now.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pair {
    was: String,
    now: String,
}

/// What came of asking the computer about such a pair, or of going back.
enum Came {
    /// The key to go back with; none where nothing is to be said.
    There(Option<String>),
    Back(Result<(), String>),
}

#[derive(Default)]
pub struct OtherBranch {
    /// Looked at last, or put away by the person.
    asked: Option<Pair>,
    coming: Option<mpsc::Receiver<Came>>,
    /// What stands over the field.
    says: Option<(Pair, String)>,
    /// The workspace, for going back.
    workspace: String,
    goes: bool,
}

impl Talk {
    /// The branch this conversation's last turn ended on, once it rests.
    fn last_branch(&self) -> Option<&str> {
        if !self.conv.ready || self.working() {
            return None;
        }
        let turn = self.conv.items.iter().rev().find(|item| item.kind == "turn")?;
        turn.j.get("checkpoint")?.str("branch").filter(|branch| !branch.is_empty())
    }

    /// Looks whether the workspace this conversation is in, where `busy` says
    /// that an agent works, is on another branch now. Asks its computer once
    /// for each pair. Whether what is said changed.
    pub(super) fn follow_branch(&mut self, route: &Connection, ws: Option<&Workspace>, busy: bool) -> bool {
        let pair = ws.filter(|ws| ws.git && ws.own && !ws.temp && !ws.deletable && ws.repositories.is_empty() && !ws.branch.is_empty() && !busy);
        let pair = pair.and_then(|ws| Some((ws.id.clone(), Pair { was: self.last_branch()?.to_owned(), now: ws.branch.clone() })));
        let Some((workspace, pair)) = pair.filter(|(_, pair)| pair.was != pair.now) else {
            // It comes again if they differ again.
            self.other.asked = None;
            if !self.other.goes {
                self.other.coming = None;
            }
            return self.other.says.take().is_some();
        };
        let mut changed = false;
        match self.other.coming.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(came)) => {
                self.other.coming = None;
                changed = self.branch_came(came, &pair);
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.other.coming = None,
            Some(Err(mpsc::TryRecvError::Empty)) => return false,
            None => {}
        }
        if self.other.asked.as_ref() != Some(&pair) {
            changed |= self.other.says.take().is_some();
            self.other.asked = Some(pair.clone());
            self.other.workspace.clone_from(&workspace);
            let (route, waker, (send, coming)) = (route.clone(), self.waker.clone(), mpsc::channel());
            std::thread::spawn(move || {
                let _ = send.send(Came::There(shipping::back_to(&route, &workspace, &pair.was, &pair.now)));
                waker.wake();
            });
            self.other.coming = Some(coming);
        }
        changed
    }

    fn branch_came(&mut self, came: Came, pair: &Pair) -> bool {
        match came {
            Came::There(key) => {
                // An answer to another question is none to this one.
                self.other.says = key.filter(|_| self.other.asked.as_ref() == Some(pair)).map(|key| (pair.clone(), key));
                self.other.says.is_some()
            }
            Came::Back(done) => {
                self.other.goes = false;
                if let Err(why) = done {
                    self.composer.warning = Some(why);
                }
                true
            }
        }
    }

    /// What stands over the field.
    pub(super) fn branch_words(&self) -> Option<String> {
        let (Pair { was, now }, _) = self.other.says.as_ref()?;
        Some(format!("This conversation last worked on {was}. The project is on {now} now."))
    }

    /// Checks out the branch it was on again. What is not committed goes
    /// along; where Git cannot take it along, nothing is done, and that is
    /// said.
    pub(super) fn branch_back(&mut self) {
        let Some((pair, key)) = self.other.says.take() else { return };
        let (route, workspace, waker, (send, coming)) = (self.route.clone(), self.other.workspace.clone(), self.waker.clone(), mpsc::channel());
        std::thread::spawn(move || {
            let _ = send.send(Came::Back(shipping::goes_back(&route, &workspace, &key, &pair.was)));
            waker.wake();
        });
        (self.other.coming, self.other.goes) = (Some(coming), true);
    }

    /// It is to stay as it is: nothing more is said of these two.
    pub(super) fn branch_stays(&mut self) {
        self.other.says = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    fn talk(branch: &str) -> Talk {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("a"), true);
        let turn = format!(r#"{{"id":"t","kind":"turn","state":"done","checkpoint":{{"after":"x","branch":"{branch}"}}}}"#);
        talk.conv.items.push(super::super::model::Item::of(J::parse(&turn).unwrap(), 1).unwrap());
        talk.conv.ready = true;
        talk
    }

    #[test]
    fn another_branch_is_said_only_of_the_pair_that_was_asked_about() {
        let mut talk = talk("login-fix");
        assert_eq!(talk.last_branch(), Some("login-fix"));
        let pair = |now: &str| Pair { was: "login-fix".into(), now: now.into() };
        talk.other.asked = Some(pair("main"));
        assert!(!talk.branch_came(Came::There(None), &pair("main")) && talk.branch_words().is_none());
        assert!(!talk.branch_came(Came::There(Some("k".into())), &pair("next")) && talk.branch_words().is_none());
        assert!(talk.branch_came(Came::There(Some("k".into())), &pair("main")));
        assert_eq!(talk.branch_words().as_deref(), Some("This conversation last worked on login-fix. The project is on main now."));
        talk.branch_stays();
        assert!(talk.branch_words().is_none() && talk.other.asked == Some(pair("main")));
        // Nothing to go by any more.
        assert!(!talk.follow_branch(&Default::default(), None, false) && talk.other.asked.is_none());
    }
}
