//! The files and folders of the workspace that "@" names in a field, those
//! that were opened or named lately first, and the word a person wants to
//! stay as it is.

use super::menu::{Row, Sign};
use crate::letters;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// The most rows of the list.
pub const ROWS: usize = 12;
/// How near a name is to what was typed: the same, but for what ends a
/// file's name; it begins so; it has that; the folder it is in has that; it
/// has its letters in order.
pub const WHOLE: u8 = 0;
pub const BEGINS: u8 = 1;
pub const IN_NAME: u8 = 2;
pub const HAS: u8 = 3;
const LETTERS: u8 = 4;
/// How many files are held as opened lately in this window, and how many of
/// them stand before those the conversation named.
const OPENED: usize = 64;
const OPENED_FIRST: usize = 4;
/// How many are taken for named lately.
pub const LATELY: usize = 24;

/// How far the names are read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Names {
    #[default]
    Read,
    /// On their way: Return is a pick that came early, and sends nothing.
    Coming,
    Failed,
}

/// What the list says where it has no row.
pub fn none(names: Names) -> &'static str {
    match names {
        Names::Read => "No file or conversation has that name.",
        Names::Coming => "Reading the files…",
        Names::Failed => "The files could not be read.",
    }
}

/// A sign whose menu Esc closed: where it is, and the words as they stood
/// then. Nothing opens for it again until it is written anew.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shut {
    at: usize,
    words: String,
}

impl Shut {
    pub fn new(at: usize, words: &str) -> Shut {
        Shut { at, words: words.to_owned() }
    }

    /// The same sign in the `words` as they stand now: what was written
    /// before it moves it. None once it is gone itself.
    pub fn moved(self, words: &str) -> Option<Shut> {
        if self.words == words {
            return Some(self);
        }
        let (was, now) = (self.words.as_bytes(), words.as_bytes());
        let head = was.iter().zip(now).take_while(|(a, b)| a == b).count();
        let at = if self.at < head {
            self.at
        } else {
            let tail = was[head..].iter().rev().zip(now[head..].iter().rev()).take_while(|(a, b)| a == b).count();
            // Among what was changed: taken away, or written over.
            (self.at >= was.len() - tail).then(|| self.at + now.len() - was.len())?
        };
        (now.get(at) == was.get(self.at)).then(|| Shut::new(at, words))
    }

    pub fn is_at(&self, at: usize) -> bool {
        self.at == at
    }
}

/// The folders that `files` are in, each once and with its "/", after them.
pub fn with_folders(mut files: Vec<String>) -> Vec<String> {
    let mut known = HashSet::new();
    for path in &files {
        let mut path = path.as_str();
        while let Some((folder, _)) = path.trim_end_matches('/').rsplit_once('/') {
            if folder.is_empty() || folder.ends_with("..") || !known.insert(folder) {
                break;
            }
            path = folder;
        }
    }
    let mut folders: Vec<String> = known.into_iter().map(|folder| format!("{folder}/")).collect();
    folders.sort_unstable();
    files.extend(folders);
    files
}

/// The files and folders whose names have what was written after "@", each
/// with how near it is: what is typed exactly first, then those that begin
/// so, that have it, that lie in such a folder, and that have its letters in
/// order; among each, those of `lately` first, then the shortest.
pub fn ranked(paths: &[String], typed: &str, lately: &[String]) -> Vec<(u8, Row)> {
    let lately: HashMap<&str, usize> = lately.iter().enumerate().rev().map(|(n, path)| (path.as_str(), n)).collect();
    let mut found: Vec<_> = paths
        .iter()
        .filter_map(|path| {
            let (_, name) = parts(path);
            let rank = rank(path, name, typed)?;
            // The files of another repository than the agent's own come after
            // its own that are as near to what was typed.
            Some((rank, lately.get(path.as_str()).copied().unwrap_or(usize::MAX), path.starts_with("../"), path.ends_with('/'), path.len(), path))
        })
        .collect();
    if found.len() > ROWS {
        found.select_nth_unstable(ROWS);
        found.truncate(ROWS);
    }
    found.sort_unstable();
    let row = |path: &String| {
        let (folder, name) = parts(path);
        Row { sign: if name.ends_with('/') { Sign::Folder } else { Sign::File }, name: name.to_owned(), aside: folder.to_owned(), puts: format!("{} ", at(path)), ..Row::default() }
    };
    found.into_iter().map(|(rank, .., path)| (rank, row(path))).collect()
}

/// The folder a path is in, and its name there: a folder's with its "/".
fn parts(path: &str) -> (&str, &str) {
    match path.trim_end_matches('/').rfind('/') {
        Some(at) => (&path[..at], &path[at + 1..]),
        None => ("", path),
    }
}

/// How near a path is to what was typed; none where it is not meant.
fn rank(path: &str, name: &str, typed: &str) -> Option<u8> {
    let (begins, long) = (letters::begins(name, typed), typed.chars().count());
    // What is typed may go without what ends a file's name.
    let whole = || {
        let mut rest = name.chars();
        rest.by_ref().take(long).for_each(drop);
        matches!(rest.as_str().as_bytes(), [] | b"/" | [b'.', ..])
    };
    if long > 0 && begins && whole() || path == typed {
        Some(WHOLE)
    } else if begins {
        Some(BEGINS)
    } else if letters::has(name, typed) {
        Some(IN_NAME)
    } else if letters::has(path, typed) {
        Some(HAS)
    } else if long > 2 && letters::in_order(if typed.contains('/') { path } else { name }, typed) {
        Some(LETTERS)
    } else {
        None
    }
}

