//! A chat begun as a copy of another of this computer, up to the end of a
//! turn (0.29): a fork, in the same workspace or in one of its own, a side
//! question beside it, or another agent continuing it. What was said comes
//! in as it was; the agent makes its own copy of its conversation as the
//! first message is taken, or, for another agent, gets a brief of it with
//! that message.

use super::checkpoint::Repo;
use super::drive::back::Fork;
use super::js::J;
use super::talk::{self, Copied, Talk};

pub struct Copy {
    copied: Copied,
    /// As the head keeps it: `{"chat","at","as","agent","name"}`.
    from: J,
    pub fork: Option<Fork>,
    /// What another agent is told with the first message.
    carry: Option<String>,
    /// The branch of a workspace of its own.
    branch: Option<String>,
    /// Words its field begins with, unsent: told in the hello until the
    /// first message goes.
    pub draft: Option<String>,
    /// What it is called, after the conversation it comes from.
    title: String,
}

impl Copy {
    pub fn side(&self) -> bool {
        self.from.str("as") == Some("side")
    }

    /// Into the head of the new chat.
    pub fn mark(&self, head: &mut J) {
        head.set("from", self.from.clone());
        if let Some(fork) = &self.fork {
            head.set("fork", fork.json());
        }
        if let Some(carry) = &self.carry {
            head.set(talk::CARRY, carry.as_str());
        }
        if let Some(draft) = &self.draft {
            head.set("draft", draft.as_str());
        }
        head.set("title", self.title.as_str());
    }

    /// What was said, into the new chat, and a note of where it came from.
    pub fn into(self, talk: &mut Talk) {
        let name = self.from.str("name").unwrap_or("the agent").to_owned();
        let text = match (self.from.str("as"), &self.branch) {
            (Some("side"), _) => "A side question: what is said here does not go into the conversation beside it.".to_owned(),
            (Some("continue"), _) => format!("Continues a conversation with {name}. What was said there goes along with your first message here."),
            (_, Some(branch)) => format!("Forked from a conversation with {name} after this answer, into a workspace of its own on branch {branch}, with the files as they were then. What is said here does not go there."),
            _ => format!("Forked from a conversation with {name} after this answer. What is said here does not go there."),
        };
        talk.import(self.copied.items);
        // The chat it continues says so too, where it is open.
        if self.from.str("as") == Some("continue")
            && let (Some(from), Some(chat)) = (self.from.str("chat"), talk.head.str("chat"))
        {
            tell_continued(from.to_owned(), chat.to_owned());
        }
        let id = format!("from-{}", talk.new_id());
        talk.import(vec![J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text)]);
    }
}

/// Tells chat `from`, where it is open on this computer, that chat `chat`
/// continues it: on a thread of its own, for a chat that answers late.
fn tell_continued(from: String, chat: String) {
    if cfg!(test) {
        return;
    }
    let _ = std::thread::Builder::new().name("continued".into()).spawn(move || {
        if let Ok(mut line) = super::connect(&from, 0) {
            let _ = line.ask(J::obj().with("do", "continued").with("chat", chat));
        }
    });
}

/// The copy of chat `from` up to item `at` a new chat with `agent` begins
/// as: `chat` is the new chat's id. A fork into a workspace of its own makes
/// the workspace and moves `folder` there.
pub fn of(from: &str, at: &str, kind: Option<&str>, agent: &str, chat: &str, folder: &mut String) -> Result<Option<Copy>, String> {
    let copied = talk::up_to(from, at)?;
    let theirs = copied.head.str("agent").unwrap_or_default().to_owned();
    let name = copied.head.str("name").unwrap_or(&theirs).to_owned();
    let kind = kind.unwrap_or("fork");
    if kind != "continue" && theirs != agent {
        return Err("A fork goes on with the same agent: continue with another agent instead.".into());
    }
    let session = copied.head.str("session").unwrap_or_default().to_owned();
    let fork = match (kind, agent) {
        ("continue", _) => None,
        (_, "claude") => {
            if !crate::resume::uuid(&session) {
                return Err("That conversation has not begun at Claude Code yet.".into());
            }
            let next = copied.next.as_deref().map(super::drive::claude::uuid_of);
            let at = super::drive::back::claude_after(&session, next.as_deref()).ok_or("Claude Code has no record of that answer on this computer.")?;
            Some(Fork { from: session, at: Some(at) })
        }
        (_, "codex") => {
            if session.is_empty() {
                return Err("That conversation has not begun at Codex yet.".into());
            }
            let turn = copied.turn.strip_prefix("t-").ok_or("Codex has no record of that turn.")?.to_owned();
            Some(Fork { from: session, at: Some(turn) })
        }
        _ => return Err(format!("{name} cannot fork a conversation.")),
    };
    let place = copied.head.str("folder").unwrap_or(folder.as_str()).to_owned();
    let carry = (kind == "continue").then(|| super::brief::brief(&name, &place, &copied.items));
    let mut branch = None;
    if kind == "own" {
        let (made, named) = own_workspace(from, &copied, &place, chat)?;
        *folder = made;
        branch = Some(named);
    } else if !place.is_empty() && std::path::Path::new(&place).is_dir() {
        // The same workspace as the conversation it comes from.
        *folder = place;
    }
    let record = J::obj().with("chat", from).with("at", at).with("as", kind).with("agent", theirs.as_str()).with("name", name.as_str());
    // Its row tells it from the conversation it comes from.
    let was = copied.head.str("title").map(str::to_owned).or_else(|| {
        copied.items.iter().filter(|i| i.str("kind") == Some("user")).find_map(|i| crate::conversations::titled(i.str("text")?))
    });
    let title = match (kind, was) {
        ("side", _) => "Side question".to_owned(),
        ("continue", Some(was)) => format!("Continued: {was}"),
        ("continue", None) => format!("Continued from {name}"),
        (_, Some(was)) => format!("Fork of {was}"),
        (_, None) => format!("Fork of a conversation with {name}"),
    };
    let title: String = title.chars().take(120).collect();
    Ok(Some(Copy { copied, from: record, fork, carry, branch, draft: None, title }))
}

/// A workspace of its own for a fork of chat `from`: a work tree on a new
/// branch at the commit of the end of its turn, with its files as the
/// checkpoint kept them then. Its folder and branch.
fn own_workspace(from: &str, copied: &Copied, place: &str, chat: &str) -> Result<(String, String), String> {
    let repo = Repo::of(std::path::Path::new(place)).ok_or("That conversation's folder is not in a Git repository.")?;
    let turn = copied.items.iter().find(|i| i.str("id") == Some(copied.turn.as_str())).ok_or("That turn is not kept.")?;
    let checkpoint = turn.get(talk::CHECKPOINT).ok_or("That turn has no checkpoint of its files.")?;
    let tree = checkpoint.str("after").ok_or("That turn has no checkpoint of its files.")?;
    let head = checkpoint.str("then").ok_or("The repository had no commit at that turn, so a branch cannot begin there.")?;
    let label = format!("fork-{}", chat.get(..8).unwrap_or(chat));
    let target = repo.own_place(&label)?;
    let branch = format!("ms/{label}");
    let inside = repo.branch_at(from, &target, &branch, head, tree)?;
    std::env::set_current_dir(&inside).map_err(|e| format!("The new workspace could not be opened ({e})."))?;
    Ok((inside.display().to_string(), branch))
}
