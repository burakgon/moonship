//! A command line taken apart, as far as that can be said for certain: which
//! programs stand in it, which of them test or check something, whose the
//! line's exit status is, and how much of what each printed is in sight.
//!
//! What cannot be taken apart, a loop, a here-document, `$(…)`, is one
//! command nobody knows; so is a program this has never heard of. Both may
//! have run tests, and are never said to have run none.

use super::ends::{self, Tool};
use super::sieve;
use crate::projects::actions::icon_of;
use std::path::PathBuf;

/// What a run looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Tests,
    Build,
    Types,
    Lint,
    Format,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Tests => "tests",
            Kind::Build => "build",
            Kind::Types => "types",
            Kind::Lint => "lint",
            Kind::Format => "format",
        }
    }
}

/// Why nobody knows how a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// The status told is this program's, which its output went through.
    Piped(String),
    /// Others ran in the same line.
    Joined,
    /// The agent tells none.
    Untold,
}

/// How a line, or a command in it, ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// With this status, its own.
    With(i64),
    /// Not with 0; with what is not known.
    Failed,
    /// It was ended before it did.
    Cut,
    Hidden(Why),
}

/// How much of what a command printed is in sight, the least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sight {
    Nothing,
    /// Some of its lines.
    Some,
    /// Some of its lines, and each that tells of an error.
    Errors,
    /// Its end.
    End,
    Whole,
}

/// Whose words stand among those of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Among {
    /// Its own alone.
    Own,
    /// Those of others, which had ended before it began: the last are its.
    Last,
    /// Those of so many runs of one tool, one after the other: it is this one
    /// of them, counted from 0.
    Runs(usize, usize),
    /// Those of others, and nothing tells them apart.
    Others,
}

/// What was done with Git that hooks of the repository's run with: in which
/// folder, and Git's own word for it, `commit`.
pub type Hooked = (String, String);

/// One command of a line: a test or a check, or another.
#[derive(Debug, Clone)]
pub struct Part {
    /// What it looked at, and the tool whose last lines say how it ended.
    pub check: Option<(Kind, Tool)>,
    /// The line's own words for it, with its pipe, on one line; of a test or
    /// a check in none of the chat's folders after the `cd` that leads there.
    pub text: String,
    /// The same without that `cd`.
    pub alone: String,
    /// What it is called with, without what only stands before it.
    pub words: Vec<String>,
    /// What has to be there for it to begin: itself, what stands before it,
    /// the folder a `cd` before it goes to, files it names by a pattern.
    pub needs: Vec<String>,
    /// What the line sets for it alone: `FAST=1`.
    pub set: Vec<String>,
    /// The folder it ran in, as far as the line says it.
    pub here: String,
    pub end: End,
    pub sight: Sight,
    /// No more of its lines than these, `tail -5`.
    pub rows: Option<usize>,
    pub among: Among,
    /// What the line prints itself before and after it, as `echo "== web"`,
    /// and nothing else does: its words stand between these.
    pub between: (Option<String>, Option<String>),
    /// Another that compiles with cargo stands in the line.
    pub beside: bool,
    /// What it printed about errors is not in sight.
    pub quiet: bool,
    /// That goes where the rest does (`2>&1`), and stands in its place there.
    pub both: bool,
    /// It may not have come to its end: a time limit of its own was up
    /// (`timeout 600`), or it ran behind the line (`&`).
    pub limited: bool,
    behind: bool,
    /// What it is called if it writes files, `cargo fmt`, and whether all of
    /// these are surely outside the chat's folder.
    pub writes: Option<String>,
    pub away: bool,
    /// What it works on may be outside the chat's folder.
    pub abroad: bool,
    /// It may have run tests nobody sees.
    pub unknown: bool,
    /// It looks anew at every change of the files, until somebody stops it.
    pub watches: bool,
    /// Its name says that it checks something and not what: `make check`. Its
    /// own words may tell of tests.
    pub open: bool,
    /// Nothing of it is worth a word: `cd`, `echo`.
    pub idle: bool,
    /// It only takes in what one before it in its pipe printed.
    pub follows: bool,
    /// The commands `&&` holds together that go no further if it fails, and
    /// those it is one of.
    pub breaks: Option<usize>,
    pub held: Vec<usize>,
    pub hooks: Option<Hooked>,
    /// It prints what others wrote.
    prints: bool,
    pipe: usize,
    into: Vec<String>,
}

/// What a line is made of.
#[derive(Debug)]
enum Node {
    One(One),
    Pipe(Vec<Node>),
    And(Vec<Node>),
    Or(Box<(Node, Node)>),
    Then(Vec<Node>),
    /// A shell of its own, and whether its errors go where the rest does.
    Within(Box<Node>, bool),
    Behind(Box<Node>),
}

/// A command as it is written: its words, and where its output goes.
#[derive(Debug, Default)]
struct One {
    words: Vec<String>,
    /// Each file with what it printed; without a name one that had more
    /// before.
    into: Vec<String>,
    /// The last of them by its name, but for `/dev/null` and its like.
    file: Option<String>,
    quiet: bool,
    both: bool,
    /// Where it stands in the line, and where its last word does.
    from: usize,
    to: usize,
    last: usize,
}

#[derive(Debug, PartialEq)]
enum Token {
    Word(String, usize, usize),
    /// Output, or errors, or both, into a file, after what that had (`>>`).
    Into { file: String, after: bool, output: bool, errors: bool, to: usize },
    /// Both go one way (`2>&1`).
    Both(usize),
    Op(&'static str),
}

/// The words and signs of a line; none where it cannot be read so.
fn tokens(line: &str) -> Option<Vec<Token>> {
    let all: Vec<(usize, char)> = line.char_indices().collect();
    let at = |n: usize| all.get(n).map(|c| c.1);
    let place = |n: usize| all.get(n).map_or(line.len(), |c| c.0);
    // A word from `n` on, without its quotes, and where it ends.
    let word = |mut n: usize| -> Option<(String, usize)> {
        let mut text = String::new();
        while let Some(c) = at(n) {
            match c {
                '\\' => {
                    if at(n + 1).is_some_and(|c| c != '\n') {
                        text.extend(at(n + 1));
                    }
                    n += 1;
                }
                '\'' => {
                    n += 1;
                    while at(n)? != '\'' {
                        text.extend(at(n));
                        n += 1;
                    }
                }
                '"' => {
                    n += 1;
                    loop {
                        match at(n)? {
                            '"' => break,
                            '\\' if matches!(at(n + 1), Some('"' | '\\' | '$' | '`')) => {
                                n += 1;
                                text.extend(at(n));
                            }
                            '`' => return None,
                            '$' if at(n + 1) == Some('(') => return None,
                            c => text.push(c),
                        }
                        n += 1;
                    }
                }
                '`' => return None,
                '$' if matches!(at(n + 1), Some('(' | '\'')) => return None,
                c if c.is_whitespace() || matches!(c, '|' | '&' | ';' | '(' | ')' | '<' | '>') => break,
                c => text.push(c),
            }
            n += 1;
        }
        Some((text, n))
    };
    let mut out = Vec::new();
    let mut n = 0;
    while let Some(c) = at(n) {
        let next = at(n + 1);
        match c {
            '\n' => {
                out.push(Token::Op(";"));
                n += 1;
            }
            '\\' if next == Some('\n') => n += 2,
            c if c.is_whitespace() => n += 1,
            '#' => {
                while at(n).is_some_and(|c| c != '\n') {
                    n += 1;
                }
            }
            '&' if next == Some('&') => {
                out.push(Token::Op("&&"));
                n += 2;
            }
            '|' if next == Some('|') => {
                out.push(Token::Op("||"));
                n += 2;
            }
            '|' => {
                if next == Some('&') {
                    out.push(Token::Both(place(n)));
                }
                out.push(Token::Op("|"));
                n += if next == Some('&') { 2 } else { 1 };
            }
            ';' if next == Some(';') => return None,
            ';' | '(' | ')' => {
                out.push(Token::Op(match c {
                    ';' => ";",
                    '(' => "(",
                    _ => ")",
                }));
                n += 1;
            }
            '&' if next != Some('>') => {
                out.push(Token::Op("&"));
                n += 1;
            }
            '&' | '>' | '<' | '0'..='9' if c != '<' && !c.is_ascii_digit() || c == '<' || matches!(next, Some('>' | '<')) => {
                // `2>&1`, `>file`, `&>file`, `2>/dev/null`, `<file`.
                let errors = c == '2';
                let both = c == '&';
                if both || c.is_ascii_digit() {
                    n += 1;
                }
                let reads = at(n) == Some('<');
                n += 1;
                if reads && at(n) == Some('<') || at(n) == Some('(') {
                    return None;
                }
                let adds = at(n) == Some('>');
                if adds || at(n) == Some('|') {
                    n += 1;
                }
                if at(n) == Some('&') {
                    n += 1;
                    let (to, end) = word(n)?;
                    n = end;
                    if to.chars().all(|c| c.is_ascii_digit() || c == '-') {
                        out.push(Token::Both(place(n)));
                    } else {
                        out.push(Token::Into { file: to, after: false, output: true, errors: true, to: place(n) });
                    }
                    continue;
                }
                while at(n).is_some_and(|c| c == ' ' || c == '\t') {
                    n += 1;
                }
                let (file, end) = word(n)?;
                if file.is_empty() {
                    return None;
                }
                n = end;
                if !reads {
                    out.push(Token::Into { file, after: adds, output: both || !errors, errors: both || errors, to: place(n) });
                }
            }
            _ => {
                let from = place(n);
                let (text, end) = word(n)?;
                n = end;
                out.push(Token::Word(text, from, place(n)));
            }
        }
    }
    Some(out)
}

/// Words that begin what is not taken apart.
const SCRIPT: [&str; 16] = ["if", "for", "while", "until", "case", "select", "function", "then", "else", "elif", "do", "{", "}", "!", "[[", "coproc"];

/// A line of more than this, with more commands, or with more signs that hold
/// others within them, is not taken apart: no person and no agent writes one,
/// and whoever reads it goes one step down for each of these signs.
const LONGEST: usize = 16 * 1024;
const COMMANDS: usize = 200;
const DEEPEST: usize = 64;

struct Reader {
    tokens: Vec<Token>,
    at: usize,
}

impl Reader {
    fn op(&self) -> Option<&'static str> {
        match self.tokens.get(self.at) {
            Some(Token::Op(op)) => Some(op),
            _ => None,
        }
    }

    fn lines(&mut self, within: bool) -> Option<Node> {
        let mut all = Vec::new();
        loop {
            while self.op() == Some(";") {
                self.at += 1;
            }
            if self.at >= self.tokens.len() || within && self.op() == Some(")") {
                break;
            }
            let node = self.chain()?;
            match self.op() {
                Some("&") => {
                    self.at += 1;
                    all.push(Node::Behind(Box::new(node)));
                }
                Some(";") => all.push(node),
                Some(")") if within => all.push(node),
                None if self.at >= self.tokens.len() => all.push(node),
                _ => return None,
            }
        }
        Some(if all.len() == 1 { all.pop()? } else { Node::Then(all) })
    }

    fn chain(&mut self) -> Option<Node> {
        let mut node = self.pipe()?;
        while let Some(op @ ("&&" | "||")) = self.op() {
            self.next_line();
            let right = self.pipe()?;
            node = match (op, node) {
                ("&&", Node::And(mut all)) => {
                    all.push(right);
                    Node::And(all)
                }
                ("&&", left) => Node::And(vec![left, right]),
                (_, left) => Node::Or(Box::new((left, right))),
            };
        }
        Some(node)
    }

    /// Past a sign after which the line may go on in the next.
    fn next_line(&mut self) {
        self.at += 1;
        while self.op() == Some(";") {
            self.at += 1;
        }
    }

    fn pipe(&mut self) -> Option<Node> {
        let mut all = vec![self.one()?];
        while self.op() == Some("|") {
            self.next_line();
            all.push(self.one()?);
        }
        Some(if all.len() == 1 { all.pop()? } else { Node::Pipe(all) })
    }

    fn one(&mut self) -> Option<Node> {
        if self.op() == Some("(") {
            self.at += 1;
            let node = self.lines(true)?;
            if self.op() != Some(")") {
                return None;
            }
            self.at += 1;
            // Where the output of all of them goes is not followed.
            return match self.tokens.get(self.at) {
                Some(Token::Into { .. } | Token::Word(..)) => None,
                Some(Token::Both(_)) => {
                    self.at += 1;
                    Some(Node::Within(Box::new(node), true))
                }
                _ => Some(Node::Within(Box::new(node), false)),
            };
        }
        let mut one = One { from: usize::MAX, ..One::default() };
        loop {
            match self.tokens.get(self.at) {
                Some(Token::Word(text, from, to)) => {
                    if one.words.is_empty() && SCRIPT.contains(&text.as_str()) {
                        return None;
                    }
                    one.from = one.from.min(*from);
                    (one.to, one.last) = (*to, *to);
                    one.words.push(text.clone());
                }
                Some(Token::Into { file, after, output, errors, to }) => {
                    if *output {
                        // Written after what a file had, its words stand among
                        // others: nothing that shows it shows these alone.
                        one.into.push(if *after { String::new() } else { file.clone() });
                        one.file = Some(file.clone()).filter(|file| !file.starts_with("/dev/"));
                    }
                    one.quiet |= *errors && !*output;
                    one.to = *to;
                }
                Some(Token::Both(to)) => (one.to, one.both) = (one.to.max(*to), true),
                // A function of its own.
                Some(Token::Op("(")) => return None,
                _ => break,
            }
            self.at += 1;
        }
        (!one.words.is_empty()).then_some(Node::One(one))
    }
}

