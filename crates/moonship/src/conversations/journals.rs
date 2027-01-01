//! The chats had here with the agents whose own records are not read:
//! Gemini CLI, Qwen Code and every other that is a chat by ACP alone
//! (`agents::acp`), each known from the journal Moonship keeps of it, for
//! 30 days after its tab closed (`chat::journal`). What was said to one of
//! them in a Terminal is in none. And those with Antigravity, which writes
//! down only the person's words: their journals have its answers too. A chat
//! with an agent whose own records tell all of it is told from its journal
//! where those are gone (0.62), as Claude Code deletes them after a month.
use super::said::Said;
use super::{Conversation, MOST, Memo};
use crate::agents::acp::SPOKEN;
use crate::chat::journal::{self, Line};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// What the head of a journal tells of its chat, as that is by now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Chat {
    agent: &'static str,
    /// What its agent calls the conversation, once it has begun one.
    session: String,
    /// The one it was gone back in, or is a copy of, while nothing was said in
    /// it since: that is all its agent has of it.
    of: String,
    title: Option<String>,
    /// Its person named it, and its agent does not know that.
    named: bool,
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

/// What the journal at `path` tells of its chat: none of an agent that is not
/// known here, or of one that was played. Its head alone is read, which any of
/// its lines may change, as where another agent goes on in it.
pub(super) fn read(path: &Path) -> io::Result<Option<Chat>> {
    let head = journal::heads(path)?;
    let word = |key: &str| head.str(key).unwrap_or_default();
    let Some(agent) = super::named(word("agent")).filter(|_| !head.flag("play") && word("folder").starts_with('/')) else { return Ok(None) };
    // As its agent is set up it goes by its own name.
    let own = |profile: &str| crate::agents::Agent::offered(agent).is_some_and(|agent| [agent.name(), agent.chat_name()].contains(&profile));
    let of = head.get("fork").and_then(|fork| fork.str("from")).filter(|_| word("session").is_empty() || word("begun") == "no");
    Ok(Some(Chat {
        agent,
        session: word("session").to_owned(),
        of: of.unwrap_or_default().to_owned(),
        title: super::titled(word("title")),
        named: head.flag(journal::NAMED),
        folder: word("folder").to_owned(),
        profile: head.str("as").or(head.str("through")).filter(|profile| !own(profile)).unwrap_or_default().to_owned(),
    }))
}

/// The first words of the person in the chat whose journal is at `path`, which
/// may be none: nothing where nothing was said in it yet.
pub(super) fn first(path: &Path) -> io::Result<Option<String>> {
    let mut first = None;
    let mut said = HashSet::new();
    journal::walk(path, |line, text| {
        if let Line::Item { id, kind, .. } = line {
            match kind.as_str() {
                "gone" => drop(said.remove(&id)),
                // What stands over this was said in the one it is a copy of.
                "note" if crate::chat::began_at(&id) => {
                    said.clear();
                    first = None;
                }
                "user" | "text" => {
                    if kind == "user" && first.is_none() {
                        first = J::parse(text).and_then(|item| super::titled(item.str("text")?));
                    }
                    said.insert(id);
                }
                _ => {}
            }
        }
        true
    })?;
    Ok((!said.is_empty()).then(|| first.unwrap_or_default()))
}

/// The conversation chat `id` is, as its journal at `path` tells it, with the
/// `first` words in it.
fn conversation(id: &str, chat: Chat, first: String, path: PathBuf, used: u64) -> Conversation {
    let title = chat.title.or(Some(first).filter(|first| !first.is_empty())).unwrap_or_else(|| format!("A chat with {}", super::title(chat.agent)));
    Conversation { agent: chat.agent, id: id.to_owned(), title, folder: chat.folder, used, branch: String::new(), running: false, profile: chat.profile, file: PathBuf::new(), journal: Some(path) }
}

/// Adds the chats kept in `folders`: one of its own for each that no agent
/// lists itself, at most the newest `MOST` of each agent, and to one that
/// Antigravity lists its journal. All of a journal is read for these alone.
pub(super) fn join(all: &mut Vec<Conversation>, folders: &[PathBuf], memo: &mut Memo) {
    let mut listed: HashMap<(&str, String), usize> = all.iter().enumerate().map(|(at, c)| ((c.agent, c.id.clone()), at)).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let (chats, whole) = journal::all(folders);
    memo.had("", whole);
    for (id, path, used) in chats {
        let Some(chat) = memo.chat(&path) else { continue };
        let known = [&chat.session, &chat.of].into_iter().filter(|name| !name.is_empty()).find_map(|name| listed.get(&(chat.agent, name.clone())).copied());
        // One conversation may have been opened as a chat more than once: the
        // newest tells it, and its agent's own record all that one says.
        if known.is_some_and(|at| all[at].journal.is_some() || told(chat.agent).is_none()) {
            continue;
        }
        let Some(first) = memo.first(&path) else { continue };
        let used = super::ms(used);
        if let Some(at) = known {
            let known = &mut all[at];
            known.used = known.used.max(used);
            if let Some(title) = chat.title.filter(|_| chat.named) {
                known.title = title;
            }
            known.journal = Some(path);
            continue;
        }
        let count = counts.entry(chat.agent).or_default();
        if *count < MOST {
            *count += 1;
            listed.insert((chat.agent, chat.session.clone()), all.len());
            all.push(conversation(&id, chat, first, path, used));
        }
    }
}

