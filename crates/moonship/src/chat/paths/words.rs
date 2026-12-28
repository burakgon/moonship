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
/// How many places in a word where a name may end are tried, the last first.
const TRIED: usize = 4;
/// Signs that the name of a file does not have, as far as an answer says it
/// only in part.
const ODD: &str = ",;:\"'<>|*?=`“”‘’«»\\";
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
        let odd = |c: char| c.is_control() || ODD.contains(c);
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
pub fn named(name: &str) -> bool {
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
            (None, _) => in_line(line, looks, &mut all, most),
            _ => {}
        }
        if all.len() >= most {
            break;
        }
    }
    all
}

/// Takes `said` in with the others: the same words once.
fn add<'t>(all: &mut Vec<Said<'t>>, said: Said<'t>) {
    match all.iter_mut().find(|known| known.words == said.words) {
        Some(known) => {
            known.code |= said.code;
            if known.there.is_none() {
                known.there = said.there;
            }
        }
        None => all.push(said),
    }
}

fn in_line<'t>(line: &'t str, looks: &mut Looks, all: &mut Vec<Said<'t>>, most: usize) {
    let mut ends = Ends::of(line);
    let mut from = 0;
    while let Some(first) = line[from..].chars().next().filter(|_| all.len() < most) {
        let rest = &line[from..];
        if first == '`' {
            let long = rest.len() - rest.trim_start_matches('`').len();
            from += long;
            if let Some(end) = closed(&line[from..], long) {
                in_code(line[from..from + end].trim(), looks).into_iter().for_each(|said| add(all, said));
                from += end + long;
            }
            continue;
        }
        if first == '\\' && rest[1..].starts_with('`') {
            from += 2;
            continue;
        }
        let one = if begins_at(line, from) { ends.longest(from, looks).or_else(|| ends.word(from, looks)) } else { None };
        from += one.as_ref().map_or(first.len_utf8(), |said| said.words.len());
        one.into_iter().for_each(|said| add(all, said));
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

/// A line, and each place in it where words may end. It is gone through once
/// for all that may begin in it: an answer can have a line of numbers without
/// a blank that is as long as a book, and each of its places tried with each
/// other one would take hours.
struct Ends<'t> {
    line: &'t str,
    blanks: Vec<usize>,
    all: Vec<usize>,
    /// Those after a path whose last part has an ending, or a line behind it.
    paths: Vec<usize>,
    /// Those after what reads as the name of a file, a line behind it or not.
    names: Vec<usize>,
    /// Up to where the word goes that was looked at last: to the next blank or
    /// sign that no name has.
    word: usize,
}

impl<'t> Ends<'t> {
    fn of(line: &'t str) -> Ends<'t> {
        let mut ends = Ends { line, blanks: Vec::new(), all: Vec::new(), paths: Vec::new(), names: Vec::new(), word: 0 };
        // Behind the last stroke, the last full stop, and where the number of
        // a line may begin.
        let (mut part, mut dot, mut lines) = (0, None, None);
        for (at, c) in line.char_indices().chain([(line.len(), '\n')]) {
            if at > 0 && ends_at(line, at) {
                ends.all.push(at);
                if lines.is_some() || dot.is_some_and(|dot| dot >= part && dot + 1 < at) {
                    ends.paths.push(at);
                }
                if reads(&line[..lines.unwrap_or(at)]) {
                    ends.names.push(at);
                }
            }
            match c {
                '/' => part = at + 1,
                '.' => dot = Some(at),
                c if c.is_whitespace() => ends.blanks.push(at),
                _ => {}
            }
            let begins = c == ':' || line[at..].starts_with("#L");
            if !(c.is_ascii_digit() || begins || "-–L".contains(c)) {
                lines = None;
            } else if begins {
                lines = lines.or(Some(at));
            }
        }
        ends
    }

    /// The longest words at `from` that are the path of a file which is
    /// there.
    fn longest(&self, from: usize, looks: &mut Looks) -> Option<Said<'t>> {
        let rest = head(&self.line[from..]);
        let blank = self.blanks.get(self.blanks.partition_point(|blank| *blank < from) + BLANKS);
        let near = blank.map_or(rest, |blank| &rest[..rest.len().min(blank - from)]);
        let slash = near.find('/')?;
        let rooted = ["/", "~/", "./", "../"].iter().any(|root| near.starts_with(root));
        let ends = if rooted { &self.all } else { &self.paths };
        let within = |far: usize| &ends[ends.partition_point(|end| *end <= from + slash)..ends.partition_point(|end| *end <= from + far)];
        if within(near.len()).is_empty() {
            return None;
        }
        // Behind a folder that is not there is nothing.
        within(looks.leads(near)).iter().rev().find_map(|end| {
            let words = &self.line[from..*end];
            let (path, line) = line_in(words);
            let name = &path[path.rfind('/')? + 1..];
            let kind = name.rfind('.').is_some_and(|dot| dot + 1 < name.len());
            if name.is_empty() || !(rooted || kind || line.is_some()) {
                return None;
            }
            looks.file(path).map(|there| Said { words, path, line, code: false, there: Some(there) })
        })
    }

    /// The word at `from`, where that reads as a name.
    fn word(&mut self, from: usize, looks: &mut Looks) -> Option<Said<'t>> {
        let rest = &self.line[from..];
        if rest.starts_with(['/', '~']) {
            return None;
        }
        if self.word <= from {
            let end = rest.find(|c: char| c.is_whitespace() || c.is_control() || ODD.contains(c)).unwrap_or(rest.len());
            // With the line it names.
            let lines = if rest[end..].starts_with(':') { rest[end..].find(|c: char| !(c.is_ascii_digit() || ":-–L".contains(c))).unwrap_or(rest.len() - end) } else { 0 };
            self.word = from + end + lines;
        }
        let far = self.word.min(from + head(rest).len());
        let ends = &self.names[self.names.partition_point(|end| *end <= from)..self.names.partition_point(|end| *end <= far)];
        ends.iter().rev().take(TRIED).find_map(|end| Said::open(&self.line[from..*end], false)).map(|said| Said { there: looks.file(said.path), ..said })
    }
}

/// As much of `text` as a path with its line can be long.
fn head(text: &str) -> &str {
    &text[..(0..=text.len().min(LONGEST)).rev().find(|&end| text.is_char_boundary(end)).unwrap_or(0)]
}

/// Whether the last letters of `text` may be the end of a file's name: what
/// is before them tells the rest (`named`).
fn reads(text: &str) -> bool {
    let from = text.char_indices().rev().take(64).take_while(|(_, c)| c.is_alphanumeric() || "_-.".contains(*c)).last().map_or(text.len(), |(at, _)| at);
    let last = &text[from..];
    named(last) || last.rsplit_once('.').is_some_and(|(_, end)| named(&format!("a.{end}")))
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
