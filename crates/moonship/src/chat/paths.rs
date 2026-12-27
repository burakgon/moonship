//! The files an answer names in plain words (0.48): which of its words are
//! the path of a file that is there, for a client to make links of them. It
//! is asked for the answers a client shows, and looked at off the program's
//! loop, on the computer the chat runs on: each place once for a request.

use super::asked::Later;
use super::js::J;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

/// How many answers one request may ask for, how much of each is read, and
/// how many files are told of each.
pub const ANSWERS: usize = 40;
const MOST: usize = 64 << 10;
const FILES: usize = 60;
/// How often the disk may be looked at in a second.
const LOOKS: usize = 300;
/// How many blanks a path may have in it.
const BLANKS: usize = 4;

/// Looks, for the request with `key`, which files the answers it asks for
/// name: `item` is one of the chat by its id, with the folder the chat worked
/// in then.
pub fn ask(later: &mut Later, key: &str, request: &J, item: impl Fn(&str) -> Option<(J, String)>) {
    let words = |id: &str| item(id).filter(|(item, _)| item.str("kind") == Some("text")).and_then(|(item, folder)| Some(Answer { id: id.to_owned(), text: item.str("text")?.to_owned(), folder }));
    let answers: Vec<Answer> = request.arr("of").iter().filter_map(J::as_str).filter_map(words).take(ANSWERS).collect();
    later.job("paths", key, false, move || Ok(told(&answers)));
}

struct Answer {
    id: String,
    text: String,
    folder: String,
}

/// The files that each of `answers` names, by the answer's id: the `words` as
/// they stand there, the whole `path`, and the `line` where one is named. A
/// path that begins nowhere begins at the answer's folder.
fn told(answers: &[Answer]) -> J {
    let mut looks = Looks::new("");
    let mut named_in = |answer: &Answer| {
        looks.begin_at(&answer.folder);
        (answer.id.clone(), J::Arr(named(&answer.text, &mut looks)))
    };
    J::obj().with("paths", J::Obj(answers.iter().map(&mut named_in).collect()))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum There {
    Nothing,
    Folder,
    File,
}

/// What is known of the disk.
struct Looks {
    folder: Option<PathBuf>,
    home: Option<PathBuf>,
    known: HashMap<PathBuf, There>,
    /// How often it was looked at since then.
    since: Instant,
    count: usize,
}

/// A folder from the root, if `folder` is one.
fn root(folder: &str) -> Option<PathBuf> {
    Some(PathBuf::from(folder)).filter(|folder| folder.is_absolute())
}

impl Looks {
    fn new(folder: &str) -> Looks {
        Looks { folder: root(folder), home: std::env::var("HOME").ok().as_deref().and_then(root), known: HashMap::new(), since: Instant::now(), count: 0 }
    }

    /// A path that begins nowhere begins at `folder` from now on.
    fn begin_at(&mut self, folder: &str) {
        self.folder = root(folder);
    }

    /// `path` from the root: none where it cannot be told, and of what is
    /// reached over a network by its name alone.
    fn whole(&self, path: &str) -> Option<PathBuf> {
        let from = match path.strip_prefix("~/") {
            Some(rest) => self.home.as_ref()?.join(rest),
            None if path.starts_with('/') => PathBuf::from(path),
            None => self.folder.as_ref()?.join(path),
        };
        let mut whole = PathBuf::new();
        for part in from.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => drop(whole.pop()),
                part => whole.push(part),
            }
        }
        (!path.starts_with("//") && !["/net", "/Network"].iter().any(|net| whole.starts_with(net))).then_some(whole)
    }

    /// What is at `path`: nothing where its folder is not there either.
    fn at(&mut self, path: &Path) -> There {
        if let Some(there) = self.known.get(path) {
            return *there;
        }
        let there = if path.parent().is_none_or(|above| self.at(above) == There::Folder) { self.look(path) } else { There::Nothing };
        self.known.insert(path.to_owned(), there);
        there
    }

    fn look(&mut self, path: &Path) -> There {
        if self.count == LOOKS {
            std::thread::sleep(Duration::from_secs(1).saturating_sub(self.since.elapsed()));
            (self.since, self.count) = (Instant::now(), 0);
        }
        self.count += 1;
        match std::fs::metadata(path) {
            Ok(it) if it.is_dir() => There::Folder,
            Ok(it) if it.is_file() => There::File,
            _ => There::Nothing,
        }
    }
}

