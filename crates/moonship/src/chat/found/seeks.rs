//! Which command lines are a search and nothing else, and what each of their
//! lines says then: a place in a file, or a file. `rg -n todo src | head`,
//! `cd web && git grep -l App`, `find . -name '*.rs' | xargs grep -n main`. A
//! line that does more, or whose program would say it in another way, is none:
//! what it printed stands as it is.

use super::pattern::{Asked, Pattern, Written};
use crate::chat::ran::one_pipe;

/// What a command line looks for, and how it says what it found.
#[derive(Debug, Clone, Default)]
pub struct Seeks {
    /// The program that searches, which has its name before what goes wrong.
    program: String,
    /// It names files alone.
    pub files: bool,
    /// Behind the file stand the number of the line, and the column.
    pub numbers: bool,
    pub column: bool,
    /// The file stands over its places and not before each of them.
    pub heading: bool,
    /// Whether the file is named at each place; none where only what is there
    /// tells, as of `rg main X`, X being a file or a folder.
    pub named: Option<bool>,
    /// The one file or folder it looks in.
    pub only: Option<String>,
    /// Lines beside those that were found are among them.
    pub around: bool,
    /// How many lines it lets through at most.
    pub most: Option<usize>,
    /// Where the line goes first.
    pub folder: Option<String>,
    /// What stands before a path that is none of the disk's: `HEAD:src/a.rs`.
    pub beside: Vec<String>,
    /// What it looks for, where that is understood, and whether capitals
    /// were said to be the same.
    pub pattern: Option<Pattern>,
}

impl Seeks {
    /// Whether a line tells of no place: a file that could not be read, or one
    /// that is no text.
    pub fn aside(&self, line: &str) -> bool {
        line.strip_prefix(self.program.as_str()).is_some_and(|rest| rest.starts_with(": ")) || line.starts_with("[fd error]: ") || line.starts_with("Binary file ") && line.ends_with(" matches") || line.contains(": binary file matches")
    }
}

/// The options of a program and the words that are none.
struct Sorted {
    options: Vec<(String, Option<String>)>,
    words: Vec<String>,
}

impl Sorted {
    /// `short` are the letters that take a word along, `long` the names.
    fn of(words: &[String], short: &str, long: &[&str]) -> Sorted {
        let mut sorted = Sorted { options: Vec::new(), words: Vec::new() };
        let mut words = words.iter();
        while let Some(word) = words.next() {
            if word == "--" {
                sorted.options.push((word.clone(), None));
                sorted.words.extend(words.by_ref().cloned());
            } else if let Some(name) = word.strip_prefix("--") {
                let (name, value) = name.split_once('=').map_or((name, None), |(name, value)| (name, Some(value.to_owned())));
                let value = value.or_else(|| long.contains(&name).then(|| words.next().cloned()).flatten());
                sorted.options.push((name.to_owned(), value));
            } else if word.len() > 1 && word.starts_with('-') {
                let letters = &word[1..];
                if letters.bytes().all(|b| b.is_ascii_digit()) {
                    sorted.options.push(("NUM".into(), Some(letters.to_owned())));
                    continue;
                }
                for (at, letter) in letters.char_indices() {
                    if short.contains(letter) {
                        let rest = &letters[at + letter.len_utf8()..];
                        let value = if rest.is_empty() { words.next().cloned() } else { Some(rest.strip_prefix('=').unwrap_or(rest).to_owned()) };
                        sorted.options.push((letter.to_string(), value));
                        break;
                    }
                    sorted.options.push((letter.to_string(), None));
                }
            } else {
                sorted.words.push(word.clone());
            }
        }
        sorted
    }

    fn has(&self, names: &[&str]) -> bool {
        self.options.iter().any(|(name, _)| names.contains(&name.as_str()))
    }

    fn values(&self, names: &[&str]) -> Vec<String> {
        self.options.iter().filter(|(name, _)| names.contains(&name.as_str())).filter_map(|(_, value)| value.clone()).collect()
    }