/// A command without what only stands before it: what is set for it, and the
/// folder it is told to run in (`env -C web`).
struct Bare {
    run: Runs,
    set: Vec<String>,
    folder: Option<String>,
}

enum Runs {
    Words(Vec<String>),
    /// A shell given a script: what it says, and whether it ends at the first
    /// failure and tells a pipe's.
    Script { text: String, ends: bool, pipes: bool },
}

/// What runs the commands of a project by their names, and programs too
/// (`pdm run test`, `uv run pytest`).
const RUNNERS: [&str; 5] = ["uv", "poetry", "pipenv", "pdm", "rye"];
/// Options of these, and of `bundle`, that take the next word along.
const RUNNERS_WITH: [&str; 18] = ["--with", "--with-requirements", "--extra", "--group", "--python", "-p", "--package", "--directory", "-C", "--project", "-P", "--env-file", "--config-file", "--config", "--cache-dir", "--index", "--gemfile", "--only-group"];
/// Words that only stand before a command, whichever it is.
const BEFORE: [&str; 15] = ["env", "timeout", "gtimeout", "time", "nohup", "caffeinate", "stdbuf", "exec", "command", "nice", "xcrun", "npx", "bunx", "pnpx", "bundle"];
const SHELLS: [&str; 5] = ["bash", "sh", "zsh", "dash", "ksh"];

pub fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// A program's own name: `vitest` of `./node_modules/.bin/vitest` and of
/// `vitest@3`.
pub fn name_of(word: &str) -> &str {
    let name = word.rsplit('/').next().unwrap_or(word);
    match name.rfind('@') {
        Some(at) if at > 0 => &name[..at],
        _ => name,
    }
}

/// Settings that say how a command prints, how fast it goes, where it builds or
/// finds its code: they are no part of what was run.
fn about_printing(set: &str) -> bool {
    matches!(set.split('=').next(), Some("CARGO_TARGET_DIR" | "CARGO_INCREMENTAL" | "CARGO_BUILD_JOBS" | "RUST_TEST_THREADS" | "PYTHONPATH" | "PYTHONDONTWRITEBYTECODE" | "TMPDIR" | "RUST_BACKTRACE" | "RUST_LOG" | "FORCE_COLOR" | "NO_COLOR" | "CLICOLOR" | "CLICOLOR_FORCE" | "CARGO_TERM_COLOR" | "CARGO_TERM_PROGRESS_WHEN" | "PYTHONUNBUFFERED" | "TERM" | "COLUMNS" | "LINES" | "PAGER" | "GIT_PAGER"))
}

/// Takes the first of `words` away, then its options, of which `valued` take
/// the next word along: these are told, each with its word.
fn options(words: &mut Vec<String>, valued: &[&str]) -> Vec<(String, String)> {
    let mut told = Vec::new();
    words.remove(0);
    while words.first().is_some_and(|w| w.len() > 1 && w.starts_with('-')) {
        let option = words.remove(0);
        if option == "--" {
            break;
        }
        let (name, value) = option.split_once('=').map_or((option.as_str(), None), |(name, value)| (name, Some(value.to_owned())));
        if valued.contains(&name)
            && let Some(value) = value.or_else(|| (!words.is_empty()).then(|| words.remove(0)))
        {
            told.push((name.to_owned(), value));
        }
    }
    told
}

/// Takes the words before a command away: `A=b`, `env`, `timeout 600`,
/// `time`, `nice`, `xcrun`, `npx`, `pnpm exec`, `uv run`, `python -m`.
fn bare(words: &[String]) -> Bare {
    let mut words: Vec<String> = words.to_vec();
    let mut set: Vec<String> = Vec::new();
    // What makes it another run than one without: its folder, its Python.
    let mut told: Vec<(String, String)> = Vec::new();
    let mut run = None;
    for _ in 0..12 {
        while words.first().is_some_and(|w| assigns(w)) {
            let one = words.remove(0);
            if !about_printing(&one) {
                set.push(one);
            }
        }
        let Some(first) = words.first().map(|w| name_of(w).to_owned()) else { break };
        let second = words.get(1).map(String::as_str).unwrap_or_default().to_owned();
        match first.as_str() {
            "env" if words.len() > 1 => told.extend(options(&mut words, &["-u", "--unset", "-C", "--chdir"])),
            "timeout" | "gtimeout" => {
                options(&mut words, &["-k", "--kill-after", "-s", "--signal"]);
                if !words.is_empty() {
                    words.remove(0);
                }
            }
            "time" | "nohup" | "caffeinate" | "stdbuf" | "exec" => drop(options(&mut words, &[])),
            "command" if !matches!(second.as_str(), "-v" | "-V") => drop(options(&mut words, &[])),
            "nice" => drop(options(&mut words, &["-n"])),
            "xcrun" => told.extend(options(&mut words, &["--sdk", "-sdk", "--toolchain", "-toolchain"])),
            // It gives a manager of packages the version a project asks for.
            "corepack" if matches!(second.as_str(), "npm" | "pnpm" | "yarn") => drop(words.remove(0)),
            "npx" | "bunx" | "pnpx" | "npm" | "pnpm" | "yarn" | "bun" if first.ends_with('x') || matches!(second.as_str(), "exec" | "dlx" | "x") => {
                if !first.ends_with('x') {
                    words.remove(0);
                }
                let own = options(&mut words, &["-p", "--package", "-c", "--call"]);
                // A line of a shell's, as one word.
                if let Some((_, text)) = own.iter().find(|(name, _)| matches!(name.as_str(), "-c" | "--call")) {
                    run = Some(Runs::Script { text: text.clone(), ends: false, pipes: false });
                    break;
                }
                told.extend(own);
            }
            runner if RUNNERS.contains(&runner) || runner == "bundle" => {
                let mut rest = words.clone();
                told.extend(options(&mut rest, &RUNNERS_WITH));
                let verb = if runner == "bundle" { "exec" } else { "run" };
                if rest.first().is_none_or(|word| word != verb) {
                    // What it does itself.
                    rest.insert(0, first);
                    words = rest;
                    break;
                }
                let module = rest.iter().skip(1).take_while(|w| w.starts_with('-')).any(|w| w == "-m" || w == "--module");
                told.extend(options(&mut rest, &RUNNERS_WITH));
                words = rest;
                if module && !words.is_empty() {
                    words.splice(..0, ["python".to_owned(), "-m".to_owned()]);
                }
                if runner != "bundle" && by_a_name(&words) {
                    words.splice(..0, [first, verb.to_owned()]);
                    break;
                }
            }
            "go" if second == "-C" && words.len() > 2 => {
                told.push((second, words.remove(2)));
                words.remove(1);
                break;
            }
            name if python(name) => {
                let mut n = 1;
                while words.get(n).is_some_and(|w| matches!(w.as_str(), "-u" | "-B" | "-I" | "-s" | "-E" | "-O")) {
                    n += 1;
                }
                if words.get(n).map(String::as_str) != Some("-m") || words.len() < n + 2 {
                    break;
                }
                words.drain(..=n);
                break;
            }
            shell if SHELLS.contains(&shell) => {
                let (mut n, mut ends, mut pipes) = (1, false, false);
                // It only looks at how the script is written.
                if only_reads(&words) {
                    break;
                }
                while let Some(option) = words.get(n).filter(|w| w.starts_with('-') && !w.starts_with("--")).cloned() {
                    ends |= option.contains('e');
                    n += 1;
                    if option.contains('o') {
                        pipes |= words.get(n).is_some_and(|w| w == "pipefail");
                        ends |= words.get(n).is_some_and(|w| w == "errexit");
                        n += 1;
                    }
                    if option.contains('c') {
                        run = words.get(n).map(|script| Runs::Script { text: script.clone(), ends, pipes });
                        break;
                    }
                }
                if run.is_some() {
                    break;
                }
                // Without a file it runs what it is told on its way in.
                if n < words.len() {
                    words.drain(..n);
                }
                break;
            }
            _ => break,
        }
    }
    let mut folder: Option<String> = None;
    for (name, value) in told {
        if matches!(name.as_str(), "-C" | "--chdir" | "--directory") {
            folder = Some(folder.map_or(value.clone(), |from| into_folder(&from, &value)));
        } else {
            set.push(format!("{name} {value}"));
        }
    }
    Bare { run: run.unwrap_or(Runs::Words(words)), set, folder }
}

/// Whether a shell is asked to read a script and to run nothing of it:
/// `bash -n run.sh`.
fn only_reads(words: &[String]) -> bool {
    words.iter().skip(1).take_while(|w| w.starts_with('-')).any(|w| !w.starts_with("--") && w.contains('n'))
}

/// Whether a runner runs a command of the project's own by these words: the
/// first is no program known here, or one of the system's whose name a
/// project gives to a command of its own (`pdm run test`).
fn by_a_name(words: &[String]) -> bool {
    let Some(first) = words.first().map(String::as_str) else { return false };
    let program = first.contains(['/', '.']) || interprets(first) || BEFORE.contains(&first) || SHELLS.contains(&first) || matches!(first, "make" | "gmake" | "just");
    matches!(first, "test" | "fmt" | "sync" | "open" | "clear" | "export" | "diff" | "patch" | "split") || !program && what(&words[..1], "").unknown
}

/// Whether python is given a file that holds tests for pytest, by its name:
/// it runs none of them itself, unless the file says so at its end.
pub fn holds_tests(words: &[String]) -> bool {
    let file = words.iter().skip(1).find(|w| !w.starts_with('-')).and_then(|w| w.rsplit('/').next()?.strip_suffix(".py"));
    words.first().is_some_and(|w| python(name_of(w))) && file.is_some_and(|name| name.starts_with("test_") || name.ends_with("_test"))
}

/// Whether these words have a test or a check look anew at every change of the
/// files. What `-w` means only the program says: of jest it is how many work at
/// once.
fn watches(words: &[String]) -> bool {
    let after = |programs: &[&str], flags: &[&str]| words.iter().skip_while(|word| !programs.contains(&name_of(word))).skip(1).any(|word| flags.contains(&word.as_str()));
    words.iter().any(|word| matches!(word.as_str(), "--watch" | "--watch=true" | "--watchAll" | "--watchAll=true" | "--ui"))
        || after(&["tsc", "vue-tsc", "mocha", "ava", "vite"], &["-w"])
        || after(&["vitest"], &["watch", "dev"])
        || after(&["gradle", "gradlew"], &["-t", "--continuous"])
}

/// Whether a program known to run no tests serves pages, until somebody stops
/// it.
pub fn serves(words: &[String]) -> bool {
    words.iter().any(|word| matches!(name_of(word), "vite" | "next"))
}

