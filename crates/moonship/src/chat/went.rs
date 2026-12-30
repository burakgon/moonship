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
//!
//! An agent that goes back within one conversation keeps its name: then both
//! names are one, and its own record says where it stands
//! ([`super::drive::Driver::went_back`]).

use super::js::J;
use super::several::Place;
use super::turns::Way;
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
    /// The turn before it, the last of what was gone back to: none where it
    /// was the first message.
    pub previous: Option<String>,
    /// Where the files went back too: how, in each repository.
    pub files: Vec<Trees>,
    /// The going back that Undo undid as this one began. Both are kept by
    /// the name of the conversation they left the agent's program with, so
    /// that this one has it, for where it is cut short.
    pub first: Option<Box<Went>>,
}

/// The files of a repository that went back.
#[derive(Debug, Clone, PartialEq)]
pub struct Trees {
    /// Where the project has several.
    pub place: Option<Place>,
    /// The checkpoint of them right before, and the one they went back to.
    pub before: String,
    pub back: String,
}

impl Trees {
    fn json(&self) -> J {
        self.place.as_ref().map_or_else(J::obj, Place::json).with("before", self.before.as_str()).with("back", self.back.as_str())
    }

    fn of(told: &J) -> Option<Trees> {
        Some(Trees { place: Place::of(told), before: told.str("before")?.to_owned(), back: told.str("back")?.to_owned() })
    }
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
    /// How the files come back, each where it is still as this left it.
    pub fn again(&self) -> Vec<Way> {
        self.files.iter().map(|one| Way { place: one.place.clone(), to: one.before.clone(), from: Some(one.back.clone()), works: Vec::new() }).collect()
    }

    fn json(&self, there: bool) -> J {
        let mut told = J::obj().with("from", self.from.as_str()).with("message", self.message.clone()).with("pid", f64::from(std::process::id())).with("there", there);
        if let Some(to) = &self.to {
            told.set("to", to.as_str());
        }
        if let Some(previous) = &self.previous {
            told.set("previous", previous.as_str());
        }
        if let Some((files, others)) = self.files.split_first() {
            let mut files = files.json();
            if !others.is_empty() {
                files.set("others", J::Arr(others.iter().map(Trees::json).collect()));
            }
            told.set("files", files);
        }
        if let Some(first) = &self.first {
            told.set("first", first.json(true));
        }
        told
    }

    /// As `json` has it.
    fn of(told: &J) -> Option<Went> {
        let files = told.get("files").into_iter().flat_map(|files| std::iter::once(files).chain(files.arr("others"))).filter_map(Trees::of).collect();
        let first = told.get("first").and_then(Went::of).map(Box::new);
        Some(Went { from: told.str("from")?.to_owned(), to: told.str("to").map(str::to_owned), message: told.get("message")?.clone(), previous: told.str("previous").map(str::to_owned), files, first })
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
        if self.from != to {
            forget(agent, &self.from);
            super::left::note(agent, &self.from, to);
        }
        Ok(())
    }

    /// The agent's program did not open it in time: should it still, the
    /// next reader of the copy has the way back. The files are as they were.
    pub fn late(&self, agent: &str) {
        self.over(agent);
        if self.to.as_ref().is_some_and(|to| *to != self.from) {
            let _ = Went { files: Vec::new(), ..self.clone() }.copied(agent);
        }
    }