/// Chat `id` of `agent`, as its journal in one of `folders` tells it now; why,
/// where that is there and cannot be read.
pub(super) fn find(agent: &str, id: &str, folders: &[PathBuf]) -> Result<Option<Conversation>, String> {
    let paths = folders.iter().map(|folder| (id.to_owned(), folder.join(format!("{id}.jsonl"))));
    newest(paths, Ok(()), |chat| chat.agent == agent, &mut Memo::default())
}

/// The chat in `folders` that goes on with the conversation `session` of
/// `agent`, the one that was written last: of the accounts that `theirs` knows
/// by their profiles. Every journal is asked for it, which `memo` knows of most.
pub(super) fn of_session(agent: &str, session: &str, folders: &[PathBuf], theirs: impl Fn(&str) -> bool, memo: &mut Memo) -> Result<Option<Conversation>, String> {
    let (chats, whole) = journal::all(folders);
    newest(chats.into_iter().map(|(id, path, _)| (id, path)), whole, |chat| chat.agent == agent && (chat.session == session || chat.of == session) && theirs(&chat.profile), memo)
}

/// The first of these `chats` that is `meant`; why, where there is none of those
/// that could be read, which are all only if they are `whole`.
fn newest(chats: impl Iterator<Item = (String, PathBuf)>, whole: io::Result<()>, meant: impl Fn(&Chat) -> bool, memo: &mut Memo) -> Result<Option<Conversation>, String> {
    let mut unread = whole.err();
    for (id, path) in chats {
        match one(&id, path, &meant, memo) {
            Ok(None) => {}
            Ok(found) => return Ok(found),
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
            Err(e) => unread = Some(e),
        }
    }
    unread.map_or(Ok(None), |e| Err(super::unread(&crate::store::words(&e))))
}

/// The chats kept here that are one with what `agent` calls one of these
/// `names`, in the accounts that `theirs` knows by their profiles: each that
/// goes on with it, and each that was gone back in from there, while nothing was
/// said after that. A copy in which nobody said anything yet is none of them.
pub(super) fn with(agent: &str, names: &[String], theirs: impl Fn(&str) -> bool) -> Vec<(String, PathBuf)> {
    let mut memo = super::memo();
    let mut is = |path: &Path| {
        let Some(chat) = memo.chat(path).filter(|chat| chat.agent == agent && theirs(&chat.profile)) else { return false };
        names.contains(&chat.session) || names.contains(&chat.of) && memo.first(path).is_some()
    };
    journal::all(&journal::folders()).0.into_iter().filter(|(_, path, _)| is(path)).map(|(id, path, _)| (id, path)).collect()
}

/// What its agent calls the conversation of `c`, which is known by its chat
/// alone: none before it has begun one.
pub(super) fn session(c: &Conversation) -> Option<String> {
    let path = c.journal.as_deref().filter(|_| c.only_here())?;
    super::memo().head(path).ok()?.map(|chat| chat.session).filter(|session| !session.is_empty())
}

/// The other chats of the conversation that `c`, which is known by its chat
/// alone, is in its account: that is listed once, and goes as one.
pub(super) fn others(c: &Conversation) -> Vec<(String, PathBuf)> {
    let Some(own) = c.journal.as_deref().and_then(|path| read(path).ok()?) else { return Vec::new() };
    let names: Vec<String> = [own.session, own.of].into_iter().filter(|name| !name.is_empty()).collect();
    with(c.agent, &names, |profile| profile == c.profile).into_iter().filter(|(id, _)| *id != c.id).collect()
}

/// The chat `id`, whose journal is at `path`, if it is the one that is `meant`
/// and something was said in it.
fn one(id: &str, path: PathBuf, meant: impl Fn(&Chat) -> bool, memo: &mut Memo) -> io::Result<Option<Conversation>> {
    let Some(chat) = memo.head(&path)?.filter(meant) else { return Ok(None) };
    let used = super::ms(std::fs::metadata(&path)?.modified()?);
    Ok(first(&path)?.map(|first| conversation(id, chat, first, path, used)))
}

/// What was said in the chat whose journal is at `path`, as it is now: the first
/// `most` bytes of it, and not by a sub-agent to its agent.
pub(super) fn said(path: &Path, most: usize) -> io::Result<Vec<Said>> {
    let mut items: Vec<(f64, Option<Said>)> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    journal::walk(path, |line, text| {
        let Line::Item { id, kind, at, .. } = line else { return true };
        let said = match kind.as_str() {
            "user" | "text" => J::parse(text).and_then(|item| message(&item)),
            "gone" => None,
            _ => return true,
        };
        // The last line of an item counts, or that it is gone: to the end of
        // the journal, as any of its lines may say so.
        match places.get(&id) {
            Some(&place) => items[place] = (at, said),
            None => {
                places.insert(id, items.len());
                items.push((at, said));
            }
        }
        true
    })?;
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut size = 0;
    let fits = |said: &Said| {
        size += said.text.len();
        size <= most
    };
    Ok(items.into_iter().filter_map(|(_, said)| said).take_while(fits).collect())
}

/// The words of an item: those its agent was sent, or its answer.
fn message(item: &J) -> Option<Said> {
    let text = item.str("text").filter(|text| !text.trim().is_empty() && item.get("in").is_none())?;
    Some(Said { you: item.str("kind") == Some("user"), text: text.to_owned(), of: String::new() })
}