fn python(name: &str) -> bool {
    name.strip_prefix("python").or_else(|| name.strip_prefix("pypy")).is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// Whether it runs the file it is given.
fn interprets(name: &str) -> bool {
    matches!(name, "node" | "ruby" | "perl" | "php" | "tsx" | "ts-node" | "deno") || python(name)
}

/// What a command is.
#[derive(Debug, Default)]
struct Is {
    checks: Vec<(Kind, Tool, Option<String>)>,
    /// What several of them are given together: options, with their words.
    given: Vec<String>,
    writes: Option<String>,
    away: bool,
    unknown: bool,
    watches: bool,
    open: bool,
    idle: bool,
    tame: bool,
    prints: bool,
    hooks: Option<Hooked>,
}

fn check(kind: Kind, tool: Tool) -> Is {
    Is { checks: vec![(kind, tool, None)], ..Is::default() }
}

/// One known to run no tests.
fn known() -> Is {
    Is::default()
}

fn unknown() -> Is {
    Is { unknown: true, prints: true, ..Is::default() }
}

/// One whose name alone is known: a script of the project's, a target. It
/// may run anything.
fn by_name(name: &str, called: &str) -> Is {
    /// What makes ready for tests, clears up after them or shows what they
    /// said is none: `test:setup`, `e2e:install`, `test-db-up`.
    const NONE: [&str; 20] = ["setup", "install", "prepare", "up", "down", "start", "stop", "seed", "data", "deps", "docs", "report", "clean", "clear", "reset", "teardown", "env", "image", "new", "update"];
    let low = name.to_ascii_lowercase();
    let parts: Vec<&str> = low.split([':', '-', '_', '.']).collect();
    let (first, last) = (parts[0], parts.last().copied().filter(|_| parts.len() > 1).unwrap_or_default());
    let fixes = parts.iter().any(|part| matches!(*part, "fix" | "write" | "apply"));
    let kind = match icon_of(name).0 {
        "test" => match last {
            last if NONE.contains(&last) => return unknown(),
            // `test:types` looks at the tests and runs none.
            "types" | "typecheck" | "tsc" => Kind::Types,
            "lint" => Kind::Lint,
            "build" | "compile" => Kind::Build,
            _ => Kind::Tests,
        },
        "build" => Kind::Build,
        "lint" => match first {
            "typecheck" | "tsc" => Kind::Types,
            // It writes files, unless its name says that it only looks.
            "format" | "fmt" | "prettier" if !low.contains("check") => return Is { writes: Some(called.to_owned()), ..unknown() },
            "format" | "fmt" | "prettier" => Kind::Format,
            // The tests as often as a linter, as `make check`, or all there is.
            "check" => return Is { open: true, ..unknown() },
            _ => Kind::Lint,
        },
        _ => return unknown(),
    };
    Is { writes: fixes.then(|| called.to_owned()), unknown: kind != Kind::Tests, watches: parts.contains(&"watch"), ..check(kind, Tool::Any) }
}

/// What one of the project's own commands looks at whose sign is that of a
/// lint: by its name, if that says more. One that writes files is none.
pub fn linting(name: &str) -> Option<Kind> {
    let is = by_name(name, name);
    match is.checks.first() {
        Some((kind, _, _)) if matches!(kind, Kind::Types | Kind::Format) => Some(*kind),
        _ => is.writes.is_none().then_some(Kind::Lint),
    }
}

/// A path as a Mac has it, whose `/tmp` is another folder's name.
fn real(path: &str) -> String {
    let own = ["/tmp", "/var", "/etc"].iter().any(|own| path == *own || path.starts_with(&format!("{own}/")));
    if own { format!("/private{path}") } else { path.to_owned() }
}

/// Whether `path` is surely outside the chat's `folder`.
fn outside(path: &str, folder: &str) -> bool {
    if path.contains(['$', '*', '?', '[', '{']) || path.split('/').any(|part| part == "..") || folder.is_empty() {
        return false;
    }
    let (path, folder) = (real(path), real(folder.trim_end_matches('/')));
    path.starts_with('/') && path != folder && !path.starts_with(&format!("{folder}/")) && !folder.starts_with(&format!("{}/", path.trim_end_matches('/')))
}

/// Whether `path` is surely the chat's `folder` or in it.
fn inside(path: &str, folder: &str) -> bool {
    let named = path.split('$').skip(1).any(|name| name.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '_' | '{')));
    if named || path.starts_with(['?', '~']) || path.split('/').any(|part| part == "..") {
        return false;
    }
    let (path, folder) = (real(path), real(folder.trim_end_matches('/')));
    !path.starts_with('/') || path.trim_end_matches('/') == folder || path.starts_with(&format!("{folder}/"))
}

/// Whether a command that begins in `here` with `words` may work on
/// something outside the chat's `folder`.
fn abroad(here: &str, words: &[String], folder: &str) -> bool {
    let named = |word: &String| !inside(word.split_once('=').filter(|_| word.starts_with('-')).map_or(word, |(_, value)| value), folder);
    !inside(here, folder) || words.iter().skip(1).any(named)
}

/// The words by which a manager of packages changes which of them a project
/// has, and with that files of it; the last ones only where they are given one
/// (`npm install` alone takes those that are written down).
const PACKAGES: [(&str, &[&str], &[&str]); 14] = [
    ("cargo", &["add", "remove", "rm", "update"], &[]),
    ("npm", &["remove", "rm", "uninstall", "un", "update", "up", "upgrade", "dedupe"], &["add", "install", "i"]),
    ("pnpm", &["remove", "rm", "uninstall", "un", "update", "up", "upgrade", "dedupe"], &["add", "install", "i"]),
    ("yarn", &["add", "remove", "up", "upgrade", "dedupe"], &[]),
    ("bun", &["remove", "rm", "update"], &["add", "install", "i"]),
    ("go", &["get", "mod tidy", "mod edit", "mod vendor", "work sync", "work use"], &[]),
    ("swift", &["package update", "package resolve", "package add-dependency", "package add-target"], &[]),
    ("uv", &["add", "remove", "lock"], &[]),
    ("poetry", &["add", "remove", "update", "lock"], &[]),
    ("pdm", &["add", "remove", "update", "lock"], &[]),
    ("pipenv", &["uninstall", "update", "lock"], &["install"]),
    ("composer", &["require", "remove", "update"], &[]),
    ("bundle", &["add", "remove", "update", "lock"], &[]),
    ("mix", &["deps.update", "deps.unlock"], &[]),
];

/// The name of a command that does so: `cargo add`.
fn packs(program: &str, rest: &[&str]) -> Option<String> {
    let (_, always, given) = PACKAGES.iter().find(|(name, _, _)| *name == program)?;
    let mut words = rest.iter().copied().filter(|w| !w.starts_with('-'));
    let (first, second) = (words.next()?, words.next());
    let both = format!("{first} {}", second.unwrap_or_default());
    let word = always.iter().chain(given.iter().filter(|_| second.is_some())).find(|word| **word == first || **word == both)?;
    Some(format!("{program} {word}"))
}

/// Words that have a test or a check end well whatever comes of it.
const ENDS_WELL: [&str; 8] = ["--if-present", "--exit-zero", "--issues-exit-code=0", "--ignore-errors", "--fail-never", "-fn", "-Dmaven.test.failure.ignore", "-Dmaven.test.failure.ignore=true"];

/// How many programs that run others may stand in one command: it is read
/// anew for each of them.
const NESTED: usize = 16;

/// What the words of a command say that it is.
fn what(words: &[String], folder: &str) -> Is {
    if words.iter().filter(|w| matches!(name_of(w), "xargs" | "find" | "fd" | "npm" | "pnpm" | "yarn" | "bun" | "composer")).count() > NESTED {
        return unknown();
    }
    let is = by_words(words, folder);
    if !is.checks.is_empty() && words.iter().any(|w| ENDS_WELL.contains(&w.as_str())) {
        return unknown();
    }
    // A script that is asked what it takes, or what it would run, may tell
    // that alone, or know nothing of it and run.
    let asks = |w: &String| matches!(w.as_str(), "--help" | "-h" | "--version" | "--usage" | "--collect-only" | "--co" | "--dry-run") || w.starts_with("--list");
    if is.checks.iter().any(|(_, tool, _)| *tool == Tool::Any) && words.iter().skip(1).any(asks) {
        return unknown();
    }
    // A file of the project's may be called as a program of the system is:
    // `./test`, `bin/check`.
    let file = words.first().is_some_and(|w| w.contains('/') && !["/usr/", "/bin/", "/sbin/", "/opt/"].iter().any(|own| w.starts_with(own)));
    if file && is.checks.is_empty() && is.writes.is_none() && !matches!(name_of(&words[0]), "gradlew" | "mvnw") { script(words, folder) } else { is }
}