/// The files `text` names, but in its blocks of code, each words once.
fn named(text: &str, looks: &mut Looks) -> Vec<J> {
    let mut end = text.len().min(MOST);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut found: Vec<J> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for line in text[..end].lines() {
        let start = line.trim_start();
        let sign = start.chars().next().filter(|sign| matches!(sign, '`' | '~'));
        let long = sign.map_or(0, |sign| start.chars().take_while(|c| *c == sign).count());
        match (fence, sign) {
            (None, Some(sign)) if long >= 3 => fence = Some((sign, long)),
            (Some((open, most)), Some(sign)) if sign == open && long >= most && start[long..].trim().is_empty() => fence = None,
            (None, _) if line.contains('/') => in_line(line, looks, &mut found),
            _ => {}
        }
        if found.len() >= FILES {
            break;
        }
    }
    found
}

fn in_line(line: &str, looks: &mut Looks, found: &mut Vec<J>) {
    let mut from = 0;
    while let Some(first) = line[from..].chars().next() {
        let one = if begins_at(line, from) { longest(&line[from..], looks) } else { None };
        let long = one.as_ref().map_or(first.len_utf8(), |(words, ..)| words.len());
        if let Some((words, path, at)) = one
            && !found.iter().any(|file| file.str("words") == Some(words))
        {
            let mut file = J::obj().with("words", words).with("path", path.to_string_lossy().into_owned());
            if let Some(at) = at {
                file.set("line", at as u64);
            }
            found.push(file);
        }
        from += long;
    }
}

/// The longest words at the beginning of `rest` that name a file which is
/// there, with its path and the line.
fn longest<'a>(rest: &'a str, looks: &mut Looks) -> Option<(&'a str, PathBuf, Option<usize>)> {
    let blank = |(_, c): &(usize, char)| c.is_whitespace();
    let far = rest.char_indices().filter(blank).nth(BLANKS).map_or(rest.len(), |(at, _)| at);
    let near = &rest[..far];
    let slash = near.find('/')?;
    let ends = near.char_indices().map(|(at, _)| at).chain([far]).filter(|&end| end > slash);
    ends.rev().filter(|&end| ends_at(rest, end)).find_map(|end| {
        let words = &rest[..end];
        let (path, line) = line_in(words);
        let name = &path[path.rfind('/')? + 1..];
        let rooted = ["/", "~/", "./", "../"].iter().any(|root| path.starts_with(root));
        let kind = name.rfind('.').is_some_and(|dot| dot + 1 < name.len());
        if name.is_empty() || !(rooted || kind || line.is_some()) {
            return None;
        }
        let whole = looks.whole(path)?;
        (looks.at(&whole) == There::File).then_some((words, whole, line))
    })
}

/// Whether a path may begin at `at` of `text`: not within a longer word.
pub fn begins_at(text: &str, at: usize) -> bool {
    let after = |before: char| before.is_whitespace() || "([{<>'\"“‘«„,;=*|—–".contains(before);
    text[..at].chars().next_back().is_none_or(after) && text[at..].chars().next().is_some_and(|first| first.is_alphanumeric() || "./~_@".contains(first))
}

/// Whether one may end at `end` of `text`: before a full stop only where the
/// sentence ends with that.
pub fn ends_at(text: &str, end: usize) -> bool {
    let closes = |c: char| c.is_whitespace() || "()[]{}<>'\"’”»“,;:!?…*|—–。，、；：！？".contains(c);
    let mut after = text[end..].chars();
    let blank = text[..end].chars().next_back().is_none_or(char::is_whitespace);
    !blank
        && match after.next() {
            None => true,
            Some('.') => after.next().is_none_or(|next| next == '.' || closes(next)),
            Some(next) => closes(next),
        }
}