/// How a message names the file or the folder at `path`: in quotes where the
/// path has a blank.
pub fn at(path: &str) -> String {
    if path.contains(char::is_whitespace) { format!("@\"{path}\"") } else { format!("@{path}") }
}

/// The paths a person's message names with "@", as they stand there.
pub fn named_in(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    let begins = |at: &usize| text[..*at].chars().next_back().is_none_or(char::is_whitespace);
    let ats = text.match_indices('@').map(|(at, _)| at).filter(begins);
    ats.filter_map(|at| {
        let rest = &text[at + 1..];
        let name = match rest.strip_prefix('"') {
            Some(quoted) => &quoted[..quoted.find('"')?],
            None => rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())].trim_end_matches([',', ';', ':', ')', '?', '!']),
        };
        (!name.is_empty()).then_some(name)
    })
}

thread_local! {
    /// The files opened in this window, the newest first: the computer each
    /// is on, and its whole path there.
    static WERE_OPENED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

/// File `path` of `folder` on `computer` is opened.
pub fn opened(computer: &str, folder: &str, path: &str) {
    let whole = std::path::Path::new(folder).join(path).to_string_lossy().into_owned();
    let one = (computer.to_owned(), whole);
    WERE_OPENED.with_borrow_mut(|opened| {
        opened.retain(|other| *other != one);
        opened.insert(0, one);
        opened.truncate(OPENED);
    });
}

/// Those opened lately, by their paths from `folder` on `computer`, also of
/// what lies beside it.
pub fn opened_from(computer: &str, folder: &str) -> Vec<String> {
    let (own, beside) = (format!("{}/", folder.trim_end_matches('/')), folder.trim_end_matches('/').rsplit_once('/').map(|(around, _)| format!("{around}/")));
    WERE_OPENED.with_borrow(|opened| {
        let here = opened.iter().filter(|(on, _)| on == computer);
        let way = |path: &String| path.strip_prefix(&own).map(str::to_owned).or_else(|| Some(format!("../{}", path.strip_prefix(beside.as_deref()?)?)));
        here.filter_map(|(_, path)| way(path)).take(OPENED_FIRST).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_names_files_and_folders_the_exact_one_first_and_then_what_was_used_lately() {
        let paths = with_folders(["src/chat/talk.rs", "src/chat/talk/writing_queue.rs", "src/app/writing.rs", "docs/writing.md", "talker.txt"].map(str::to_owned).to_vec());
        let named = |typed: &str, lately: &[&str]| ranked(&paths, typed, &lately.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>()).into_iter().map(|(_, row)| row.puts[1..].trim_end().to_owned()).collect::<Vec<_>>();
        assert_eq!(named("talk", &[]), ["src/chat/talk.rs", "src/chat/talk/", "talker.txt", "src/chat/talk/writing_queue.rs"]);
        assert_eq!(named("wrtq", &[]), ["src/chat/talk/writing_queue.rs"]);
        assert_eq!(named("writ", &["src/app/writing.rs"])[0], "src/app/writing.rs");
        assert_eq!(named("writ", &[])[0], "docs/writing.md");
        assert_eq!(named("chat/", &[])[0], "src/chat/");
        // With nothing typed what was used lately stands first, and folders
        // after the files.
        let all = named("", &["src/chat/talk.rs", "gone.rs", "docs/writing.md"]);
        assert_eq!((&all[..3], all.last().unwrap().as_str(), all.len()), (&["src/chat/talk.rs", "docs/writing.md", "talker.txt"].map(str::to_owned)[..], "src/chat/talk/", 10));
        let many: Vec<String> = (0..40).map(|n| format!("src/part{n}.rs")).collect();
        assert_eq!(ranked(&many, "part", &[]).len(), ROWS);
    }

    #[test]
    fn a_word_whose_list_was_closed_stays_as_it_is_until_its_sign_is_written_anew() {
        let shut = |words: &str| Shut::new(words.find('@').unwrap(), words);
        let at = |shut: Option<Shut>| shut.map(|shut| shut.at);
        assert_eq!(at(shut("Use @media").moved("Use @media here")), Some(4));
        assert_eq!(at(shut("Use @media").moved("Please use @media")), Some(11));
        assert_eq!(at(shut("Use @media").moved("Use media")), None);
        assert_eq!(at(shut("Use @media").moved("")), None);
        assert_eq!(at(shut("Use @m").moved("Use ").and_then(|shut| shut.moved("Use @"))), None);
    }

    #[test]
    fn a_file_opened_in_the_window_is_known_from_the_folder_of_the_chat() {
        opened("studio", "/work/api", "src/main.rs");
        opened("studio", "/work/web", "/work/web/index.html");
        opened("local", "/work/api", "other.rs");
        assert_eq!(opened_from("studio", "/work/api"), ["../web/index.html", "src/main.rs"]);
        assert_eq!(named_in("See @src/a.rs, and @b.md (@c)").collect::<Vec<_>>(), ["src/a.rs", "b.md"]);
        let names = format!("{} and {}, ada@home", at("my notes.md"), at("src/a.rs"));
        assert_eq!(names, "@\"my notes.md\" and @src/a.rs, ada@home");
        assert_eq!(named_in(&names).rev().collect::<Vec<_>>(), ["src/a.rs", "my notes.md"]);
    }
}