    /// Which of two or more was said last.
    fn last<'a>(&self, names: &[&'a str]) -> Option<&'a str> {
        self.options.iter().rev().find_map(|(name, _)| names.iter().find(|n| *n == name).copied())
    }
}

/// The last part of a program's path.
fn program(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// Whether the shell makes something else of a word, or nobody knows what it
/// is: `src/*.rs`, `$DIR`, `{}` of `find` and `xargs`.
fn open(word: &str) -> bool {
    word.contains(['*', '?', '[', '$', '{', '~'])
}

const CONTEXT: [&str; 8] = ["A", "B", "C", "NUM", "after-context", "before-context", "context", "function-context"];

/// The pattern of a search and what it looks in, by the words that are no
/// options.
fn sought(sorted: &Sorted, seeks: &mut Seeks, how: Written, asked: Asked) -> Option<()> {
    let mut patterns = sorted.values(&["e", "regexp"]);
    let mut places = sorted.words.as_slice();
    if patterns.is_empty() && !sorted.has(&["f", "file"]) {
        let (first, rest) = places.split_first()?;
        patterns.push(first.clone());
        places = rest;
    }
    if !sorted.has(&["f", "file", "v", "invert-match"]) {
        seeks.pattern = Pattern::new(&patterns, how, asked);
    }
    seeks.around |= sorted.has(&CONTEXT);
    seeks.only = match places {
        [one] if !open(one) => Some(one.clone()),
        _ => None,
    };
    if seeks.named.is_none() && places.len() > 1 {
        seeks.named = Some(true);
    }
    Some(())
}

/// Whether its colours are asked for though nobody looks: they stand among
/// the letters then.
fn coloured(sorted: &Sorted) -> bool {
    sorted.values(&["color", "colour", "colors"]).iter().any(|when| matches!(when.as_str(), "always" | "ansi" | "force"))
}

fn grep(words: &[String], piped: bool) -> Option<Seeks> {
    const LONG: [&str; 14] = ["regexp", "file", "max-count", "after-context", "before-context", "context", "include", "exclude", "exclude-dir", "exclude-from", "label", "binary-files", "devices", "directories"];
    let sorted = Sorted::of(&words[1..], "efmABCdD", &LONG);
    if sorted.has(&["c", "count", "q", "quiet", "silent", "z", "null-data", "Z", "null", "v", "invert-match", "b", "byte-offset", "T", "initial-tab", "help", "V", "version"]) || coloured(&sorted) {
        return None;
    }
    let how = match sorted.last(&["E", "extended-regexp", "F", "fixed-strings", "P", "perl-regexp", "G", "basic-regexp"]) {
        Some("E" | "extended-regexp") => Written::Extended,
        Some("F" | "fixed-strings") => Written::Plain,
        Some("P" | "perl-regexp") => Written::Perl,
        Some(_) => Written::Basic,
        None => match program(&words[0]) {
            "egrep" | "zegrep" => Written::Extended,
            "fgrep" | "zfgrep" => Written::Plain,
            _ => Written::Basic,
        },
    };
    let asked = Asked { fold: sorted.has(&["i", "y", "ignore-case"]), word: sorted.has(&["w", "word-regexp"]), line: sorted.has(&["x", "line-regexp"]) };
    let deep = sorted.has(&["r", "R", "recursive", "dereference-recursive"]) || sorted.values(&["d", "directories"]).iter().any(|how| how == "recurse");
    let mut seeks = Seeks {
        files: sorted.has(&["l", "files-with-matches", "L", "files-without-match"]),
        numbers: sorted.has(&["n", "line-number"]),
        named: sorted.last(&["H", "with-filename", "h", "no-filename"]).map(|said| matches!(said, "H" | "with-filename")),
        ..Seeks::default()
    };
    let places = sought(&sorted, &mut seeks, how, asked).map(|()| sorted.words.len() - usize::from(!sorted.has(&["e", "regexp", "f", "file"])))?;
    match places {
        // It looks through the folder it stands in, or waits for words.
        0 if deep && !piped => seeks.named = seeks.named.or(Some(true)),
        0 if !piped => return None,
        _ => {}
    }
    Some(seeks)
}

fn rg(words: &[String], piped: bool) -> Option<Seeks> {
    const LONG: [&str; 36] = [
        "regexp", "file", "glob", "iglob", "type", "type-not", "type-add", "type-clear", "after-context", "before-context", "context", "max-count", "max-depth", "maxdepth", "max-columns", "max-filesize", "threads", "replace", "encoding", "sort", "sortr", "color", "colors", "engine", "path-separator", "pre",
        "pre-glob", "context-separator", "field-match-separator", "field-context-separator", "ignore-file", "hyperlink-format", "dfa-size-limit", "regex-size-limit", "generate", "hostname-bin",
    ];
    let sorted = Sorted::of(&words[1..], "efgtTABCmjMrEd", &LONG);
    let other = [
        "c", "count", "count-matches", "q", "quiet", "0", "null", "null-data", "json", "v", "invert-match", "r", "replace", "passthru", "passthrough", "stats", "debug", "trace", "type-list", "b", "byte-offset", "p", "pretty", "h", "help", "V", "version", "generate", "field-match-separator", "path-separator",
        "hyperlink-format",
    ];
    if sorted.has(&other) || coloured(&sorted) {
        return None;
    }
    if sorted.has(&["files"]) {
        return Some(Seeks { files: true, ..Seeks::default() });
    }
    let how = if sorted.has(&["F", "fixed-strings"]) { Written::Plain } else { Written::Perl };
    let vim = sorted.has(&["vimgrep"]);
    let mut seeks = Seeks {
        files: sorted.has(&["l", "files-with-matches", "files-without-match"]),
        numbers: vim || sorted.has(&["column"]) || matches!(sorted.last(&["n", "line-number", "N", "no-line-number"]), Some("n" | "line-number")),
        column: vim || sorted.has(&["column"]),
        heading: sorted.last(&["heading", "no-heading"]) == Some("heading"),
        named: sorted.last(&["H", "with-filename", "I", "no-filename", "vimgrep"]).map(|said| !matches!(said, "I" | "no-filename")),
        ..Seeks::default()
    };
    let asked = Asked { fold: smart(&sorted, false), word: sorted.has(&["w", "word-regexp"]), line: sorted.has(&["x", "line-regexp"]) };
    sought(&sorted, &mut seeks, how, asked)?;
    let places = sorted.words.len() - usize::from(!sorted.has(&["e", "regexp", "f", "file"]));
    if places == 0 && !piped {
        seeks.named = seeks.named.or(Some(true));
    }
    Some(seeks)
}

/// Whether capitals are the same to ripgrep and `ag`: where that is said, or
/// where the words have none and it is told to go by that.
fn smart(sorted: &Sorted, always: bool) -> bool {
    match sorted.last(&["i", "ignore-case", "s", "case-sensitive", "S", "smart-case"]) {
        Some("i" | "ignore-case") => true,
        Some("s" | "case-sensitive") => false,
        said => (said.is_some() || always) && !sorted.values(&["e", "regexp"]).iter().chain(sorted.words.first()).any(|pattern| pattern.contains(char::is_uppercase)),
    }
}

fn ag(words: &[String], piped: bool) -> Option<Seeks> {
    const LONG: [&str; 9] = ["after", "before", "context", "depth", "file-search-regex", "ignore", "ignore-dir", "max-count", "path-to-ignore"];
    let sorted = Sorted::of(&words[1..], "ABCGgmpW", &LONG);
    if sorted.has(&["c", "count", "v", "invert-match", "0", "null", "print0", "stats", "stats-only", "version", "help", "ackmate", "vimgrep", "color", "passthrough", "passthru", "match", "output", "f"]) {
        return None;
    }
    if sorted.has(&["g"]) {
        return Some(Seeks { files: true, ..Seeks::default() });
    }
    let how = if sorted.has(&["Q", "F", "literal", "fixed-strings"]) { Written::Plain } else { Written::Perl };
    let ack = program(&words[0]) != "ag";
    let mut seeks = Seeks {
        files: sorted.has(&["l", "L", "files-with-matches", "files-without-matches"]),
        numbers: ack || !sorted.has(&["nonumbers"]),
        column: sorted.has(&["column"]),
        heading: sorted.last(&["group", "heading", "nogroup", "noheading"]).is_some_and(|said| matches!(said, "group" | "heading")),
        named: sorted.last(&["H", "filename", "h", "nofilename", "with-filename", "no-filename"]).map(|said| matches!(said, "H" | "filename" | "with-filename")),
        around: sorted.has(&["after", "before"]),
        ..Seeks::default()
    };
    let asked = Asked { fold: smart(&sorted, !ack), word: sorted.has(&["w", "word-regexp"]), line: false };
    sought(&sorted, &mut seeks, how, asked)?;
    if sorted.words.len() == 1 && !piped {
        seeks.named = seeks.named.or(Some(true));
    }
    Some(seeks)
}

/// `git grep` and `git ls-files`, in the folder `-C` names.
fn git(words: &[String]) -> Option<Seeks> {
    let mut rest = &words[1..];
    let mut folder = None;
    loop {
        match rest {
            [option, to, more @ ..] if option == "-C" => {
                folder = Some(folder.map_or_else(|| to.clone(), |from: String| format!("{from}/{to}")));
                rest = more;
            }
            [option, _, more @ ..] if option == "-c" => rest = more,
            [option, more @ ..] if option == "--no-pager" || option == "-P" => rest = more,
            _ => break,
        }
    }
    let mut seeks = match rest.split_first().map(|(verb, rest)| (verb.as_str(), rest))? {
        ("ls-files", options) => {
            let sorted = Sorted::of(options, "xX", &["exclude", "exclude-from", "exclude-per-directory", "format", "abbrev"]);
            (!sorted.has(&["s", "stage", "t", "v", "f", "z", "u", "unmerged", "eol", "debug", "format", "resolve-undo"])).then_some(Seeks { files: true, ..Seeks::default() })?
        }
        ("grep", options) => {
            let sorted = Sorted::of(options, "efmABC", &["regexp", "file", "max-count", "max-depth", "after-context", "before-context", "context", "threads", "parent-basename"]);
            let other = ["c", "count", "q", "quiet", "z", "null", "v", "invert-match", "p", "show-function", "W", "function-context", "O", "open-files-in-pager", "and", "or", "not", "all-match"];
            if sorted.has(&other) || coloured(&sorted) {
                return None;
            }
            let how = match sorted.last(&["E", "extended-regexp", "F", "fixed-strings", "P", "perl-regexp", "G", "basic-regexp"]) {
                Some("E" | "extended-regexp") => Written::Extended,
                Some("F" | "fixed-strings") => Written::Plain,
                Some("P" | "perl-regexp") => Written::Perl,
                _ => Written::Basic,
            };
            let mut seeks = Seeks {
                files: sorted.has(&["l", "files-with-matches", "name-only", "L", "files-without-match"]),
                numbers: sorted.has(&["n", "line-number"]),
                column: sorted.has(&["column"]),
                heading: sorted.has(&["heading"]),
                named: Some(!sorted.has(&["h"])),
                ..Seeks::default()
            };
            let asked = Asked { fold: sorted.has(&["i", "ignore-case"]), word: sorted.has(&["w", "word-regexp"]), line: false };
            sought(&sorted, &mut seeks, how, asked)?;
            // A commit to look in is named before each path.
            seeks.beside = sorted.words.iter().skip(usize::from(!sorted.has(&["e", "f"]))).map(|word| format!("{word}:")).collect();
            seeks
        }
        _ => return None,
    };
    seeks.folder = folder;
    Some(seeks)
}

/// `find`, which prints every file it comes to, or has another search look
/// through them.
fn find(words: &[String]) -> Option<Seeks> {
    let says = |names: &[&str]| words.iter().position(|word| names.contains(&word.as_str()));
    if says(&["-print0", "-printf", "-fprint", "-fprintf", "-fls", "-ls", "-delete", "-ok", "-okdir", "-quit", "-execdir"]).is_some() {
        return None;
    }
    if let Some(at) = says(&["-exec"]) {
        let end = at + 1 + words[at + 1..].iter().position(|word| word == ";" || word == "+")?;
        // Only what the other one says, and nothing after it.
        if end + 1 != words.len() {
            return None;
        }
        let seeks = searches(&words[at + 1..end], true)?;
        // Of one file at a time nobody says which it was.
        return (seeks.files || seeks.named == Some(true) || words[end] == "+").then_some(seeks);
    }
    Some(Seeks { files: true, ..Seeks::default() })
}

fn fd(words: &[String]) -> Option<Seeks> {
    let sorted = Sorted::of(&words[1..], "detESocjxX", &["max-depth", "min-depth", "exact-depth", "exclude", "type", "extension", "size", "owner", "color", "threads", "changed-within", "changed-before", "base-directory", "search-path", "max-results", "ignore-file", "path-separator", "format"]);
    let other = ["l", "list-details", "x", "exec", "X", "exec-batch", "0", "print0", "q", "quiet", "h", "help", "V", "version", "format", "path-separator"];
    (!sorted.has(&other) && !coloured(&sorted)).then(|| Seeks { files: true, folder: sorted.values(&["base-directory"]).pop(), ..Seeks::default() })
}

/// The search that a command is, `piped` where it is handed words or files by
/// another.
fn searches(words: &[String], piped: bool) -> Option<Seeks> {
    let name = program(words.first()?);
    let mut seeks = known(name, words, piped)?;
    if seeks.program.is_empty() {
        seeks.program = name.to_owned();
    }
    // Files have no line, and nothing before it.
    if seeks.files {
        (seeks.numbers, seeks.column, seeks.heading, seeks.around, seeks.named) = (false, false, false, false, None);
    }
    Some(seeks)
}

fn known(name: &str, words: &[String], piped: bool) -> Option<Seeks> {
    match name {
        "grep" | "egrep" | "fgrep" | "ggrep" | "zgrep" | "bzgrep" | "xzgrep" => grep(words, piped),
        "rg" | "ripgrep" => rg(words, piped),
        "ag" | "ack" | "ack-grep" => ag(words, piped),
        "git" => git(words),
        "find" | "gfind" if !piped => find(words),
        "fd" | "fdfind" if !piped => fd(words),
        _ => None,
    }
}

/// `xargs` with the search it runs over the files it is handed.
fn handed(words: &[String]) -> Option<Seeks> {
    let mut rest = &words[1..];
    while let Some(word) = rest.first().filter(|word| word.starts_with('-')) {
        let takes = matches!(word.as_str(), "-n" | "-P" | "-I" | "-J" | "-L" | "-s" | "-d" | "-a" | "-E" | "-R" | "--max-args" | "--max-procs" | "--delimiter" | "--arg-file" | "--replace");
        rest = rest.get(1 + usize::from(takes)..)?;
    }
    searches(rest, true)
}

/// Whether a command lets the lines of the one before it through as they are,
/// or some of them; and how many at most.
fn lets_through(words: &[String]) -> Option<Option<usize>> {
    let (name, rest) = words.split_first()?;
    let plain = |sorted: &Sorted| sorted.words.is_empty();
    match program(name) {
        "head" | "tail" => {
            let sorted = Sorted::of(rest, "nc", &["lines", "bytes"]);
            if sorted.has(&["c", "bytes", "f", "F", "follow", "v", "verbose", "z"]) || !plain(&sorted) {
                return None;
            }
            match sorted.values(&["n", "lines", "NUM"]).pop() {
                None => Some(Some(10)),
                // From a line on, or all but the last ones.
                Some(from) if from.starts_with(['+', '-']) => Some(None),
                Some(most) => most.parse().ok().map(Some),
            }
        }
        "sort" => {
            let sorted = Sorted::of(rest, "kStTo", &["key", "field-separator", "buffer-size", "temporary-directory", "output", "parallel"]);
            (!sorted.has(&["o", "output", "z", "c", "C", "check"]) && plain(&sorted)).then_some(None)
        }
        "uniq" => rest.iter().all(|word| word == "-u" || word == "-i").then_some(None),
        "cat" | "tee" => rest.iter().all(|word| !word.starts_with('-') && name != "cat").then_some(None),
        // The beginning of each line.
        "cut" => {
            let sorted = Sorted::of(rest, "cbdf", &["characters", "bytes"]);
            let kept = sorted.values(&["c", "b", "characters", "bytes"]).pop()?;
            let last = kept.strip_prefix("1-").or_else(|| kept.strip_prefix('-'))?;
            (last.parse::<usize>().is_ok_and(|last| last >= 40) && !sorted.has(&["d", "f"])).then_some(None)
        }
        "sed" => match rest {
            [quiet, lines] if quiet == "-n" => {
                let (from, to) = lines.strip_suffix('p')?.split_once(',')?;
                let (from, to) = (from.parse::<usize>().ok()?, to.parse::<usize>().ok()?);
                Some(Some((to + 1).checked_sub(from)?))
            }
            _ => None,
        },
        "grep" | "egrep" | "fgrep" | "rg" => {
            let sorted = Sorted::of(rest, "efmABC", &["regexp", "file", "max-count"]);
            let other = ["n", "line-number", "c", "count", "o", "only-matching", "l", "L", "q", "quiet", "H", "b", "r", "replace", "A", "B", "C", "NUM", "z", "Z"];
            let words = sorted.words.len() + sorted.values(&["e", "regexp", "f", "file"]).len();
            (!sorted.has(&other) && !coloured(&sorted) && words == 1).then_some(None)
        }
        _ => None,
    }
}

/// What a command line looks for, where that is all it does.
pub fn seeks(line: &str) -> Option<Seeks> {
    let (folder, pipe) = one_pipe(line)?;
    // The last search is the one whose lines are seen: the ones before it
    // only hand it files.
    let handing = pipe.iter().rposition(|words| words.first().is_some_and(|word| program(word) == "xargs"));
    let (mut seeks, rest) = match handing {
        Some(0) => return None,
        Some(at) => (handed(&pipe[at])?, &pipe[at + 1..]),
        None => (searches(pipe.first()?, false)?, &pipe[1..]),
    };
    for words in rest {
        if let Some(most) = lets_through(words)? {
            seeks.most = Some(seeks.most.map_or(most, |known| known.min(most)));
        }
    }
    seeks.folder = match (folder, seeks.folder.take()) {
        (Some(first), Some(then)) => Some(format!("{first}/{then}")),
        (first, then) => first.or(then),
    };
    Some(seeks)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How `line` says what it found, in short; "none" where it is no search.
    fn told(line: &str) -> String {
        let Some(seeks) = seeks(line) else { return "none".into() };
        let mut told = vec![if seeks.files { "files" } else { "lines" }.to_owned()];
        for (is, name) in [(seeks.numbers, "numbers"), (seeks.column, "column"), (seeks.heading, "heading"), (seeks.around, "around"), (seeks.named == Some(true), "named"), (seeks.named == Some(false), "bare")] {
            told.extend(is.then(|| name.to_owned()));
        }
        told.extend(seeks.only.map(|only| format!("in {only}")));
        told.extend(seeks.most.map(|most| format!("at most {most}")));
        told.extend(seeks.folder.map(|folder| format!("from {folder}")));
        told.extend(seeks.pattern.is_some().then(|| "marked".to_owned()));
        told.join(", ")
    }

    #[test]
    fn a_line_that_only_searches_is_known_with_how_it_says_what_it_found() {
        for (line, is) in [
            (r#"grep -rn "fn main" src"#, "lines, numbers, in src, marked"),
            ("grep -rn 'fn main' src tests", "lines, numbers, named, marked"),
            ("grep -rn main", "lines, numbers, named, marked"),
            ("grep main src/a.rs", "lines, in src/a.rs, marked"),
            ("grep -n main src/*.rs", "lines, numbers, marked"),
            ("grep -hn main a.rs b.rs", "lines, numbers, bare, marked"),
            ("grep -rnE 'a|b' --include='*.rs' . 2>/dev/null | head -20", "lines, numbers, in ., at most 20, marked"),
            ("grep -rn -A3 main src", "lines, numbers, around, in src, marked"),
            ("grep -5 -n main src/a.rs", "lines, numbers, around, in src/a.rs, marked"),
            ("grep -rl main src | sort", "files, in src, marked"),
            ("/usr/bin/grep -rn -e a -e b src", "lines, numbers, in src, marked"),
            ("rg main", "lines, named, marked"),
            ("rg -n --type rust 'struct \\w+' crates | head", "lines, numbers, in crates, at most 10, marked"),
            ("rg --no-heading -n -g '!target' main . || true", "lines, numbers, in ., marked"),
            ("rg -n --heading main", "lines, numbers, heading, named, marked"),
            ("rg --vimgrep main src", "lines, numbers, column, named, in src, marked"),
            ("rg --files -g '*.rs' | rg -v target", "files"),
            ("rg -l main src/", "files, in src/, marked"),
            ("rg -n '(?=look)' src", "lines, numbers, in src"),
            ("cd web && rg -n App src | sort -u | head -n 5", "lines, numbers, in src, at most 5, from web, marked"),
            ("cd web; git grep -n App", "lines, numbers, named, from web, marked"),
            ("git -C web grep -l App -- src", "files, in src, from web, marked"),
            ("git ls-files '*.rs' | grep feed", "files"),
            ("find . -name '*.rs' -not -path './target/*' | head -50", "files, at most 50"),
            ("find src -name '*.rs' | xargs grep -n main", "lines, numbers, marked"),
            ("find . -type f -print0 | xargs -0 grep -ln main", "files, marked"),
            ("git diff --name-only | xargs -n 20 rg -Hn main", "lines, numbers, named, marked"),
            ("find src -name '*.rs' -exec grep -n main {} +", "lines, numbers, marked"),
            (r"find src -name '*.rs' -exec grep -l main {} \;", "files, marked"),
            (r"find src -name '*.rs' -exec grep -n main {} \;", "none"),
            ("fd -e rs feed src", "files"),
            ("ag App web", "lines, numbers, in web, marked"),
            ("timeout 20 grep -rn main src | cut -c1-200 | sed -n '1,40p'", "lines, numbers, in src, at most 40, marked"),
        ] {
            assert_eq!(told(line), is, "{line}");
        }
    }

    #[test]
    fn a_line_that_does_more_or_says_it_in_another_way_is_no_search() {
        for line in [
            "grep -rn main src; grep -rn test src",
            "grep -rn main src && cargo test",
            "grep -c main src/a.rs",
            "grep -rn main src | wc -l",
            "grep -rn main src | awk -F: '{print $1}'",
            "grep -rn main src > found.txt",
            "grep -q main src/a.rs",
            "grep -v main src/a.rs",
            "grep main",
            "cat src/a.rs | grep main",
            "ps aux | grep moonship",
            "cargo test 2>&1 | grep FAILED",
            "rg --json main",
            "rg -c main",
            "rg main -r other",
            "rg --color=always main",
            "find . -name '*.tmp' -delete",
            "find . -name '*.rs' -exec rustfmt {} +",
            "fd -x rm",
            "git log --grep main",
            "git grep -c main",
            "ls src",
            "for f in *.rs; do grep -n main $f; done",
            "grep -rn \"$(cat words)\" src",
            "(cd web && rg main) | rg -n x",
            "",
        ] {
            assert_eq!(told(line), "none", "{line}");
        }
    }
}