/// The path in `words`, and the line it names after it: `a.rs:12`,
/// `a.rs:12:5`, `a.rs:12-18`, `a.rs#L12`, `a.rs#L12-L18`.
fn line_in(words: &str) -> (&str, Option<usize>) {
    let name = words.rfind('/').map_or(0, |at| at + 1);
    let split = words[name..].find("#L").map(|at| (at, 2)).or_else(|| words[name..].find(':').map(|at| (at, 1)));
    let Some((path, lines)) = split.map(|(at, sign)| (&words[..name + at], &words[name + at + sign..])) else { return (words, None) };
    let mut numbers = lines.split([':', '-', '–']).map(|part| part.trim_start_matches('L'));
    let first = numbers.next().and_then(|first| first.parse::<usize>().ok());
    match first.filter(|_| numbers.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))) {
        Some(line) => (path, Some(line.max(1))),
        None => (words, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_are_the_path_of_a_file_are_found_with_their_line_and_no_others() {
        let folder = std::env::temp_dir().join(format!("ms-paths-{}", std::process::id()));
        for file in ["src/app/feed.rs", "src/app/[id]/page.tsx", "My Notes/Plan of 2026 (new).md", "web/.env", "tools/Makefile", "notes/ğün.md"] {
            let file = folder.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "x").unwrap();
        }
        let mut looks = Looks::new(folder.to_str().unwrap());
        let mut said = |text: &str| {
            let found = named(text, &mut looks);
            let one = |file: &J| {
                let path = file.str("path").unwrap().strip_prefix(folder.to_str().unwrap()).unwrap().to_owned();
                format!("{} > {path}{}", file.str("words").unwrap(), file.num("line").map(|line| format!(" {line}")).unwrap_or_default())
            };
            found.iter().map(one).collect::<Vec<_>>().join(" ; ")
        };
        let feed = "/src/app/feed.rs";
        for (text, wanted) in [
            ("I changed src/app/feed.rs:120.", format!("src/app/feed.rs:120 > {feed} 120")),
            ("(src/app/feed.rs), **src/app/feed.rs:12-18** and src/app/feed.rs#L7-L9", format!("src/app/feed.rs > {feed} ; src/app/feed.rs:12-18 > {feed} 12 ; src/app/feed.rs#L7-L9 > {feed} 7")),
            ("src/app/feed.rs'te, ./src/app/../app/feed.rs… and src/app/feed.rs", format!("src/app/feed.rs > {feed} ; ./src/app/../app/feed.rs > {feed}")),
            ("| src/app/[id]/page.tsx | web/.env |", "src/app/[id]/page.tsx > /src/app/[id]/page.tsx ; web/.env > /web/.env".into()),
            // The longest that is there.
            ("See My Notes/Plan of 2026 (new).md, and notes/ğün.md: read it", "My Notes/Plan of 2026 (new).md > /My Notes/Plan of 2026 (new).md ; notes/ğün.md > /notes/ğün.md".into()),
            // With a line, or a root, it needs no ending.
            ("tools/Makefile, tools/Makefile:3 and ./tools/Makefile", "tools/Makefile:3 > /tools/Makefile 3 ; ./tools/Makefile > /tools/Makefile".into()),
            // Not there, a folder, words, an address, a part of a longer path.
            ("src/app/gone.rs src/app/feed.rs2 src/app/feed and/or 1/2.5 src/app/ x/src/app/feed.rs", String::new()),
            ("https://example.com/src/app/feed.rs //src/app/feed.rs /net/src/app/feed.rs", String::new()),
            ("```sh\ncat src/app/feed.rs\n```\n~~~~\n~~~\nsrc/app/feed.rs\n~~~~\nweb/.env", "web/.env > /web/.env".into()),
        ] {
            assert_eq!(said(text), wanted, "{text}");
        }
        let whole = format!("{}{feed}", folder.display());
        assert_eq!(said(&format!("It is at {whole}:3")), format!("{whole}:3 > {feed} 3"));
        // Each place is looked at once.
        let looked = |looks: &mut Looks| {
            named("In src/app/feed.rs, src/app/gone.rs and tools/Makefile:3", looks);
            looks.count
        };
        let count = looked(&mut looks);
        assert!(looked(&mut looks) == count && count < 80, "{count}");
        // Each from the folder it was said in: the chat may have gone on in
        // another since.
        let answer = |id: &str, text: &str, folder: std::path::PathBuf| Answer { id: id.into(), text: text.into(), folder: folder.to_str().unwrap().into() };
        let told = told(&[answer("i1", "src/app/feed.rs", folder.clone()), answer("i2", "src/app/feed.rs and app/feed.rs", folder.join("src")), answer("i3", "a/b", folder.clone())]);
        let files = |id: &str| told.get("paths").and_then(|paths| paths.get(id)).map(|files| files.as_arr().iter().filter_map(|file| file.str("words")).collect::<Vec<_>>());
        assert_eq!((files("i1"), files("i2"), files("i3")), (Some(vec!["src/app/feed.rs"]), Some(vec!["app/feed.rs"]), Some(vec![])));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
