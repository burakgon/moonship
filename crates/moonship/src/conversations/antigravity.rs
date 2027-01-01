//! Antigravity writes a line for each message a person types into
//! `history.jsonl` in its own folder: the words, when, the folder and the
//! conversation. The first message titles a conversation and the last says
//! when and where it was used last; a command of its program's is neither.
use super::{Conversation, Held, Memo, MOST};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// How much of the file is read, from its end: it has hundreds of lines. More
/// of it where that has too few conversations, as very long words fill it, and
/// all of it for the one that is asked for.
const HISTORY: u64 = 8 << 20;

/// The conversation a line is of, and the message in it: none in one of no
/// conversation, nor in a command of its program's.
fn message(told: &J) -> Option<(&str, &str)> {
    let id = told.str("conversationId").filter(|id| crate::resume::uuid(id))?;
    let words = told.str("display")?;
    let command = words.trim().strip_prefix('/').and_then(|words| words.split_whitespace().next());
    command.is_none_or(|command| !crate::antigravity::COMMANDS.contains(&command)).then_some((id, words))
}

/// What the conversation `id` is called, by the first message in it, and how
/// long the file is now: nothing new is in one still as long as when `read`.
pub(crate) fn named(id: &str, read: u64) -> (Option<String>, u64) {
    let Some(path) = home().map(|home| home.join("history.jsonl")) else { return (None, 0) };
    let len = std::fs::metadata(&path).map_or(0, |meta| meta.len());
    if len == read {
        return (None, len);
    }
    let title = |line: &String| {
        let told = J::parse_agent(line)?;
        message(&told).filter(|(of, _)| *of == id).and_then(|(_, words)| super::titled(words))
    };
    (super::last_lines(&path, len, HISTORY).unwrap_or_default().iter().filter(|line| line.contains(id)).find_map(title), len)
}

/// Its own folder.
pub(super) fn home() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute())?;
    Some(home.join(crate::antigravity::FOLDER))
}

pub(super) fn read(home: &Path, memo: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    let path = home.join("history.jsonl");
    let most = only.map_or(HISTORY, |_| u64::MAX);
    let found = super::from_its_end(&path, most, |lines| typed(&path, &lines, only), |found| found.len() >= MOST);
    let mut found: Vec<_> = memo.had("antigravity", found).unwrap_or_default().into_values().collect();
    found.sort_by_key(|c| std::cmp::Reverse(c.used));
    found.truncate(MOST);
    found
}

/// The conversations in which these lines of the file at `path` were typed, or
/// the one that is asked for.
fn typed(path: &Path, lines: &[String], only: Option<&str>) -> HashMap<String, Conversation> {
    let mut found: HashMap<String, Conversation> = HashMap::new();
    for line in lines.iter().filter(|line| only.is_none_or(|only| line.contains(only))) {
        let Some(told) = J::parse_agent(line) else { continue };
        let Some((id, words)) = message(&told).filter(|(id, _)| only.is_none_or(|only| only == *id)) else { continue };
        let (Some(at), Some(folder)) = (told.num("timestamp"), told.str("workspace")) else { continue };
        let at = at.max(0.0) as u64;
        match found.get_mut(id) {
            Some(was) => {
                was.used = was.used.max(at);
                folder.clone_into(&mut was.folder);
            }
            None => {
                let Some(title) = super::titled(words) else { continue };
                found.insert(id.to_owned(), Conversation { agent: "antigravity", id: id.to_owned(), title, folder: folder.to_owned(), used: at, branch: String::new(), running: false, profile: String::new(), file: path.to_owned(), journal: None });
            }
        }
    }
    found
}

/// Where each Antigravity holds open the lock of the conversation it shows.
pub(super) fn locks(home: &Path) -> Option<PathBuf> {
    Some(home.join("presence")).filter(|folder| folder.is_dir())
}

/// Those an Antigravity shows: it holds their lock open. Those it left stay
/// there, closed.
pub(super) fn running(home: &Path, held: &Held) -> HashSet<String> {
    let Some(folder) = locks(home) else { return HashSet::new() };
    held.in_folder(&folder).map(|(id, _)| id.to_owned()).collect()
}