fn by_words(words: &[String], folder: &str) -> Is {
    let Some(first) = words.first() else { return Is { idle: true, tame: true, ..known() } };
    let program = name_of(first);
    let rest: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let has = |any: &[&str]| rest.iter().any(|w| any.contains(w));
    // Its first word that is no option.
    let sub = rest.iter().copied().find(|w| !w.starts_with(['-', '+'])).unwrap_or_default();
    let writes = |name: &str| Is { writes: Some(name.to_owned()), ..known() };
    let writing = |is: Is, flags: &[&str], name: &str| if has(flags) { Is { writes: Some(name.to_owned()), ..is } } else { is };
    let prints = || Is { prints: true, ..known() };
    let idle = || Is { idle: true, tame: true, ..known() };
    let looks = |own: &[&str]| has(&["--help", "--version"]) || has(own);
    if let Some(name) = packs(program, &rest).filter(|_| !looks(&["-h", "--dry-run"])) {
        return writes(&name);
    }
    match program {
        "cd" | "pushd" | "popd" | "export" | "unset" | "set" | "shopt" | "setopt" | "unsetopt" | "echo" | "printf" | "true" | ":" | "sleep" | "wait" | "pwd" | "date" | "clear" | "alias" | "ulimit" | "umask" => idle(),
        "[" | "test" | "false" | "exit" | "return" => Is { idle: true, ..known() },
        "source" | "." if rest.first().is_some_and(|file| file.ends_with("activate") || file.ends_with("/env") || file.ends_with("nvm.sh") || file.ends_with("rc") || file.ends_with("profile")) => idle(),
        "cargo" => match sub {
            _ if looks(&["-h", "-V", "--list"]) => known(),
            "test" | "t" if has(&["--no-run"]) => check(Kind::Build, Tool::Cargo),
            "test" | "t" => check(Kind::Tests, Tool::CargoTest),
            "nextest" if !has(&["run", "r"]) => known(),
            "nextest" if has(&["--no-run"]) => check(Kind::Build, Tool::Cargo),
            "nextest" => check(Kind::Tests, Tool::Nextest),
            "build" | "b" => check(Kind::Build, Tool::Cargo),
            "check" | "c" => check(Kind::Types, Tool::Cargo),
            "clippy" => writing(check(Kind::Lint, Tool::Cargo), &["--fix"], "cargo clippy --fix"),
            "fmt" if has(&["--check"]) => check(Kind::Format, Tool::Other),
            "fmt" => writes("cargo fmt"),
            "fix" => writes("cargo fix"),
            "fetch" | "tree" | "metadata" | "clean" | "search" | "info" | "install" | "uninstall" | "init" | "new" | "publish" | "package" | "vendor" | "doc" | "d" | "generate-lockfile" | "locate-project" | "pkgid" | "audit" | "deny" | "outdated" | "help" | "" => known(),
            _ => unknown(),
        },
        "go" => match sub {
            "test" if has(&["-list"]) => known(),
            "test" if has(&["-c"]) => check(Kind::Build, Tool::Other),
            "test" => check(Kind::Tests, Tool::Go),
            "build" => check(Kind::Build, Tool::Other),
            "vet" => check(Kind::Types, Tool::Other),
            "fmt" => writes("go fmt"),
            "bug" | "clean" | "doc" | "env" | "fix" | "help" | "install" | "list" | "mod" | "telemetry" | "version" | "work" | "" => known(),
            _ => unknown(),
        },
        "pytest" | "py.test" if looks(&["-h", "-V", "--collect-only", "--co", "--fixtures", "--markers"]) => known(),
        "pytest" | "py.test" => check(Kind::Tests, Tool::Pytest),
        "unittest" => check(Kind::Tests, Tool::Unittest),
        "tox" if looks(&["-h", "-l", "-a", "-av", "--listenvs"]) => known(),
        "tox" => tox(&rest),
        "jest" if looks(&["-h", "--listTests", "--showConfig", "--clearCache", "--init"]) => known(),
        "jest" => check(Kind::Tests, Tool::Jest),
        "vitest" if looks(&["-h", "-v"]) || matches!(sub, "list" | "init") => known(),
        "vitest" if sub == "bench" => unknown(),
        "vitest" => check(Kind::Tests, Tool::Vitest),
        "mocha" if looks(&["-h", "-V", "--dry-run", "--list-files"]) => known(),
        "mocha" => check(Kind::Tests, Tool::Mocha),
        "ava" => check(Kind::Tests, Tool::Other),
        "playwright" if sub == "test" && !looks(&["-h", "--list"]) => check(Kind::Tests, Tool::Playwright),
        "cypress" if sub == "run" && !looks(&["-h"]) => check(Kind::Tests, Tool::Other),
        "playwright" | "cypress" => known(),
        "node" if has(&["--test"]) => check(Kind::Tests, Tool::Node),
        "rails" if (matches!(sub, "test" | "t") || sub.starts_with("test:") && by_name(sub, sub).checks.first().is_some_and(|check| check.0 == Kind::Tests)) && !looks(&["-h"]) => check(Kind::Tests, Tool::Minitest),
        "pest" if !looks(&["-h", "--list-tests", "--init"]) => check(Kind::Tests, Tool::Pest),
        "php" if second_after("artisan", &rest) == Some("test") && !looks(&["-h"]) => check(Kind::Tests, Tool::Pest),
        "manage.py" | "django-admin" if sub == "test" && !looks(&["-h"]) => check(Kind::Tests, Tool::Unittest),
        name if python(name) && second_after("manage.py", &rest) == Some("test") && !looks(&["-h"]) => check(Kind::Tests, Tool::Unittest),
        "bun" if sub == "test" && !looks(&["-h"]) => check(Kind::Tests, Tool::Bun),
        "deno" if sub == "test" && !looks(&["-h", "--no-run"]) => check(Kind::Tests, Tool::Deno),
        "deno" => match sub {
            "fmt" if has(&["--check"]) => check(Kind::Format, Tool::Other),
            "fmt" => writes("deno fmt"),
            "check" | "lint" | "info" | "cache" | "doc" | "types" | "test" | "" => known(),
            _ => unknown(),
        },
        "swift" => match sub {
            "test" if looks(&["-h", "-l", "--list-tests"]) || rest.iter().skip_while(|w| **w != "test").nth(1) == Some(&"list") => known(),
            "test" => check(Kind::Tests, Tool::Swift),
            "build" => check(Kind::Build, Tool::SwiftBuild),
            "package" if !has(&["plugin"]) => known(),
            "format" if has(&["-i", "--in-place"]) => writes("swift format"),
            "" | "format" => known(),
            _ => unknown(),
        },
        "xcodebuild" => xcodebuild(&rest),
        "gradle" | "gradlew" => gradle(first, &rest),
        "mvn" | "mvnw" | "mvnd" => maven(&rest),
        "dotnet" => match sub {
            _ if looks(&["-h", "-t", "--list-tests"]) => known(),
            "test" | "vstest" => check(Kind::Tests, Tool::Dotnet),
            "" | "add" | "build" | "clean" | "help" | "list" | "new" | "nuget" | "pack" | "package" | "publish" | "reference" | "remove" | "restore" | "sdk" | "sln" | "solution" | "store" | "tool" | "workload" => known(),
            // A program of the project's (`dotnet a.dll`), or another command.
            _ => unknown(),
        },
        "rspec" if !looks(&["-h", "-v", "--dry-run"]) => check(Kind::Tests, Tool::Rspec),
        "phpunit" if !looks(&["-h", "--list-tests"]) => check(Kind::Tests, Tool::Phpunit),
        "ctest" if !looks(&["-h", "-N", "--show-only"]) => check(Kind::Tests, Tool::Ctest),
        "rspec" | "phpunit" | "ctest" => known(),
        "rake" if by_name(sub, sub).checks.iter().any(|c| c.0 == Kind::Tests) => check(Kind::Tests, Tool::Any),
        "mix" => match sub {
            "test" => check(Kind::Tests, Tool::Mix),
            "format" if !has(&["--check-formatted"]) => writes("mix format"),
            "compile" | "deps.get" | "format" | "help" => known(),
            _ => unknown(),
        },
        "tsc" | "vue-tsc" if looks(&["-h", "-v", "--init", "--showConfig"]) => known(),
        "tsc" | "vue-tsc" => check(Kind::Types, Tool::Tsc),
        "mypy" if !looks(&["-h", "-V"]) => check(Kind::Types, Tool::Mypy),
        "pyright" | "basedpyright" if !looks(&["-h"]) => check(Kind::Types, Tool::Pyright),
        "eslint" if !looks(&["-h", "-v", "--print-config"]) => writing(check(Kind::Lint, Tool::Eslint), &["--fix"], "eslint --fix"),
        "biome" => match sub {
            "check" | "lint" | "ci" => writing(check(Kind::Lint, Tool::Other), &["--write", "--fix", "--apply", "--apply-unsafe"], "biome"),
            "format" if has(&["--write", "--fix"]) => writes("biome format"),
            "format" => check(Kind::Format, Tool::Other),
            _ => known(),
        },
        "ruff" => match sub {
            _ if looks(&["-h", "-V"]) => known(),
            "check" => writing(check(Kind::Lint, Tool::Ruff), &["--fix"], "ruff check --fix"),
            "format" if has(&["--check", "--diff"]) => check(Kind::Format, Tool::Other),
            "format" => writes("ruff format"),
            _ => known(),
        },
        "golangci-lint" if sub == "run" => writing(check(Kind::Lint, Tool::Other), &["--fix"], "golangci-lint --fix"),
        "golangci-lint" if sub == "fmt" => writes("golangci-lint fmt"),
        "swiftlint" if has(&["--fix", "--autocorrect", "autocorrect"]) => writes("swiftlint --fix"),
        "swiftlint" if matches!(sub, "" | "lint") && !looks(&["-h"]) => check(Kind::Lint, Tool::Other),
        "shellcheck" if !looks(&["-V"]) => check(Kind::Lint, Tool::Other),
        "mypy" | "pyright" | "basedpyright" | "eslint" | "golangci-lint" | "swiftlint" | "shellcheck" => known(),
        "prettier" if has(&["--check", "-c", "--list-different", "-l"]) => check(Kind::Format, Tool::Other),
        "prettier" if has(&["--write", "-w"]) => writes("prettier --write"),
        "prettier" => prints(),
        "black" if has(&["--check", "--diff"]) => check(Kind::Format, Tool::Other),
        "black" | "isort" if !looks(&["-h"]) && !has(&["--check", "--check-only", "--diff", "-c"]) => writes(program),
        // It ends with 0 whatever it finds: no check.
        "gofmt" | "goimports" | "clang-format" | "autopep8" | "yapf" if has(&["-w", "-i", "--in-place"]) => writes(program),
        "gofmt" | "goimports" if has(&["-l"]) => known(),
        "gofmt" | "goimports" | "clang-format" | "autopep8" | "yapf" => prints(),
        "rustfmt" | "swiftformat" if looks(&["-h", "-V"]) || has(&["--lint", "--dryrun"]) => known(),
        "rustfmt" if has(&["--check"]) => check(Kind::Format, Tool::Other),
        "rustfmt" | "swiftformat" => writes(program),
        "vite" | "next" if sub == "build" => check(Kind::Build, Tool::Other),
        "vite" | "next" => known(),
        "cmake" if has(&["--build"]) && !has(&["--target", "-t"]) => check(Kind::Build, Tool::Other),
        "cmake" if has(&["--build"]) => unknown(),
        "make" | "gmake" | "just" => targets(program, &rest),
        "npm" | "pnpm" | "yarn" | "bun" => scripts(program, &rest, folder),
        runner if RUNNERS.contains(&runner) || matches!(runner, "bundle" | "composer") => manager(program, &rest, folder),
        shell if SHELLS.contains(&shell) && only_reads(words) => known(),
        "git" => git(&rest),
        "sed" if rest.iter().any(|w| *w == "--in-place" || w.starts_with("--in-place=") || w.starts_with('-') && !w.starts_with("--") && w.contains('i')) => writes("sed -i"),
        "perl" if rest.iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('i')) => writes("perl -i"),
        // What they do outside the chat's folder changes nothing in it.
        "rm" | "mv" => Is { away: rest.iter().filter(|w| !w.starts_with('-')).all(|path| outside(path, folder)), ..writes(program) },
        "cp" => Is { away: rest.iter().rfind(|w| !w.starts_with('-')).is_some_and(|to| outside(to, folder)), ..writes(program) },
        "patch" if !has(&["--dry-run", "-C", "--check"]) => writes("patch"),
        "find" | "fd" if has(&["-delete"]) => writes(program),
        "find" | "fd" => match rest.iter().position(|w| matches!(*w, "-exec" | "-execdir" | "-ok" | "-x" | "-X" | "--exec")) {
            Some(at) => through_another(&words[at + 2..], folder),
            None => known(),
        },
        "xargs" => {
            let at = rest.iter().position(|w| !w.starts_with('-') && !w.chars().all(|c| c.is_ascii_digit() || matches!(c, '{' | '}' | '%')));
            at.map_or_else(known, |at| through_another(&words[at + 1..], folder))
        }
        // What it does to a page is told by the pictures and recordings of it.
        "moonship" if sub == "browser" => Is { idle: true, ..known() },
        "moonship" if matches!(sub, "capabilities" | "agents" | "inbox" | "answer" | "list" | "read" | "skill" | "") => known(),
        // They hand a command to a terminal or a shell of their own.
        "tmux" if !(sub.starts_with("list-") || sub.starts_with("kill-") || matches!(sub, "" | "ls" | "has-session" | "has" | "display-message" | "show-options" | "set-option" | "capture-pane" | "capturep")) => unknown(),
        "tmux" => prints(),
        "screen" if !has(&["-ls", "-list", "-wipe"]) => unknown(),
        "nvm" | "fnm" if matches!(sub, "exec" | "run") => unknown(),
        "brew" if sub == "test" => unknown(),
        "pod" if matches!(sub, "lib" | "spec" | "trunk") => unknown(),
        "awk" | "gawk" if rest.iter().any(|w| w.contains("system(")) => unknown(),
        "docker" if sub == "logs" => prints(),
        "docker" if matches!(sub, "ps" | "images" | "inspect" | "version" | "info" | "stop" | "rm" | "pull") => known(),
        "node" | "python" | "ruby" | "perl" | "php" if !rest.is_empty() && rest.iter().all(|w| matches!(*w, "--version" | "-v" | "-V" | "--help")) => known(),
        // Each line begins with its number or its file, or is that alone.
        "grep" | "egrep" | "fgrep" | "rg" if rest.iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains(['n', 'c', 'l', 'L', 'H'])) => known(),
        "cat" | "tail" | "head" | "grep" | "egrep" | "fgrep" | "rg" | "ag" | "awk" | "gawk" | "sed" | "less" | "more" | "bat" | "jq" | "yq" | "sort" | "uniq" | "cut" | "tr" | "tac" | "nl" | "column" | "paste" | "strings" | "curl" | "wget" | "gh" | "diff" | "cmp" | "comm" | "xxd" | "od" | "hexdump" | "fold" | "fmt" | "base64" | "tee" => prints(),
        "ls" | "wc" | "stat" | "file" | "du" | "df" | "tree" | "which" | "whereis" | "type" | "command" | "env" | "printenv" | "uname" | "whoami" | "id" | "hostname" | "sw_vers" | "ps" | "pgrep" | "kill" | "pkill" | "killall" | "lsof" | "top" | "touch" | "mkdir" | "rmdir" | "ln" | "chmod" | "chown" | "basename" | "dirname" | "realpath" | "readlink" | "md5" | "md5sum" | "shasum" | "sha256sum" | "tar" | "zip" | "unzip" | "gzip" | "gunzip" | "ping" | "dig" | "nslookup" | "host" | "nc" | "open" | "pbcopy" | "pbpaste" | "seq" | "expr" | "bc" | "split" | "patch" | "black" | "isort" | "pip" | "pip3" | "brew" | "apt" | "apt-get" | "gem" | "rustc" | "rustup" | "xcodegen" | "pod" | "xcode-select" | "plutil" | "otool" | "nm" | "lipo" | "codesign" | "defaults" | "sips" | "ffmpeg" | "ffprobe" | "nvm" | "fnm" | "corepack" | "simctl" | "devicectl" | "notarytool" | "stapler" | "screen" | "ssh-add" | "history" | "jobs" | "disown" | "trap" | "read" | "man" | "locale" | "sync" | "uptime" => known(),
        _ => script(words, folder),
    }
}

/// What a file of the project's, `manage.py`, is asked to do, where it is what
/// runs: `python manage.py test`.
fn second_after<'a>(file: &str, rest: &[&'a str]) -> Option<&'a str> {
    let mut words = rest.iter().copied().filter(|w| !w.starts_with('-'));
    words.next().filter(|first| name_of(first) == file).and_then(|_| words.next())
}

/// What `find -exec` or `xargs` runs: how that ended is never told.
fn through_another(words: &[String], folder: &str) -> Is {
    let is = what(words, folder);
    if is.checks.is_empty() { is } else { unknown() }
}

/// A file that is run: `tools/test-chromium.py`, `./run.sh`.
fn script(words: &[String], folder: &str) -> Is {
    let first = name_of(&words[0]);
    let runs = interprets(first);
    // Only how the file is written is looked at.
    if words[1..].iter().take_while(|w| w.starts_with('-')).any(|w| matches!((first, w.as_str()), ("node", "--check" | "-c") | ("php", "-l" | "--syntax-check"))) {
        return known();
    }
    let file = if runs { words[1..].iter().find(|w| !w.starts_with('-')) } else { words.first() };
    // One that is none of the project's may be called anything.
    let Some(file) = file.filter(|file| !outside(file, folder) && !(runs && words[1..].iter().any(|w| matches!(w.as_str(), "-c" | "-e" | "-p" | "--eval" | "--print")))) else { return unknown() };
    let name = file.rsplit('/').next().unwrap_or(file);
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    let is_script = matches!(end, "sh" | "bash" | "zsh" | "py" | "js" | "mjs" | "cjs" | "ts" | "mts" | "rb" | "pl" | "php") || end.is_empty() && (file.contains('/') || runs);
    if is_script { by_name(stem, &format!("{}{name}", if runs { "" } else { "./" })) } else { unknown() }
}

