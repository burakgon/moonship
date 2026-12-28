//! The words of an answer that may be the name of a file: a path that is
//! there as it stands, and what reads as the end of one or as a name alone,
//! which is looked for (`seek`). In plain words it needs an ending; in a
//! pair of backticks it is all that is between them.

use super::Looks;
use std::path::PathBuf;

/// How many blanks a path may have in it, in plain words.
const BLANKS: usize = 4;
/// The most a name says.
const LONGEST: usize = 512;
/// Files that have no ending.
const KNOWN: [&str; 17] = [
    "Appfile", "Brewfile", "CODEOWNERS", "Caddyfile", "Containerfile", "Dockerfile", "Fastfile", "Gemfile", "Jenkinsfile", "Justfile", "LICENSE", "Makefile", "Podfile", "Procfile", "Rakefile", "Vagrantfile", "justfile",
];

#[derive(Debug)]
pub struct Said<'t> {
    /// As they stand in the answer, with the line they name.
    pub words: &'t str,
    /// The path in them, from the folder or in part.
    pub path: &'t str,
    pub line: Option<usize>,
    /// They stand in backticks somewhere.
    pub code: bool,
    /// The file that is at just that path.
    pub there: Option<PathBuf>,
}

impl<'t> Said<'t> {
    /// The words of `words` that a file may be found by, though none is there
    /// as they stand: none for a path from the root, a home or above.
    fn open(words: &'t str, code: bool) -> Option<Said<'t>> {
        let (path, line) = line_in(words);
        // "…/talk/feed.rs" is the end of one, and "./feed.rs" may have been
        // said in the folder its agent went to.
        let path = ["…/", ".../", "./"].iter().find_map(|before| path.strip_prefix(before)).unwrap_or(path);
        let name = path.rsplit('/').next().unwrap_or(path);
        let odd = |c: char| c.is_control() || ",;:\"'<>|*?=`“”‘’«»\\".contains(c);
        let fits = !name.is_empty() && path.len() <= LONGEST && !path.starts_with(['/', '~']) && !path.split('/').any(|part| part.is_empty() || part == "..") && !path.contains(odd);
        (fits && (named(name) || code && path.contains('/'))).then_some(Said { words, path, line, code, there: None })
    }

    /// Whether they are written as the name of a file, and as nothing else.
    pub fn sure(&self) -> bool {
        self.code || self.line.is_some()
    }

    /// Its name alone, in small letters.
    pub fn name(&self) -> Vec<u8> {
        self.path.rsplit('/').next().unwrap_or(self.path).as_bytes().to_ascii_lowercase()
    }
}

/// Whether `name` reads as one of a file: it has an ending, is hidden as
/// `.env` is, or is one of those that never have one.
fn named(name: &str) -> bool {
    let ending = |end: &str| (1..=8).contains(&end.len()) && end.bytes().all(|b| b.is_ascii_alphanumeric()) && end.bytes().any(|b| b.is_ascii_alphabetic());
    match name.rsplit_once('.') {
        Some(("", hidden)) => hidden.len() > 1 && hidden.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
        Some((_, end)) => ending(end),
        None => KNOWN.contains(&name),
    }
}

/// What `text` says that may name a file, but in its blocks of code, each
/// words once, up to `most`.
pub fn said_in<'t>(text: &'t str, looks: &mut Looks, most: usize) -> Vec<Said<'t>> {
    let mut all: Vec<Said> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for line in text.lines() {
        let start = line.trim_start();
        let sign = start.chars().next().filter(|sign| matches!(sign, '`' | '~'));
        let long = sign.map_or(0, |sign| start.chars().take_while(|c| *c == sign).count());
        match (fence, sign) {
            // What stands between them in one line is no block.
            (None, Some(sign)) if long >= 3 && !(sign == '`' && start[long..].contains('`')) => fence = Some((sign, long)),
            (Some((open, most)), Some(sign)) if sign == open && long >= most && start[long..].trim().is_empty() => fence = None,
            (None, _) => in_line(line, looks, &mut all),
            _ => {}
        }
        if all.len() >= most {
            all.truncate(most);
            break;
        }
    }
    all
}

fn in_line<'t>(line: &'t str, looks: &mut Looks, all: &mut Vec<Said<'t>>) {
    let mut add = |said: Said<'t>| match all.iter_mut().find(|known| known.words == said.words) {
        Some(known) => {
            known.code |= said.code;
            if known.there.is_none() {
                known.there = said.there;
            }
        }
        None => all.push(said),
    };
    let mut from = 0;
    while let Some(first) = line[from..].chars().next() {
        let rest = &line[from..];
        if first == '`' {
            let long = rest.len() - rest.trim_start_matches('`').len();
            from += long;
            if let Some(end) = closed(&line[from..], long) {
                in_code(line[from..from + end].trim(), looks).into_iter().for_each(&mut add);
                from += end + long;
            }
            continue;
        }
        if first == '\\' && rest[1..].starts_with('`') {
            from += 2;
            continue;
        }
        let one = if begins_at(line, from) { longest(rest, looks).or_else(|| word(rest, looks)) } else { None };
        from += one.as_ref().map_or(first.len_utf8(), |said| said.words.len());
        one.into_iter().for_each(&mut add);
    }
}

/// Where the code that began with `long` backticks before `rest` ends.
fn closed(rest: &str, long: usize) -> Option<usize> {
    let mut at = 0;
    loop {
        at += rest[at..].find('`')?;
        let run = rest[at..].len() - rest[at..].trim_start_matches('`').len();
        if run == long {
            return Some(at);
        }
        at += run;
    }
}

/// What stands in backticks is a name whole or not at all.
fn in_code<'t>(words: &'t str, looks: &mut Looks) -> Option<Said<'t>> {
    if words.is_empty() || words.len() > LONGEST || words.contains("://") {
        return None;
    }
    let (path, line) = line_in(words);
    match looks.file(path) {
        Some(there) => Some(Said { words, path, line, code: true, there: Some(there) }),
        None => Said::open(words, true),
    }
}

/// The longest words at the beginning of `rest` that are the path of a file
/// which is there.
fn longest<'t>(rest: &'t str, looks: &mut Looks) -> Option<Said<'t>> {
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
        looks.file(path).map(|there| Said { words, path, line, code: false, there: Some(there) })
    })
}

/// The word at the beginning of `rest`, where that reads as a name.
fn word<'t>(rest: &'t str, looks: &mut Looks) -> Option<Said<'t>> {
    let far = rest.find(char::is_whitespace).unwrap_or(rest.len());
    if rest[..far].contains("://") {
        return None;
    }
    let ends = rest[..far].char_indices().map(|(at, _)| at).chain([far]);
    ends.rev().filter(|&end| ends_at(rest, end)).find_map(|end| Said::open(&rest[..end], false)).map(|said| Said { there: looks.file(said.path), ..said })
}

/// Whether a path may begin at `at` of `text`: not within a longer word.
pub fn begins_at(text: &str, at: usize) -> bool {
    let after = |before: char| before.is_whitespace() || "([{<>'\"“‘«„,;=*|—–".contains(before);
    text[..at].chars().next_back().is_none_or(after) && text[at..].chars().next().is_some_and(|first| first.is_alphanumeric() || "./~_@…".contains(first))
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
pub fn line_in(words: &str) -> (&str, Option<usize>) {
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
