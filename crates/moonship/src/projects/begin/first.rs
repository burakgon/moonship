//! The first lines of a chat in something new: what was made for it or came
//! into the list, before all that is said there. Whoever made it says so to
//! the Core, which hands it to the chat that it opens next for the same
//! connection; a chat of a project that was there says nothing (0.50).
use super::super::{exchange, tools};
use super::order::{Kind, Order};
use super::record::Record;
use crate::chat::js::J;
use std::os::unix::net::UnixStream;
use std::path::Path;

/// Where they stand, as a time before any other: a branch comes after the
/// folder it is of, and after all that is said of a clone.
const FOLDER: f64 = 0.25;
const BRANCH: f64 = 0.875;

/// What a new branch began from, as a person calls it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum From {
    Branch(String),
    Pull(u64),
}

/// The words of it whole, and what they are made of beside them by their name.
fn note(of: &str, at: f64, text: String, parts: J) -> J {
    J::obj().with("id", of).with("kind", "note").with("at", at).with("turn", J::Null).with("tone", "plain").with("text", text).with("of", of).with(of, parts)
}

/// That of a chat in the project that `order` made or brought into the list.
pub(super) fn of(record: &Record, order: &Order) -> Option<J> {
    let folder = tools::tilde(Path::new(record.str("folder")));
    let parts = J::obj().with("folder", record.str("folder"));
    match order.kind {
        Kind::New => {
            let git = record.flag("git");
            let text = if git { format!("Made {folder}, with Git") } else { format!("Made {folder}, without Git") };
            Some(note("made", FOLDER, text, parts.with("git", git)))
        }
        Kind::Add if record.flag("added") => Some(note("added", FOLDER, format!("Added {folder} to your projects"), parts)),
        _ => None,
    }
}

/// That of a chat without a project.
pub(in crate::projects) fn at(folder: &str) -> J {
    let called = tools::tilde(Path::new(folder));
    note("place", FOLDER, format!("In {called}, without a project"), J::obj().with("folder", folder))
}

/// That of a chat in the new branch `name`, whose files are in `folder`.
pub(crate) fn branch(name: &str, folder: &str, from: Option<&From>) -> J {
    let parts = J::obj().with("name", name).with("folder", folder);
    let (text, parts) = match from {
        Some(From::Branch(base)) => (format!("Made {name} from {base}, in a folder of its own"), parts.with("from", base.as_str())),
        Some(From::Pull(number)) => (format!("Made {name} from pull request #{number}, in a folder of its own"), parts.with("pull", *number)),
        None => (format!("Made {name}, in a folder of its own"), parts),
    };
    note("branch", BRANCH, text, parts)
}

/// Has what `agent` starts say it, where that is a chat. A Core of before
/// knows of none of it, and opens the chat all the same.
pub(crate) fn says(core: &mut UnixStream, agent: &str, note: &J) {
    if agent.starts_with("chat:") {
        let _ = exchange(core, false, &["begin-says", &note.text()]);
    }
}

/// One as the program of a chat is given it.
pub(crate) fn given(text: &str) -> Option<J> {
    J::parse(text).filter(|note| note.str("kind") == Some("note") && note.str("tone") == Some("plain"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_branch_says_what_it_began_from_as_a_person_calls_it() {
        let says = |from: Option<&From>| branch("ms/login", "/w/orbit/login", from).str("text").unwrap().to_owned();
        assert_eq!(says(Some(&From::Branch("main".into()))), "Made ms/login from main, in a folder of its own");
        assert_eq!(says(Some(&From::Pull(812))), "Made ms/login from pull request #812, in a folder of its own");
        assert_eq!(says(None), "Made ms/login, in a folder of its own");
        // Its parts are beside it, and nothing else is taken for one.
        let told = branch("ms/login", "/w/orbit/login", Some(&From::Pull(812)));
        assert_eq!(told.get("branch").map(J::text).as_deref(), Some(r#"{"name":"ms/login","folder":"/w/orbit/login","pull":812}"#));
        assert_eq!(given(&told.text()).as_ref().map(J::text), Some(told.text()));
        assert!(given(r#"{"id":"u1","kind":"user","text":"Fix it"}"#).is_none() && given("In ~").is_none());
    }
}