/// `make` and `just`: each target that is named.
fn targets(program: &str, rest: &[&str]) -> Is {
    let (mut names, mut given) = (Vec::new(), Vec::new());
    let mut n = 0;
    while let Some(word) = rest.get(n) {
        let at = n;
        n += 1;
        match *word {
            "-n" | "--dry-run" | "--just-print" | "--help" | "--version" | "--list" | "-l" | "--summary" => return known(),
            "-i" => return unknown(),
            "-C" | "-f" | "-I" | "-o" | "-W" | "--directory" | "--file" | "--justfile" | "--working-directory" | "-d" | "--set" => n += 1,
            word if word.starts_with('-') || assigns(word) => {}
            word => {
                names.push(word);
                // What follows a recipe of just is what that is given.
                if program == "just" {
                    break;
                }
                continue;
            }
        }
        given.extend(rest[at..n.min(rest.len())].iter().map(|w| (*w).to_owned()));
    }
    let mut all = Is::default();
    let several = names.len() > 1;
    for name in &names {
        let is = by_name(name, &format!("{program} {name}"));
        all.unknown |= is.unknown || is.checks.is_empty();
        all.watches |= is.watches;
        all.open |= is.open;
        all.writes = all.writes.or(is.writes);
        all.checks.extend(is.checks.into_iter().map(|(kind, tool, _)| (kind, tool, several.then(|| format!("{program} {name}")))));
    }
    if names.is_empty() { unknown() } else { Is { prints: true, given, ..all } }
}

/// The scripts of a `package.json`, by whichever program runs them.
fn scripts(program: &str, rest: &[&str], folder: &str) -> Is {
    let mut words: Vec<&str> = Vec::new();
    let mut n = 0;
    while let Some(word) = rest.get(n) {
        n += 1;
        match *word {
            "--" => break,
            "--prefix" | "-w" | "--workspace" | "-C" | "--dir" | "--filter" | "-F" | "--cwd" | "--loglevel" => n += 1,
            word if word.starts_with('-') => {}
            word => words.push(word),
        }
    }
    let Some(mut first) = words.first().copied() else { return known() };
    // `yarn workspace web test`, `yarn workspaces run test`.
    let skip = match first {
        "workspace" if program == "yarn" => 2,
        "workspaces" if program == "yarn" => 1,
        _ => 0,
    };
    words.drain(..skip.min(words.len()));
    first = words.first().copied().unwrap_or_default();
    match first {
        "run" | "run-script" => match words.get(1) {
            Some(name) if program == "bun" && name.contains(['/', '.']) => script(&[format!("./{name}")], folder),
            Some(name) => by_name(name, &format!("{program} run {name}")),
            None => known(),
        },
        "test" | "t" | "tst" => by_name("test", "test"),
        "exec" | "dlx" | "x" => {
            let own: Vec<String> = rest.iter().skip_while(|w| **w != first).skip(1).filter(|w| **w != "--").map(|w| (*w).to_owned()).collect();
            what(&own, folder)
        }
        "install" | "i" | "ci" | "add" | "remove" | "rm" | "uninstall" | "un" | "update" | "up" | "upgrade" | "outdated" | "audit" | "ls" | "list" | "view" | "info" | "why" | "explain" | "config" | "init" | "create" | "link" | "unlink" | "login" | "logout" | "whoami" | "cache" | "dedupe" | "prune" | "fund" | "help" | "store" | "import" | "fetch" | "set" | "pkg" | "root" | "bin" => known(),
        // These run scripts of the project's before they do anything:
        // `preversion`, `prepack`, `prepublishOnly`.
        "version" | "pack" | "publish" => unknown(),
        // npm knows no other words; the rest run a script by its name, or a
        // program the project has.
        _ if program == "npm" => unknown(),
        "" => known(),
        name => {
            let own: Vec<String> = rest.iter().skip_while(|w| **w != name).map(|w| (*w).to_owned()).collect();
            let is = what(&own, folder);
            if is.checks.is_empty() || matches!(is.checks[0].1, Tool::Any) { by_name(name, &format!("{program} {name}")) } else { is }
        }
    }
}

/// What manages a project's packages, and runs its own commands by their
/// names: `pdm run test`, `composer test`.
fn manager(program: &str, rest: &[&str], folder: &str) -> Is {
    /// Words of their own that run none of the project's.
    const COMPOSER: [&str; 24] = ["about", "archive", "audit", "browse", "bump", "check-platform-reqs", "clear-cache", "config", "create-project", "dump-autoload", "dumpautoload", "fund", "help", "init", "install", "licenses", "list", "outdated", "remove", "require", "search", "show", "update", "validate"];
    const OTHERS: [&str; 34] = [
        "add", "audit", "auth", "build", "cache", "check", "config", "env", "export", "graph", "help", "import", "info", "init", "install", "list", "lock", "new", "open", "outdated", "pip", "publish", "python", "remove", "search", "self", "show", "sync", "tree", "uninstall", "update", "upgrade", "venv", "version",
    ];
    let mut words = rest.iter().skip_while(|w| w.starts_with('-'));
    let word = words.next().copied().unwrap_or_default();
    let mut given = words.skip_while(|w| w.starts_with('-'));
    let own = if program == "composer" { COMPOSER.contains(&word) } else { OTHERS.contains(&word) && !matches!((program, word), ("pdm" | "rye", "check")) };
    match (program, word) {
        (_, word) if own || word.is_empty() => known(),
        ("composer", "exec") => what(&given.map(|w| (*w).to_owned()).collect::<Vec<_>>(), folder),
        (_, "run" | "run-script") => given.next().map_or_else(known, |name| by_name(name, &format!("{program} run {name}"))),
        ("bundle", _) => unknown(),
        (_, word) => by_name(word, &format!("{program} {word}")),
    }
}

/// `tox` by the environments it is held to: all that it has are tests.
fn tox(rest: &[&str]) -> Is {
    let (mut names, mut words) = (Vec::new(), Vec::new());
    let mut n = 0;
    while let Some(word) = rest.get(n).filter(|w| **w != "--") {
        n += 1;
        let short = ["-e", "-m", "-f"].iter().find_map(|own| word.strip_prefix(own));
        match short.or_else(|| word.strip_prefix("--env=")) {
            Some(joined) => {
                names.extend(if joined.is_empty() { rest.get(n).copied().unwrap_or_default() } else { joined.trim_start_matches('=') }.split(','));
                n += usize::from(joined.is_empty());
            }
            None if matches!(*word, "-c" | "--conf" | "--workdir" | "--root" | "-x" | "--override") => n += 1,
            None if !word.starts_with('-') => words.push(*word),
            None => {}
        }
    }
    match words.first().copied().unwrap_or("run") {
        "run" | "r" | "run-parallel" | "p" => {}
        "list" | "l" | "config" | "c" | "devenv" | "d" | "depends" | "de" | "quickstart" | "q" | "help" => return known(),
        _ => return unknown(),
    }
    // `py311`, `3.12-django`: a Python, and none of its parts a check.
    let kinds = |name: &str| by_name(name, name).checks.first().map(|check| check.0);
    let tests = |name: &&str| kinds(name) == Some(Kind::Tests) || name.split('-').any(|part| python(&format!("python{}", part.trim_start_matches("pypy").trim_start_matches("py")))) && !name.split('-').any(|part| kinds(part).is_some_and(|kind| kind != Kind::Tests));
    match names.as_slice() {
        all if all.iter().all(tests) => check(Kind::Tests, Tool::Other),
        [name] => by_name(name, &format!("tox -e {name}")),
        _ => unknown(),
    }
}

fn git(rest: &[&str]) -> Is {
    // What stands before its own word is for git itself.
    let (mut n, mut at) = (0, ".");
    while let Some(word) = rest.get(n).filter(|w| w.starts_with('-')) {
        if *word == "-C" {
            at = rest.get(n + 1).copied().unwrap_or(at);
        }
        n += if matches!(*word, "-C" | "-c" | "--git-dir" | "--work-tree") { 2 } else { 1 };
    }
    let rest = rest.get(n..).unwrap_or_default();
    let sub = rest.first().copied().unwrap_or_default();
    let has = |any: &[&str]| rest.iter().any(|w| any.contains(w));
    let second = rest.get(1).copied().unwrap_or_default();
    let changes = match sub {
        "stash" => !matches!(second, "list" | "show"),
        "apply" => !has(&["--check", "--stat", "--numstat", "--cached"]),
        "reset" => !has(&["--soft"]),
        "restore" => !has(&["--staged", "-S"]) || has(&["--worktree", "-W"]),
        // A new branch where one stands leaves the files as they are.
        "checkout" => !(has(&["-b", "-B"]) && rest.len() <= 3),
        "switch" => !(has(&["-c", "-C", "--create"]) && rest.len() <= 3),
        "pull" | "merge" | "rebase" | "cherry-pick" | "revert" | "am" | "clean" | "mv" | "rm" => true,
        _ => false,
    };
    // It runs what it is given.
    if matches!(sub, "bisect" | "hook") || has(&["--exec", "-x"]) && sub == "rebase" || sub == "submodule" && second == "foreach" {
        return unknown();
    }
    let hooks = matches!(sub, "commit" | "push" | "merge" | "pull" | "rebase" | "cherry-pick" | "revert" | "am").then(|| (at.to_owned(), sub.to_owned()));
    // Its own lines in these, `src/a.rs | 4 +++-` and `1a2b3c4 Retry once`,
    // are like none of a tool's.
    let shaped = match sub {
        "diff" => has(&["--stat", "--shortstat", "--numstat", "--name-only", "--name-status"]),
        "log" => has(&["--oneline"]) && !has(&["-p", "-u", "--patch"]),
        "grep" => has(&["-n", "-l", "-c"]),
        _ => false,
    };
    Is { writes: changes.then(|| format!("git {sub}")), prints: !shaped && matches!(sub, "diff" | "show" | "log" | "grep" | "blame" | "cat-file"), hooks, ..known() }
}

fn xcodebuild(rest: &[&str]) -> Is {
    const ALONE: [&str; 14] = ["-quiet", "-verbose", "-json", "-allowProvisioningUpdates", "-allowProvisioningDeviceRegistration", "-retry-tests-on-failure", "-run-tests-until-failure", "-skipPackagePluginValidation", "-skipMacroValidation", "-parallelizeTargets", "-disableAutomaticPackageResolution", "-onlyUsePackageVersionsFromResolvedFile", "-hideShellScriptEnvironment", "-alltargets"];
    if rest.iter().any(|w| matches!(*w, "-list" | "-version" | "-showsdks" | "-showBuildSettings" | "-showdestinations" | "-showTestPlans" | "-help" | "-resolvePackageDependencies" | "-exportArchive" | "-create-xcframework" | "-downloadPlatform" | "-runFirstLaunch" | "-license")) {
        return known();
    }
    let mut actions = Vec::new();
    let mut n = 0;
    while let Some(word) = rest.get(n) {
        n += 1;
        if word.starts_with('-') {
            let alone = ALONE.contains(word) || word.contains([':', '=']);
            n += usize::from(!alone && rest.get(n).is_some_and(|w| !w.starts_with('-')));
        } else if !word.contains('=') {
            actions.push(*word);
        }
    }
    match actions.as_slice() {
        all if all.iter().any(|a| matches!(*a, "test" | "test-without-building")) => check(Kind::Tests, Tool::Xcode),
        all if all.is_empty() || all.iter().any(|a| matches!(*a, "build" | "build-for-testing" | "archive")) => check(Kind::Build, Tool::Xcode),
        _ => known(),
    }
}

/// Each task that tests or builds, by its own name.
fn gradle(program: &str, rest: &[&str]) -> Is {
    if rest.iter().any(|w| matches!(*w, "-m" | "--dry-run" | "--version" | "-v" | "--help" | "-h" | "--stop" | "--status")) {
        return known();
    }
    let (mut tasks, mut skipped, mut given) = (Vec::new(), Vec::new(), Vec::new());
    let mut n = 0;
    while let Some(word) = rest.get(n) {
        let at = n;
        n += 1;
        match *word {
            "-x" | "--exclude-task" => {
                skipped.extend(rest.get(n).copied());
                n += 1;
            }
            "--tests" | "-p" | "--project-dir" | "-b" | "--build-file" | "-c" | "-g" | "-I" | "--init-script" | "--console" | "--max-workers" => n += 1,
            word if word.starts_with('-') => {}
            word => {
                tasks.push(word);
                continue;
            }
        }
        given.extend(rest[at..n.min(rest.len())].iter().map(|w| (*w).to_owned()));
    }
    let mut all = Is { given, ..Is::default() };
    let last = |task: &str| task.rsplit(':').next().unwrap_or(task).to_owned();
    let tests = |name: &str| name == "test" || name.ends_with("Test") || name.ends_with("Tests");
    let untested = skipped.iter().any(|task| tests(&last(task)));
    for task in &tasks {
        let name = last(task);
        let low = name.to_ascii_lowercase();
        let starts = |all: &[&str]| all.iter().any(|w| low.starts_with(w));
        let kind = if starts(&["assemble"]) {
            Some(Kind::Build)
        } else if starts(&["compile", "bundle", "package", "install", "process", "merge", "lint", "clean", "tasks", "dependencies", "properties", "projects", "help", "wrapper"]) {
            None
        } else if matches!(name.as_str(), "check" | "verify") && untested {
            // What else it holds the project to is not said.
            all.unknown = true;
            None
        } else if matches!(name.as_str(), "check" | "verify") || tests(&name) {
            Some(Kind::Tests)
        } else if name == "build" {
            // It tests too, unless it is told not to.
            all.unknown |= !skipped.iter().any(|s| s.ends_with("test") || s.ends_with("check"));
            Some(Kind::Build)
        } else {
            all.unknown = true;
            None
        };
        all.checks.extend(kind.map(|kind| (kind, Tool::GradleTask, Some(format!("{program} {task}")))));
    }
    if let [(_, tool, task)] = all.checks.as_mut_slice() {
        (*tool, *task) = (Tool::Gradle, None);
    }
    all.unknown |= tasks.is_empty();
    all
}

