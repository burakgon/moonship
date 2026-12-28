//! The chats had here with the agents whose own records are not read:
//! Gemini CLI, Qwen Code and every other that is a chat by ACP alone
//! (`agents::acp`), each known from the journal Moonship keeps of it, for
//! 30 days after its tab closed (`chat::journal`). What was said to one of
//! them in a Terminal is in none. And those with Antigravity, which writes
//! down only the person's words: their journals have its answers too.
use super::said::Said;
use super::{Conversation, Kept, MOST};
use crate::agents::acp::SPOKEN;
use crate::chat::journal::{self, Line};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What a journal tells of its chat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Chat {
    agent: &'static str,
    /// What its agent calls the conversation, once it has begun one.
    session: String,
    title: String,
    folder: String,
    /// The profile it was started through.
    profile: String,
}

/// What an agent that is a chat alone is called.
pub(super) fn title(agent: &str) -> Option<&'static str> {
    SPOKEN.iter().find(|spoken| spoken.program == agent).map(|spoken| spoken.title)
}

/// The agent of that name, where its chats are told from their journals.
/// The others' own records tell both sides of theirs.
pub(super) fn told(agent: &str) -> Option<&'static str> {
    ["antigravity"].into_iter().chain(SPOKEN.iter().map(|spoken| spoken.program)).find(|name| *name == agent)
}

/// What the journal at `path` tells: none of an agent that `told` does not
/// know, of one that was played, or where nothing was said yet.
fn read(path: &Path, told: fn(&str) -> Option<&'static str>) -> Option<Chat> {
    let mut chat = Chat::default();
    let mut first = None;
    let mut said = HashSet::new();
    let ours = |change: &J| change.str("agent").and_then(told).filter(|_| !change.flag("play"));
    journal::walk(path, |line, text| {
        match line {
            Line::Head(change) => {
                if chat.agent.is_empty() {
                    let Some(agent) = ours(&change) else { return false };
                    chat.agent = agent;
                }
                for (key, to) in [("session", &mut chat.session), ("title", &mut chat.title), ("folder", &mut chat.folder), ("through", &mut chat.profile)] {
                    if let Some(value) = change.str(key) {
                        value.clone_into(to);
                    }
                }
            }
            Line::Item { id, kind, .. } => match kind.as_str() {
                "gone" => drop(said.remove(&id)),
                "user" | "text" => {
                    if kind == "user" && first.is_none() {
                        first = J::parse(text).and_then(|item| super::titled(item.str("text")?));
                    }
                    said.insert(id);
                }
                _ => {}
            },
        }
        true
    })
    .ok()?;
    if said.is_empty() || !chat.folder.starts_with('/') {
        return None;
    }
    chat.title = super::titled(&chat.title).or(first).unwrap_or_else(|| format!("A chat with {}", super::title(chat.agent)));
    Some(chat)
}

/// The conversation chat `id` is, as its journal at `path` tells it.
fn conversation(id: &str, chat: Chat, path: PathBuf, used: u64) -> Conversation {
    Conversation { agent: chat.agent, id: id.to_owned(), title: chat.title, folder: chat.folder, used, branch: String::new(), running: false, profile: chat.profile, file: PathBuf::new(), journal: Some(path) }
}

/// Adds the chats kept in `folders`: one of its own for each that no agent
/// lists itself, at most the newest `MOST` of each agent, and to one that
/// Antigravity lists its journal.
pub(super) fn join(all: &mut Vec<Conversation>, folders: &[PathBuf], memo: &mut Kept<Chat>) {
    let mut files: Vec<(String, PathBuf, SystemTime)> = Vec::new();
    for entry in folders.iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".jsonl")).filter(|id| journal::valid(id)) else { continue };
        let Ok(used) = entry.metadata().and_then(|meta| meta.modified()) else { continue };
        files.push((id.to_owned(), entry.path(), used));
    }
    files.sort_by_key(|(.., used)| std::cmp::Reverse(*used));
    // Two of these folders may be one, by a link.
    let mut chats = HashSet::new();
    files.retain(|(id, ..)| chats.insert(id.clone()));
    let mut listed: HashMap<(&str, String), usize> = all.iter().enumerate().filter(|(_, c)| told(c.agent).is_some()).map(|(at, c)| ((c.agent, c.id.clone()), at)).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for (id, path, used) in files {
        let Some(chat) = memo.of(&path, |_| read(&path, told)) else { continue };
        let used = super::ms(used);
        // One conversation may have been opened as a chat more than once:
        // the newest tells it.
        if let Some(&at) = listed.get(&(chat.agent, chat.session.clone())).filter(|_| !chat.session.is_empty()) {
            let known = &mut all[at];
            if known.journal.is_none() {
                known.used = known.used.max(used);
                known.journal = Some(path);
            }
            continue;
        }
        let count = counts.entry(chat.agent).or_default();
        if *count < MOST {
            *count += 1;
            listed.insert((chat.agent, chat.session.clone()), all.len());
            all.push(conversation(&id, chat, path, used));
        }
    }
}

/// Chat `id` of `agent`, as its journal tells it now: also of an agent whose
/// own records tell them, where the chat `went` on in another folder and has no
/// name there until something is said (`moved`).
pub(super) fn find(agent: &str, id: &str, folders: &[PathBuf], went: bool) -> Option<Conversation> {
    let path = journal::find(folders, id)?;
    let used = std::fs::metadata(&path).and_then(|meta| meta.modified()).map_or(0, super::ms);
    read(&path, if went { super::named } else { told }).filter(|chat| chat.agent == agent).map(|chat| conversation(id, chat, path, used))
}

/// Whether a program has the chat whose journal is at `path` open.
pub(super) fn held(path: &Path) -> bool {
    std::fs::File::open(path).is_ok_and(|file| crate::sys::locked(&file))
}

/// What was said in the chat whose journal is at `path`, at most about
/// `most` bytes of it: not by a sub-agent to its agent.
pub(super) fn said(path: &Path, most: usize) -> Vec<Said> {
    let mut items: Vec<(f64, Option<Said>)> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut size = 0;
    let _ = journal::walk(path, |line, text| {
        let Line::Item { id, kind, at, .. } = line else { return true };
        let said = match kind.as_str() {
            "user" | "text" => J::parse(text).and_then(|item| message(&item)),
            "gone" => None,
            _ => return true,
        };
        size += said.as_ref().map_or(0, |said| said.text.len());
        // The last line of an item counts, or that it is gone.
        match places.get(&id) {
            Some(&place) => {
                let was = &mut items[place];
                size -= was.1.as_ref().map_or(0, |said| said.text.len());
                *was = (at, said);
            }
            None => {
                places.insert(id, items.len());
                items.push((at, said));
            }
        }
        size <= most
    });
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    items.into_iter().filter_map(|(_, said)| said).collect()
}

/// The words of an item: those its agent was sent, or its answer.
fn message(item: &J) -> Option<Said> {
    let text = item.str("text").filter(|text| !text.trim().is_empty() && item.get("in").is_none())?;
    Some(Said { you: item.str("kind") == Some("user"), text: text.to_owned(), of: String::new() })
}