    /// It was cut short: what is kept is the way back of the one before it
    /// again, if there was one, and that of the copy, should it open yet.
    pub fn cut(&self, agent: &str) {
        self.late(agent);
        if let Some(first) = &self.first {
            let _ = first.there(agent);
        }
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
/// while the program that keeps it is still at it. Where the agent's own
/// record says whether it stands at a going back that nothing followed
/// (`stands`), that is so, whatever was kept last.
pub fn found(agent: &str, session: &str, stands: Option<bool>) -> Option<Found> {
    let text = std::fs::read_to_string(unsent::place("back", agent, session)?).ok()?;
    let told = J::parse(&text)?;
    let went = Went::of(&told)?;
    if told.flag("there") && stands.is_none() {
        return Some(Found::There(went));
    }
    let writer = told.num("pid").and_then(|pid| crate::sys::Pid::try_from(pid as i64).ok()).filter(|pid| *pid != std::process::id() as crate::sys::Pid);
    if writer.is_some_and(|pid| crate::sys::process(pid).is_some() && super::host::moonship(pid)) {
        return None;
    }
    match stands {
        Some(true) => Some(Found::There(Went { to: Some(session.to_owned()), ..went })),
        // A message went since, typed in the Terminal while nobody read it,
        // or it never went back; the files say which of the two.
        Some(false) if told.flag("there") || went.files.is_empty() => {
            went.over(agent);
            None
        }
        // Opened, and stopped before that was kept.
        None if went.to.as_deref() == Some(session) => Some(Found::There(went)),
        _ => Some(Found::Cut(went)),
    }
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
        let mut went = Went { from: old.clone(), to: None, message, previous: Some("t-1".into()), files: trees(&[None]), first: None };
        assert_eq!(found("codex", &old, None), None);
        // Stopped before the copy, or before the agent opened it: the old
        // one is what it shows, and the files are known.
        went.begins("codex").unwrap();
        assert_eq!(found("codex", &old, None), Some(Found::Cut(went.clone())));
        went.to = Some(new.clone());
        went.copied("codex").unwrap();
        assert!(matches!(found("codex", &old, None), Some(Found::Cut(_))));
        // Stopped as the agent had opened it: Undo is there.
        assert_eq!(found("codex", &new, None), Some(Found::There(went.clone())));
        went.there("codex").unwrap();
        assert_eq!((found("codex", &old, None), found("codex", &new, None)), (None, Some(Found::There(went.clone()))));
        // Another agent's conversation of that name is not it.
        assert_eq!(found("pi", &new, None), None);
        went.over("codex");
        assert_eq!(found("codex", &new, None), None);
        // Not opened in time, and then after all.
        went.begins("codex").unwrap();
        went.copied("codex").unwrap();
        went.late("codex");
        let as_it_is = Went { files: Vec::new(), ..went.clone() };
        assert_eq!((found("codex", &old, None), found("codex", &new, None)), (None, Some(Found::There(as_it_is))));
        went.over("codex");
        // A name that leads elsewhere is none.
        assert_eq!(found("codex", "../../etc", None), None);
    }

    /// The files of `places` as they went back.
    fn trees(places: &[Option<Place>]) -> Vec<Trees> {
        places.iter().map(|place| Trees { place: place.clone(), before: "aa".into(), back: "bb".into() }).collect()
    }

    /// The first repository's stand where an earlier version looks for the
    /// files of the one it knows.
    #[test]
    fn what_went_back_in_several_repositories_is_kept_of_each() {
        use crate::chat::several::tests::place;
        let session = format!("several-{}", std::process::id());
        let kept = |files: Vec<Trees>| {
            let went = Went { from: session.clone(), to: None, message: J::obj().with("id", "u-1"), previous: None, files, first: None };
            went.begins("codex").unwrap();
            assert_eq!(found("codex", &session, None), Some(Found::Cut(went.clone())));
            let text = std::fs::read_to_string(unsent::place("back", "codex", &session).unwrap()).unwrap();
            went.over("codex");
            J::parse(&text).unwrap().get("files").map(J::text)
        };
        let of = |name: &str| Some(place(name, name, &std::path::Path::new("/dev").join(name)));
        assert_eq!(kept(Vec::new()), None);
        assert_eq!(kept(trees(&[None])).unwrap(), r#"{"before":"aa","back":"bb"}"#);
        let first = r#""id":"web","name":"web","folder":"/dev/web","before":"aa","back":"bb""#;
        assert_eq!(kept(trees(&[of("web")])).unwrap(), format!("{{{first}}}"));
        let second = first.replace("web", "server");
        assert_eq!(kept(trees(&[of("web"), of("server")])).unwrap(), format!(r#"{{{first},"others":[{{{second}}}]}}"#));
    }

    /// An agent that goes back within one conversation: its own record says
    /// where it stands, and what is kept says what Undo needs.
    #[test]
    fn a_going_back_within_one_conversation_keeps_its_way_back_and_goes_by_the_agents_own_record() {
        let one = format!("one-{}", std::process::id());
        let mut went = Went { from: one.clone(), to: None, message: J::obj().with("id", "u-1").with("text", "fix the tests"), previous: None, files: Vec::new(), first: None };
        let there = Went { to: Some(one.clone()), ..went.clone() };
        // Stopped as it had gone back, before that was kept.
        went.begins("pi").unwrap();
        assert_eq!(found("pi", &one, Some(true)), Some(Found::There(there.clone())));
        // Stopped before it had: nothing was changed, and nothing is said.
        assert_eq!((found("pi", &one, Some(false)), found("pi", &one, None)), (None, None));
        // Its files had gone back, and it had not.
        went.files = trees(&[None]);
        went.begins("pi").unwrap();
        assert_eq!(found("pi", &one, Some(false)), Some(Found::Cut(went.clone())));
        // Kept under its one name.
        went.to = Some(one.clone());
        went.there("pi").unwrap();
        assert_eq!(found("pi", &one, Some(true)), Some(Found::There(went.clone())));
        // A message was typed in the Terminal since.
        assert_eq!((found("pi", &one, Some(false)), found("pi", &one, Some(true))), (None, None));
    }

    /// While the program that goes back is still at it, another reader of
    /// the same conversation says nothing of it.
    #[test]
    fn a_going_back_under_way_elsewhere_is_not_told_as_cut_short() {
        let old = format!("busy-{}", std::process::id());
        let went = Went { from: old.clone(), to: None, message: J::obj().with("id", "u-1"), previous: None, files: Vec::new(), first: None };
        went.begins("codex").unwrap();
        let path = unsent::place("back", "codex", &old).unwrap();
        let by = |pid: i64| {
            let told = J::parse(&std::fs::read_to_string(&path).unwrap()).unwrap().with("pid", pid as f64);
            std::fs::write(&path, told.text()).unwrap();
        };
        // A process that runs and is no Moonship has its number by chance.
        by(1);
        assert!(matches!(found("codex", &old, None), Some(Found::Cut(_))));
        by(i64::from(i32::MAX));
        assert!(matches!(found("codex", &old, None), Some(Found::Cut(_))));
        went.over("codex");
    }
}