fn maven(rest: &[&str]) -> Is {
    let skips = rest.iter().any(|w| matches!(*w, "-DskipTests" | "-DskipTests=true" | "-Dmaven.test.skip=true" | "-Dmaven.test.skip"));
    let goals: Vec<&str> = rest.iter().copied().filter(|w| !w.starts_with('-')).collect();
    match goals.as_slice() {
        all if all.iter().any(|g| matches!(*g, "test" | "verify" | "integration-test" | "check") || g.ends_with(":test") || g.ends_with("Test")) && !skips => check(Kind::Tests, Tool::Maven),
        all if all.iter().any(|g| matches!(*g, "package" | "install" | "deploy" | "verify" | "test")) => Is { unknown: !skips, ..check(Kind::Build, Tool::Maven) },
        all if all.iter().any(|g| matches!(*g, "compile" | "test-compile")) => check(Kind::Build, Tool::Maven),
        all if !all.is_empty() && all.iter().all(|g| *g == "clean" || g.starts_with("dependency:") || g.starts_with("help:") || g.starts_with("versions:")) => known(),
        [] if rest.iter().any(|w| matches!(*w, "-v" | "--version" | "-h" | "--help")) => known(),
        _ => unknown(),
    }
}

/// How many lines `head` or `tail` shows at most, 10 unless it is told; none
/// where it is told anything else.
fn most(rest: &[&str]) -> Option<usize> {
    let mut most = 10;
    let mut words = rest.iter().filter(|w| w.starts_with('-') || w.chars().all(|c| c.is_ascii_digit()));
    while let Some(word) = words.next() {
        let n = if matches!(*word, "-n" | "--lines") { words.next()? } else { word.strip_prefix("--lines=").or_else(|| word.strip_prefix("-n")).or_else(|| word.strip_prefix('-'))? };
        most = n.parse().ok()?;
    }
    Some(most)
}

/// How many lines of what goes through a program are in sight at most, where
/// it holds that to any; 0 if it is not known to how many.
fn shown_by(words: &[String]) -> Option<usize> {
    let rest: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
    matches!(words.first().map(|w| name_of(w)), Some("head" | "tail")).then(|| most(&rest).unwrap_or(0))
}

/// What a program leaves in sight of what goes through it, and tells how
/// `tool` ended; `rows` lines are in sight of all, where that is known and
/// nothing comes after it.
fn through(words: &[String], tool: Option<Tool>, rows: Option<usize>) -> Sight {
    let rest: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
    // One that shows fewer lines than it may shows all there were. The empty
    // ones at either end may be gone since: agents leave them out.
    let all = || rows.zip(most(&rest)).is_some_and(|(rows, most)| rows + 5 < most);
    match words.first().map(|w| name_of(w)) {
        Some("tee") => Sight::Whole,
        Some("cat") if rest.iter().all(|w| !w.starts_with('-')) => Sight::Whole,
        Some("head" | "tail") if all() => Sight::Whole,
        Some("tail") if !rest.iter().any(|w| matches!(*w, "-r" | "-f" | "-F")) => Sight::End,
        // They tell in words of their own how it ended.
        Some("xcbeautify" | "xcpretty") if tool == Some(Tool::Xcode) => Sight::End,
        Some(search @ ("grep" | "egrep" | "fgrep" | "rg")) => sieve::leaves(search, &rest, tool),
        _ => Sight::Some,
    }
}

/// The time limit a command has of its own, in milliseconds; none of it where
/// it cannot be read: `timeout -k 5 300 …`, `timeout 5m …`.
fn limit(words: &[String]) -> Option<f64> {
    let at = words.iter().position(|w| matches!(name_of(w), "timeout" | "gtimeout"))?;
    let mut rest = words[at..].to_vec();
    options(&mut rest, &["-k", "--kill-after", "-s", "--signal"]);
    let word = rest.first().map(String::as_str).unwrap_or_default();
    let unit = match word.chars().last() {
        Some('m') => 60.0,
        Some('h') => 3600.0,
        Some('d') => 86400.0,
        _ => 1.0,
    };
    Some(word.trim_end_matches(['s', 'm', 'h', 'd']).parse::<f64>().map_or(0.0, |n| n * unit * 1000.0))
}

/// The folder after `cd to` in `here`, as text: what is not known stays so.
pub fn into_folder(here: &str, to: &str) -> String {
    if to.starts_with('?') {
        return to.to_owned();
    }
    if to.is_empty() || to == "-" || to.contains(['$', '~', '*']) {
        return format!("?{to}");
    }
    let whole = if to.starts_with('/') { to.to_owned() } else { format!("{here}/{to}") };
    let mut parts: Vec<&str> = Vec::new();
    for part in whole.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != ".." && !last.starts_with('?')) => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    format!("{}{}", if whole.starts_with('/') { "/" } else { "" }, parts.join("/"))
}

/// The words of a command, as it is written, that have to be there for what
/// is called with `words` to begin.
fn needs(written: &[String], words: &[String]) -> Vec<String> {
    let own = written.len().saturating_sub(words.len().saturating_sub(1));
    let program = |w: &&String| !w.starts_with('-') && !assigns(w) && w.contains(|c: char| c.is_alphabetic());
    let pattern = |w: &&String| w.contains(['*', '?', '[']);
    written[..own].iter().filter(program).chain(written[own..].iter().filter(pattern)).cloned().collect()
}

/// The folder or the file that a part of a line has to find, or what comes
/// after it in its chain does not run.
fn finds(node: &Node) -> Vec<String> {
    match node {
        Node::One(one) => match one.words.as_slice() {
            // Of one that a variable is part of, the shell's own word for it
            // is all that is known.
            [goes, to, ..] if matches!(goes.as_str(), "cd" | "pushd" | "source" | ".") && !to.starts_with('-') => vec![if to.contains(['$', '~', '*']) { goes.clone() } else { to.clone() }],
            _ => Vec::new(),
        },
        Node::And(all) => all.iter().flat_map(finds).collect(),
        Node::Or(both) if matches!(&both.1, Node::One(one) if matches!(one.words[0].as_str(), "exit" | "return")) => finds(&both.0),
        _ => Vec::new(),
    }
}

/// What `echo` or `printf` prints by these words, a line each; nothing for
/// another command.
pub fn prints(words: &[String]) -> Vec<String> {
    let Some(("echo" | "printf", rest)) = words.split_first().map(|(first, rest)| (first.as_str(), rest)) else { return Vec::new() };
    let said: Vec<&str> = rest.iter().map(String::as_str).skip_while(|w| matches!(*w, "-n" | "-e" | "-E")).collect();
    said.join(" ").replace("\\n", "\n").lines().map(|line| line.trim().to_owned()).collect()
}

/// The status that one of these words of a line stands for, by what the line
/// printed with it: 2 where `echo "exit: $?"` printed `exit: 2`. None where
/// nothing was printed so, or more than once.
fn status(echo: &[String], names: &[String], text: &str) -> Option<i64> {
    let prints = prints(echo);
    let (before, after) = prints.iter().find_map(|line| names.iter().find_map(|name| line.split_once(name.as_str())))?;
    if [before, after].iter().any(|own| own.contains('$')) {
        return None;
    }
    let told = |line: &&str| line.trim().strip_prefix(before)?.strip_suffix(after)?.parse::<i64>().ok();
    let mut all = text.lines().filter_map(|line| told(&line));
    all.next().filter(|_| all.next().is_none())
}

/// What is known of a line besides its words and its end.
#[derive(Debug, Clone, Copy, Default)]
pub struct Told<'a> {
    /// What all of it printed.
    pub text: &'a str,
    /// How long it took, in milliseconds, by its agent: up to `TOLD_LATE` less
    /// than it did.
    pub ms: Option<f64>,
}

/// The walk along a line, from its end back to each command's.
struct Walk<'a> {
    line: &'a str,
    told: Told<'a>,
    folder: &'a str,
    own: &'a [(String, Kind)],
    here: String,
    ends: bool,
    pipes: bool,
    /// What the line has set until here, how long what comes now may take, and
    /// whether that runs behind the line, has its errors with the rest of what
    /// it prints, and goes through another before it is in sight.
    set: Vec<String>,
    limited: Option<f64>,
    behind: bool,
    both: bool,
    piped: bool,
    /// What comes now takes in what a test or a check printed.
    follows: bool,
    /// What the line has to find to come to what comes now.
    gates: Vec<String>,
    /// How the first in the pipe that comes now ended, where the line tells.
    first: Option<End>,
    pipe: usize,
    parts: Vec<Part>,
    chains: usize,
    deep: usize,
}

/// One line of at most 200 characters.
pub fn on_one_line(text: &str) -> String {
    cut(&plain(text), 200)
}

/// At most so many characters of a text.
pub fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most { text.to_owned() } else { text.chars().take(most - 1).chain(['…']).collect() }
}

/// The words for a test or a check that began in the folder `here`: which one
/// that is where it is none of the chat's `folder`, if anybody knows.
fn there(text: String, here: &str, folder: &str) -> String {
    let named = here.strip_prefix('?').filter(|rest| rest.starts_with(['$', '~'])).unwrap_or(here);
    if inside(here, folder) || named.starts_with('?') {
        return text;
    }
    let named = if named.contains(char::is_whitespace) { format!("\"{named}\"") } else { named.to_owned() };
    on_one_line(&format!("cd {named} && {text}"))
}

/// As it is written, but for how much space stands between its words.
fn plain(text: &str) -> String {
    text.split_whitespace().filter(|w| *w != "\\").collect::<Vec<_>>().join(" ")
}

impl End {
    fn bad(&self) -> bool {
        matches!(self, End::Failed) || matches!(self, End::With(n) if *n != 0)
    }
}

