//! A going back in a conversation that goes on in its Terminal, kept past
//! the program that reads it, which keeps nothing of its own and ends a
//! minute after the last window or phone left.
//!
//! `<state>/chats/back/<agent>-<session>.json`, written before anything is
//! changed: under the name of the conversation gone back in, and under the
//! copy's as well before the agent's program is asked to open it. Whoever
//! reads one of the two next so knows what happened, wherever it stopped: a
//! reader of the copy shows the note with Undo; one of the old conversation,
//! that going back was cut short. It goes as a message goes, as Undo is
//! done, and after thirty days.

use super::js::J;
use super::unsent;

/// One going back.
#[derive(Debug, Clone, PartialEq)]
pub struct Went {
    /// The conversation gone back in, which stays whole.
    pub from: String,
    /// The copy up to before the message, once there is one.
    pub to: Option<String>,
    /// The message gone back to, as its item was.
    pub message: J,
    /// Where the files went back too: the checkpoint of them right before,
    /// and the one they went back to.
    pub files: Option<(String, String)>,
}

/// What a reader finds of the conversation it begins to read.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// It is the copy of a going back, which Undo undoes.
    There(Went),
    /// Going back in it was cut short: the files may have gone back, and
    /// the agent's program shows the conversation as it was.
    Cut(Went),
}

impl Went {
    fn json(&self, there: bool) -> J {
        let mut told = J::obj().with("from", self.from.as_str()).with("message", self.message.clone()).with("pid", f64::from(std::process::id())).with("there", there);
        if let Some(to) = &self.to {
            told.set("to", to.as_str());
        }
        if let Some((before, back)) = &self.files {
            told.set("files", J::obj().with("before", before.as_str()).with("back", back.as_str()));
        }
        told
    }

    /// Before anything is changed: the next reader of the old conversation
    /// then knows of it. Where it cannot be kept, nothing is begun.
    pub fn begins(&self, agent: &str) -> Result<(), String> {
        let path = unsent::place("back", agent, &self.from).ok_or("this conversation has no name to keep it by")?;
        unsent::write(&path, &self.json(false).text())
    }

    /// The copy is made: kept under its name too, before the agent's
    /// program is asked to open it.
    pub fn copied(&self, agent: &str) -> Result<(), String> {
        let to = self.to.as_deref().ok_or("there is no copy")?;
        let path = unsent::place("back", agent, to).ok_or("the copy has no name to keep it by")?;
        unsent::write(&path, &self.json(false).text())
    }

    /// The agent's program shows the copy: what is kept is the way back.
    pub fn there(&self, agent: &str) -> Result<(), String> {
        let to = self.to.as_deref().ok_or("there is no copy")?;
        let path = unsent::place("back", agent, to).ok_or("the copy has no name to keep it by")?;
        unsent::write(&path, &self.json(true).text())?;
        forget(agent, &self.from);
        Ok(())
    }

    /// It did not happen, is undone, or a message went since.
    pub fn over(&self, agent: &str) {
        forget(agent, &self.from);
        if let Some(to) = &self.to {
            forget(agent, to);
        }
    }
}

fn forget(agent: &str, session: &str) {
    if let Some(path) = unsent::place("back", agent, session) {
        let _ = std::fs::remove_file(path);
    }
}

/// What is kept of `session`, for a reader that begins to read it: nothing
/// while the program that keeps it is still at it.
pub fn found(agent: &str, session: &str) -> Option<Found> {
    let text = std::fs::read_to_string(unsent::place("back", agent, session)?).ok()?;
    let told = J::parse(&text)?;
    let files = told.get("files").and_then(|files| Some((files.str("before")?.to_owned(), files.str("back")?.to_owned())));
    let went = Went { from: told.str("from")?.to_owned(), to: told.str("to").map(str::to_owned), message: told.get("message")?.clone(), files };
    if told.flag("there") {
        return Some(Found::There(went));
    }
    let writer = told.num("pid").and_then(|pid| crate::sys::Pid::try_from(pid as i64).ok()).filter(|pid| *pid != std::process::id() as crate::sys::Pid);
    if writer.is_some_and(|pid| crate::sys::process(pid).is_some() && super::host::moonship(pid)) {
        return None;
    }
    // Opened, and stopped before that was kept.
    Some(if went.to.as_deref() == Some(session) { Found::There(went) } else { Found::Cut(went) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever moment Moonship stops at, the next reader of the
    /// conversation the agent's program shows is told the truth of it.
    #[test]
    fn what_a_going_back_left_is_told_to_the_next_reader_wherever_it_stopped() {
        let (old, new) = (format!("old-{}", std::process::id()), format!("new-{}", std::process::id()));
        let message = J::obj().with("id", "u-1").with("kind", "user").with("text", "fix the tests");
        let mut went = Went { from: old.clone(), to: None, message, files: Some(("aa".into(), "bb".into())) };
        assert_eq!(found("codex", &old), None);
        // Stopped before the copy, or before the agent opened it: the old
        // one is what it shows, and the files are known.
        went.begins("codex").unwrap();
        assert_eq!(found("codex", &old), Some(Found::Cut(went.clone())));
        went.to = Some(new.clone());
        went.copied("codex").unwrap();
        assert!(matches!(found("codex", &old), Some(Found::Cut(_))));
        // Stopped as the agent had opened it: Undo is there.
        assert_eq!(found("codex", &new), Some(Found::There(went.clone())));
        went.there("codex").unwrap();
        assert_eq!((found("codex", &old), found("codex", &new)), (None, Some(Found::There(went.clone()))));
        // Another agent's conversation of that name is not it.
        assert_eq!(found("pi", &new), None);
        went.over("codex");
        assert_eq!(found("codex", &new), None);
        // A name that leads elsewhere is none.
        assert_eq!(found("codex", "../../etc"), None);
    }

    /// While the program that goes back is still at it, another reader of
    /// the same conversation says nothing of it.
    #[test]
    fn a_going_back_under_way_elsewhere_is_not_told_as_cut_short() {
        let old = format!("busy-{}", std::process::id());
        let went = Went { from: old.clone(), to: None, message: J::obj().with("id", "u-1"), files: None };
        went.begins("codex").unwrap();
        let path = unsent::place("back", "codex", &old).unwrap();
        let by = |pid: i64| {
            let told = J::parse(&std::fs::read_to_string(&path).unwrap()).unwrap().with("pid", pid as f64);
            std::fs::write(&path, told.text()).unwrap();
        };
        // A process that runs and is no Moonship has its number by chance.
        by(1);
        assert!(matches!(found("codex", &old), Some(Found::Cut(_))));
        by(i64::from(i32::MAX));
        assert!(matches!(found("codex", &old), Some(Found::Cut(_))));
        went.over("codex");
    }
}