impl Walk<'_> {
    /// Whether a part of a line cannot be what made it fail.
    fn tame(&self, node: &Node) -> bool {
        match node {
            Node::One(one) => matches!(bare(&one.words).run, Runs::Words(words) if what(&words, self.folder).tame),
            _ => false,
        }
    }

    /// The one of `all` a line that did not end well ended with, if only
    /// one of them can be it.
    fn culprit(&self, all: &[Node]) -> Option<usize> {
        let mut wild = all.iter().enumerate().filter(|(_, node)| !self.tame(node)).map(|(n, _)| n);
        let first = wild.next();
        if wild.next().is_some() { None } else { first }
    }

    /// Whether the shell may have ended at `node` with what the line ended
    /// with: what stands after it never ran then.
    fn leaves(&self, node: &Node, end: &End) -> bool {
        match node {
            Node::One(one) => match one.words.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                ["exit" | "return", n, ..] => match (n.parse::<i64>(), end) {
                    (Ok(n), End::With(end)) => n == *end,
                    (Ok(n), End::Failed) => n != 0,
                    _ => true,
                },
                ["exit" | "return"] => true,
                // Another program takes its place.
                ["exec", rest @ ..] => rest.iter().any(|w| !w.starts_with('-')),
                _ => false,
            },
            Node::And(all) | Node::Then(all) => all.iter().any(|node| self.leaves(node, end)),
            // `cd web || exit 1`: a `cd` that failed says so itself.
            Node::Or(both) => self.leaves(&both.0, end) || !(end.bad() && self.tame(&both.0)) && self.leaves(&both.1, end),
            Node::Pipe(_) | Node::Within(..) | Node::Behind(_) => false,
        }
    }

    /// Walks what runs in a shell of its own: where that goes, and what it
    /// sets, ends with it.
    fn shell(&mut self, node: &Node, end: End, sight: Sight) -> Option<()> {
        let was = (self.here.clone(), self.ends, self.pipes, self.set.clone());
        self.walk(node, end, sight, None)?;
        (self.here, self.ends, self.pipes, self.set) = was;
        Some(())
    }

    /// How what stands right before `after` ended, where the line says it with
    /// one of these `names`: at once, or later where it kept it (`rc=$?`).
    fn says(&self, after: &[Node], names: &[&str]) -> Option<End> {
        let words = |node: &Node| if let Node::One(one) = node { one.words.clone() } else { Vec::new() };
        let next = words(after.first()?);
        let kept = match next.as_slice() {
            [set] => set.split_once('=').filter(|(_, value)| names.contains(value)).map(|(name, _)| vec![format!("${{{name}}}"), format!("${name}")]),
            _ => None,
        };
        let status = match kept {
            Some(names) => after[1..].iter().find_map(|node| status(&words(node), &names, self.told.text)),
            None => status(&next, &names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>(), self.told.text),
        };
        Some(match status? {
            // Ended from outside, by a signal or at its time limit.
            124 | 130 | 137 | 143 => End::Cut,
            n => End::With(n),
        })
    }

    fn walk(&mut self, node: &Node, end: End, sight: Sight, whole: Option<(usize, usize)>) -> Option<()> {
        let hidden = || End::Hidden(Why::Joined);
        match node {
            Node::One(one) => self.one(one, end, sight, whole),
            Node::Within(node, both) => {
                let was = self.both;
                self.both |= *both;
                self.shell(node, end, sight)?;
                self.both = was;
                Some(())
            }
            Node::Behind(node) => {
                let was = self.behind;
                self.behind = true;
                self.shell(node, hidden(), sight)?;
                self.behind = was;
                Some(())
            }
            Node::And(all) => {
                let culprit = self.culprit(all);
                self.chains += 1;
                let (chain, gates) = (self.chains, self.gates.len());
                let mut left = false;
                for (n, node) in all.iter().enumerate() {
                    let its = match &end {
                        End::With(_) | End::Failed if left => hidden(),
                        End::With(0) | End::Hidden(_) => end.clone(),
                        _ if culprit == Some(n) => end.clone(),
                        End::Cut if culprit.is_none() && n + 1 == all.len() => End::Cut,
                        _ => hidden(),
                    };
                    left |= self.leaves(node, &end);
                    let from = self.parts.len();
                    self.walk(node, its, sight, None)?;
                    self.gates.extend(finds(node));
                    let alone = matches!(node, Node::One(_)) && self.parts.len() == from + 1;
                    for part in &mut self.parts[from..] {
                        part.held.push(chain);
                        if alone {
                            part.breaks = Some(chain);
                        }
                    }
                }
                self.gates.truncate(gates);
                Some(())
            }
            Node::Or(both) => {
                // `|| exit 1` tells the end of what stands before it.
                let gives_up = matches!(&both.1, Node::One(one) if matches!(one.words[0].as_str(), "false" | "exit") && one.words.get(1).is_none_or(|n| n != "0") && (one.words[0] == "false" || one.words.len() > 1));
                let (left, right) = match &end {
                    End::With(0) if gives_up => (End::With(0), hidden()),
                    end if end.bad() => (End::Failed, end.clone()),
                    End::Cut if self.tame(&both.1) => (End::Cut, hidden()),
                    End::Cut => (hidden(), End::Cut),
                    End::Hidden(_) => (end.clone(), end.clone()),
                    _ => (hidden(), hidden()),
                };
                self.walk(&both.0, left, sight, None)?;
                self.walk(&both.1, right, sight, None)
            }
            Node::Then(all) => {
                let culprit = self.culprit(all);
                let mut left = false;
                for (n, node) in all.iter().enumerate() {
                    let last = n + 1 == all.len();
                    self.first = self.says(&all[n + 1..], &["${PIPESTATUS[0]}", "${PIPESTATUS}", "$PIPESTATUS", "${pipestatus[1]}", "$pipestatus[1]"]);
                    let its = match &end {
                        _ if let Some(end) = self.says(&all[n + 1..], &["$?"]) => end,
                        End::With(_) | End::Failed if left => hidden(),
                        End::Cut if culprit == Some(n) || culprit.is_none() && last => End::Cut,
                        End::Cut => hidden(),
                        // It ended at the first that failed.
                        end if self.ends && end.bad() => if culprit == Some(n) { end.clone() } else { hidden() },
                        _ if last => end.clone(),
                        // With `set -e` what comes after ran, so this ended
                        // with 0.
                        End::With(0) if self.ends && matches!(node, Node::One(_) | Node::Pipe(_) | Node::Within(..)) => End::With(0),
                        End::Hidden(Why::Untold) => end.clone(),
                        _ => hidden(),
                    };
                    left |= self.leaves(node, &end);
                    self.walk(node, its, sight, None)?;
                    // After `cd web || exit 1` it goes on where that went well.
                    if self.ends || matches!(node, Node::Or(_)) {
                        self.gates.extend(finds(node));
                    }
                }
                Some(())
            }
            Node::Pipe(all) => {
                self.pipe += 1;
                let told = self.first.take();
                let words: Vec<Vec<String>> = all
                    .iter()
                    .map(|node| match node {
                        Node::One(one) => match bare(&one.words).run {
                            Runs::Words(words) => words,
                            Runs::Script { .. } => one.words.clone(),
                        },
                        _ => vec!["(…)".into()],
                    })
                    .collect();
                let last = words.last().and_then(|w| w.first()).map(|w| name_of(w).to_owned()).unwrap_or_default();
                let place = |node: &Node| if let Node::One(one) = node { Some((one.from, one.to)) } else { None };
                let span = place(&all[0]).zip(all.last().and_then(place)).map(|(first, last)| (first.0, last.1));
                let folder = self.here.clone();
                let (first, follows) = (self.parts.len(), self.follows);
                for (n, node) in all.iter().enumerate() {
                    self.follows |= self.parts[first..].iter().any(|part| part.check.is_some());
                    let after = &words[n + 1..];
                    // What a later one of them writes to a file is seen by
                    // nobody.
                    let kept = all[n + 1..].iter().any(|node| matches!(node, Node::One(one) if !one.into.is_empty()));
                    let left = if kept { Sight::Nothing } else { sight };
                    let only_passes = after.iter().all(|w| matches!(w.first().map(|w| name_of(w)), Some("tail" | "tee" | "cat")));
                    let its = match &end {
                        _ if n == 0 && let Some(told) = &told => told.clone(),
                        _ if after.is_empty() => end.clone(),
                        End::Cut => End::Cut,
                        End::With(0) if self.pipes => End::With(0),
                        end if self.pipes && only_passes && end.bad() => end.clone(),
                        _ => End::Hidden(Why::Piped(last.clone())),
                    };
                    let from = self.parts.len();
                    let was = self.piped;
                    self.piped |= !after.is_empty();
                    self.walk(node, its, left, span.filter(|_| all.len() > 1))?;
                    self.piped = was;
                    // Each is a shell of its own: a `cd` in it ends with it.
                    self.here.clone_from(&folder);
                    let rows = (!self.piped && !self.told.text.is_empty()).then(|| self.told.text.lines().count());
                    for part in &mut self.parts[from..] {
                        let tool = part.check.map(|(_, tool)| tool);
                        let left = after.iter().enumerate().map(|(at, w)| through(w, tool, rows.filter(|_| at + 1 == after.len()))).min();
                        part.sight = part.sight.min(left.unwrap_or(Sight::Whole));
                        part.rows = after.iter().filter_map(|w| shown_by(w)).chain(part.rows).min();
                    }
                    // What a pipe writes on the way.
                    let tee = |w: &&Vec<String>| !kept && w.first().is_some_and(|w| name_of(w) == "tee") && !w.iter().any(|w| matches!(w.as_str(), "-a" | "--append"));
                    let files: Vec<String> = after.iter().filter(tee).flat_map(|w| w[1..].iter().filter(|w| !w.starts_with('-')).cloned()).collect();
                    for part in &mut self.parts[from..] {
                        part.into.extend(files.iter().cloned());
                        // What only reads a pipe prints what that gave it.
                        part.prints &= n == 0;
                        part.follows = n > 0 && part.check.is_none();
                    }
                }
                self.follows = follows;
                Some(())
            }
        }
    }

    fn one(&mut self, one: &One, end: End, sight: Sight, whole: Option<(usize, usize)>) -> Option<()> {
        if whole.is_none() {
            self.pipe += 1;
        }
        let (from, to) = whole.unwrap_or((one.from, one.to));
        let text = on_one_line(self.line.get(from..to).unwrap_or_default());
        // The shortest of those it stands in. One that was not up yet, when all
        // of the line had ended, has struck none.
        let limited = [self.limited, limit(&one.words)].into_iter().flatten().reduce(f64::min).filter(|limit| self.told.ms.is_none_or(|ms| ms + super::TOLD_LATE >= *limit));
        let both = self.both || one.both;
        let Bare { run, set, folder } = bare(&one.words);
        let set = [self.set.clone(), set].concat();
        // Where it alone runs: what comes after it stands where it stood.
        let here = folder.map(|to| into_folder(&self.here, &to));
        let words = match run {
            Runs::Words(words) => words,
            Runs::Script { text: script, ends, pipes } => {
                if self.deep >= 3 || !one.into.is_empty() {
                    return None;
                }
                let node = read(&script)?;
                let mut inner = Walk { line: &script, told: self.told, folder: self.folder, own: self.own, here: here.unwrap_or_else(|| self.here.clone()), ends, pipes, set, limited, behind: self.behind, both, piped: self.piped, follows: self.follows, gates: self.gates.clone(), first: None, pipe: self.pipe, parts: Vec::new(), chains: self.chains, deep: self.deep + 1 };
                inner.walk(&node, end, sight, None)?;
                (self.pipe, self.chains) = (inner.pipe, inner.chains);
                self.parts.append(&mut inner.parts);
                return Some(());
            }
        };
        match words.first().map(String::as_str) {
            Some("cd" | "pushd") => self.here = into_folder(&self.here, words.get(1).map(String::as_str).unwrap_or_default()),
            Some("popd") => self.here = into_folder(&self.here, "-"),
            Some(name @ ("set" | "setopt" | "unsetopt")) => {
                let mut on = name != "unsetopt";
                for word in &words[1..] {
                    match word.as_str() {
                        "errexit" => self.ends = on,
                        "pipefail" => self.pipes = on,
                        word if word.starts_with(['-', '+']) && !word.starts_with("--") => {
                            on = word.starts_with('-');
                            if word.contains('e') {
                                self.ends = on;
                            }
                        }
                        _ => {}
                    }
                }
            }
            // It holds for what comes after it in the line.
            None => self.set.clone_from(&set),
            Some("export") => self.set.extend(words[1..].iter().filter(|w| assigns(w) && !about_printing(w)).cloned()),
            _ => {}
        }
        let mut is = what(&words, self.folder);
        // One the project keeps as its own, word for word.
        let alone = plain(self.line.get(one.from..one.last).unwrap_or_default());
        if let Some((_, kind)) = self.own.iter().find(|(command, _)| plain(command) == alone)
            && is.checks.is_empty()
            && is.writes.is_none()
        {
            is = Is { unknown: *kind != Kind::Tests, ..check(*kind, Tool::Any) };
        }
        let here = here.unwrap_or_else(|| self.here.clone());
        // Somewhere else it changes nothing here.
        is.away |= outside(&here, self.folder) && !words.iter().any(|w| !self.folder.is_empty() && w.starts_with(self.folder));
        // It writes a file by what it prints. What a test or a check said,
        // kept in one, is nothing they are held to.
        if let Some(file) = &one.file
            && is.checks.is_empty()
            && is.writes.is_none()
            && !self.follows
        {
            let away = outside(&into_folder(&here, file), self.folder);
            // One nobody knows may have written others besides.
            if !(is.unknown && away) {
                is.writes = Some(cut(&plain(&format!("{} > {file}", words.first().map(|w| name_of(w)).unwrap_or_default())), 40));
                is.away = away;
            }
        }
        let sight = if one.into.is_empty() { sight } else { Sight::Nothing };
        // Of several in one the end says how all of them went, or that one
        // did not go well.
        let end = if is.checks.len() > 1 && end.bad() { End::Hidden(Why::Joined) } else { end };
        let part = |check: Option<(Kind, Tool)>, alone: String, text: String| Part {
            check,
            text,
            alone,
            words: words.clone(),
            needs: [self.gates.clone(), needs(&one.words, &words)].concat(),
            set: set.clone(),
            here: here.clone(),
            end: end.clone(),
            sight,
            rows: None,
            among: Among::Own,
            between: (None, None),
            beside: false,
            quiet: one.quiet,
            both,
            limited: limited.is_some() || self.behind,
            behind: self.behind,
            writes: is.writes.clone(),
            away: is.away,
            abroad: abroad(&here, &words, self.folder),
            unknown: is.unknown,
            watches: is.watches || watches(&words),
            open: is.open,
            idle: is.idle,
            follows: false,
            breaks: None,
            held: Vec::new(),
            hooks: is.hooks.as_ref().map(|(at, what)| (into_folder(&here, at), what.clone())),
            prints: is.prints,
            pipe: self.pipe,
            into: one.into.clone(),
        };
        if is.checks.is_empty() {
            self.parts.push(part(None, text.clone(), text));
        } else {
            let all: Vec<Part> = is
                .checks
                .iter()
                .map(|(kind, tool, task)| {
                    let alone = task.clone().unwrap_or_else(|| text.clone());
                    let mut part = part(Some((*kind, *tool)), alone.clone(), there(alone, &self.here, self.folder));
                    if let Some(task) = task {
                        part.words = task.split(' ').map(str::to_owned).chain(is.given.iter().cloned()).collect();
                    }
                    part
                })
                .collect();
            self.parts.extend(all);
        }
        Some(())
    }
}

fn read(line: &str) -> Option<Node> {
    if line.len() > LONGEST {
        return None;
    }
    let mut reader = Reader { tokens: tokens(line)?, at: 0 };
    let signs = |some: &[&str]| reader.tokens.iter().filter(|token| matches!(token, Token::Op(op) if some.contains(op))).count();
    if signs(&["(", "||"]) > DEEPEST || signs(&["&&", "|", ";", "&"]) > COMMANDS {
        return None;
    }
    let node = reader.lines(false)?;
    (reader.at == reader.tokens.len()).then_some(node)
}

/// The commands of the one pipe that a line is, `timeout 20 rg -n main | head`,
/// each by its words without what only stands before it, and the folder the
/// line goes to first, where it does. None of a line that does more than that,
/// or prints elsewhere.
pub fn one_pipe(line: &str) -> Option<(Option<String>, Vec<Vec<String>>)> {
    let words = |node: &Node| match node {
        Node::One(one) if one.into.is_empty() => Some(one.words.clone()),
        _ => None,
    };
    let goes = |node: &Node| words(node).and_then(|words| <[String; 2]>::try_from(words).ok()).filter(|[cd, _]| cd == "cd").map(|[_, to]| to);
    let nothing = |node: &Node| words(node).is_some_and(|words| matches!(words.as_slice(), [one] if one == "true" || one == ":"));
    let (mut node, mut folder) = (read(line)?, None);
    let node = loop {
        node = match node {
            // Whatever comes of it, the line goes on.
            Node::Or(both) if nothing(&both.1) => both.0,
            Node::And(mut all) | Node::Then(mut all) if folder.is_none() && all.len() == 2 && goes(&all[0]).is_some() => {
                let rest = all.pop()?;
                folder = goes(&all[0]);
                rest
            }
            node => break node,
        };
    };
    let all = if let Node::Pipe(all) = node { all } else { vec![node] };
    let bare = |node: &Node| match bare(&words(node)?) {
        Bare { run: Runs::Words(words), folder: None, .. } if !words.is_empty() => Some(words),
        _ => None,
    };
    Some((folder, all.iter().map(bare).collect::<Option<_>>()?))
}

/// A file that one of Moonship's own commands saved: a picture of a page,
/// or a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub path: PathBuf,
    pub clip: bool,
}

/// What the commands of `line`, which began in the folder `here`, saved of
/// Moonship's browser: `screenshot`, `fullpage`, `attachment` and
/// `record … stop`. One whose path a variable is part of is left out.
pub fn left(line: &str, here: &str, folder: &str, home: Option<&str>) -> Vec<Left> {
    let Some(parts) = apart(line, &End::With(0), &mut here.to_owned(), folder, &[]) else { return Vec::new() };
    let mut all = Vec::new();
    for part in &parts {
        let words: Vec<&str> = part.words.iter().map(String::as_str).filter(|w| !w.starts_with("--")).collect();
        let [program, "browser", rest @ ..] = words.as_slice() else { continue };
        let (path, clip) = match rest {
            ["screenshot" | "fullpage", _, path] => (*path, false),
            ["attachment", _, _, path] => (*path, path.to_ascii_lowercase().ends_with(".mp4")),
            ["record", _, "stop", path] => (*path, true),
            _ => continue,
        };
        if name_of(program) != "moonship" || path == "-" || path.contains(['$', '*', '?', '{']) {
            continue;
        }
        let whole = match (path.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) => format!("{}/{rest}", home.trim_end_matches('/')),
            _ => into_folder(&part.here, path),
        };
        if whole.starts_with('/') {
            all.push(Left { path: whole.into(), clip });
        }
    }
    all
}

/// The page of Moonship's browser that the commands of `line` worked with last,
/// by its number: as the line names it, or, of one just opened, as it printed
/// that in `out`.
pub fn page_of(line: &str, out: &str) -> Option<u32> {
    if !line.contains("browser") {
        return None;
    }
    let parts = apart(line, &End::With(0), &mut String::from("/"), "/", &[])?;
    parts.iter().rev().find_map(|part| {
        let words: Vec<&str> = part.words.iter().map(String::as_str).filter(|w| !w.starts_with("--")).collect();
        let [program, "browser", what, rest @ ..] = words.as_slice() else { return None };
        let number = |word: &str| word.trim().parse().ok().filter(|page| *page > 0);
        (name_of(program) == "moonship").then_some(())?;
        match (*what, rest) {
            ("open", _) => number(out.lines().next()?),
            ("close" | "list" | "status" | "help", _) => None,
            (_, [page, ..]) => number(page),
            _ => None,
        }
    })
}

/// One of the project's own commands as a whole, whatever it is made of,
/// begun in the folder `here` of a chat of `folder`.
pub fn own(command: &str, kind: Kind, end: End, here: &str, folder: &str) -> Part {
    Part {
        check: Some((kind, Tool::Any)),
        text: there(on_one_line(command), here, folder),
        alone: on_one_line(command),
        words: vec![plain(command)],
        needs: command.split_whitespace().take(1).map(str::to_owned).collect(),
        set: Vec::new(),
        here: here.to_owned(),
        end,
        sight: Sight::Whole,
        rows: None,
        among: Among::Own,
        between: (None, None),
        beside: false,
        quiet: false,
        both: false,
        limited: false,
        behind: false,
        writes: None,
        away: false,
        abroad: !inside(here, folder),
        unknown: kind != Kind::Tests,
        watches: false,
        open: false,
        idle: false,
        follows: false,
        breaks: None,
        held: Vec::new(),
        hooks: None,
        prints: false,
        pipe: 0,
        into: Vec::new(),
    }
}

/// The files a line writes that is not taken apart for the text it holds
/// (`cat > src/a.rs <<EOF`): what each is called, and whether it is surely
/// outside the chat's folder. What stands after the text is not looked at.
pub fn poured(line: &str, here: &str, folder: &str) -> Vec<(String, bool)> {
    let Some((before, rest)) = line.split_once("<<") else { return Vec::new() };
    let rest = rest.trim_start_matches('-').trim_start();
    // Without the word that ends the text.
    let after = rest.find(|c: char| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '>' | ')')).map_or("", |at| &rest[at..]);
    let first = format!("{before} {}", after.lines().next().unwrap_or_default());
    let parts = apart(&first, &End::With(0), &mut here.to_owned(), folder, &[]).unwrap_or_default();
    parts.into_iter().filter_map(|part| Some((part.writes?, part.away))).collect()
}

/// The commands of `line`, which ended with `end`, in their order; none
/// where it cannot be taken apart. `here` is the folder it began in, and is
/// the one it ended in afterwards; `folder` the chat's; `named` are the
/// project's own commands that test or check, word for word.
pub fn apart(line: &str, end: &End, here: &mut String, folder: &str, named: &[(String, Kind)]) -> Option<Vec<Part>> {
    apart_by(line, Told::default(), end, here, folder, named)
}

/// The same of one of which more is `told`: what it printed may say how one of
/// its commands ended, and which words are whose.
pub fn apart_by(line: &str, told: Told, end: &End, here: &mut String, folder: &str, named: &[(String, Kind)]) -> Option<Vec<Part>> {
    let node = read(line);
    // One of the project's own may be more than one command.
    if let Some((_, kind)) = named.iter().find(|(command, _)| plain(command) == plain(line))
        && !matches!(node, Some(Node::One(_) | Node::Pipe(_)))
    {
        return Some(vec![own(line, *kind, end.clone(), here, folder)]);
    }
    let mut walk = Walk { line, told, folder, own: named, here: here.clone(), ends: false, pipes: false, set: Vec::new(), limited: None, behind: false, both: false, piped: false, follows: false, gates: Vec::new(), first: None, pipe: 0, parts: Vec::new(), chains: 0, deep: 0 };
    walk.walk(&node?, end.clone(), Sight::Whole, None)?;
    here.clone_from(&walk.here);
    let mut parts = walk.parts;
    let titles = titles(&parts, told.text);
    let title = |one: Option<&(usize, String)>| one.map(|(_, title)| title.clone());
    let shown: Vec<usize> = (0..parts.len()).map(|n| if parts[n].sight == Sight::Nothing { shows(&parts, n).next().unwrap_or(n) } else { n }).collect();
    for (part, at) in parts.iter_mut().zip(shown) {
        part.between = (title(titles.iter().rfind(|(title, _)| *title < at)), title(titles.iter().find(|(title, _)| *title > at)));
    }
    let all = parts.clone();
    for (n, part) in parts.iter_mut().enumerate() {
        if let Some(check) = part.check.or(part.open.then_some((Kind::Tests, Tool::Any))) {
            stand(part, check, n, &all);
        }
    }
    Some(parts)
}

/// Which of the commands after the `n`th show a file that this wrote.
fn shows(parts: &[Part], n: usize) -> impl Iterator<Item = usize> {
    let part = &parts[n];
    (n + 1..parts.len()).filter(move |at| parts[*at].pipe != part.pipe && parts[*at].words.iter().skip(1).any(|w| part.into.contains(w)))
}

/// Where the words of a line stand that it prints itself between two of its
/// commands, `echo "== web"`: each with the place of what prints it, if
/// nothing else in `text` is like it. None where the errors of a test or a
/// check go another way than the rest it prints: those stand elsewhere.
fn titles(parts: &[Part], text: &str) -> Vec<(usize, String)> {
    let alone = |part: &Part| part.into.is_empty() && !part.behind && parts.iter().filter(|other| other.pipe == part.pipe).count() == 1;
    let own: Vec<(usize, String)> = parts.iter().enumerate().filter(|(_, part)| alone(part)).filter_map(|(at, part)| Some((at, prints(&part.words).into_iter().find(|line| !line.is_empty() && !line.contains('$'))?))).collect();
    if own.is_empty() || !parts.iter().filter(|part| part.check.is_some() && part.sight > Sight::Nothing).all(|part| part.both) {
        return Vec::new();
    }
    let lines = ends::plain(text);
    let mut last = None;
    let mut told = Vec::new();
    for (at, title) in own {
        let mut places = lines.iter().enumerate().filter(|(_, line)| **line == title).map(|(place, _)| place);
        let (place, more) = (places.next(), places.next());
        if place.is_some() && more.is_none() && place > last {
            last = place;
            told.push((at, title));
        }
    }
    told
}

/// Works out for a test or a check, the `n`th of `all`, how much of its words
/// is in sight, and whose stand among them.
fn stand(part: &mut Part, (kind, tool): (Kind, Tool), n: usize, all: &[Part]) {
    // One that runs behind the line says its words whenever it likes.
    let (mut mixed, mut before, mut alike) = (false, !part.behind, !part.behind);
    let (mut nth, mut runs) = (0, 1);
    let shown: Vec<usize> = shows(all, n).collect();
    for (at, other) in all.iter().enumerate().filter(|(at, other)| *at != n && other.between == part.between) {
        // It shows this one's words, and another file's with them if it is
        // given more than that.
        let (mixes, same) = if shown.contains(&at) {
            let left = through(&other.words, Some(tool), None).min(other.sight);
            part.sight = if part.sight == Sight::Nothing { left } else { part.sight.min(Sight::End) };
            part.rows = shown_by(&other.words).into_iter().chain(other.rows).chain(part.rows).min();
            let searches = matches!(other.words.first().map(|w| name_of(w)), Some("grep" | "egrep" | "rg"));
            (other.words.iter().skip(1).filter(|w| !w.starts_with('-') && !w.chars().all(|c| c.is_ascii_digit())).skip(usize::from(searches)).any(|w| !part.into.contains(w)), false)
        } else {
            match other.check {
                Some((_, its)) if its == Tool::GradleTask && tool == its && other.pipe == part.pipe => (false, false),
                Some((its_kind, its)) => {
                    part.beside |= its.compiles();
                    let tests = kind == Kind::Tests && its_kind == Kind::Tests;
                    // Of each its end is in sight, or that it did not go well.
                    let same = its == tool && its != Tool::Any && !other.behind && !other.limited && !other.quiet && other.sight >= Sight::Errors;
                    (its == tool && its != Tool::Any || tests && (its == Tool::Any || tool == Tool::Any), same)
                }
                None => (other.pipe != part.pipe && (other.prints || ends::echoes(&other.words, tool, part.sight)), false),
            }
        };
        mixed |= mixes;
        before &= !mixes || at < n && !other.behind;
        alike &= !mixes || same;
        runs += usize::from(mixes && same);
        nth += usize::from(mixes && same && at < n);
    }
    part.among = match (mixed, alike, before) {
        (false, ..) => Among::Own,
        (_, true, _) => Among::Runs(nth, runs),
        (_, _, true) => Among::Last,
        _ => Among::Others,
    };
}
