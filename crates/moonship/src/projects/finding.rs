//! `projects find`: the lines of a project's files that hold some words,
//! read on the computer the project is on. ripgrep reads them where that
//! computer has it, else `git grep`, else Moonship walks the folder itself;
//! where there is Git, what it ignores stays out. A search is bounded in
//! lines, in time and in the size of a file it reads, and a newer search of
//! the same workspace stops it.
//!
//! The window looks for no words in files any more: a program in a Terminal
//! asks for this, and the window of an earlier Moonship on another computer,
//! for which `replacing` stays as well.
//!
//! The bounds are those T3 Code and Orca keep (T3 Code's
//! `apps/server/src/workspace/Layers/WorkspaceEntries.ts`, Orca's
//! `src/main/ipc/filesystem-search.ts`): lines cut short around the first
//! match, files over a megabyte left out, a cap on matches in all and in
//! one file, and a time after which what was found is answered as it is.
use crate::chat::js::J;
use crate::letters;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub(super) const USAGE: &str = "Use projects find ID WORDS [--case] [--word] [--regex] [--files PATTERNS].";
/// Lines found at most, in all and in one file.
const LINES: usize = 2000;
const PER_FILE: usize = 100;
/// The most of a line an answer carries, in characters, and how many of
/// them come before the first match where it is cut.
const SHOWN: usize = 240;
const BEFORE: usize = 40;
/// A file larger is not read.
const FILE_BYTES: u64 = 1 << 20;
/// How long a search may take.
const SECONDS: u64 = 8;
/// Files the walk reads at most, where neither ripgrep nor Git can.
const WALKED: usize = 50_000;
/// The longest words, and the longest pattern of files.
const WORDS: usize = 1000;
const PATTERN: usize = 200;
/// The longest line of a tool's output read whole.
const OUTPUT_LINE: u64 = 64 << 10;

/// Why a search found less than there is.
const MANY: &str = "more than 2,000 lines";
const LATE: &str = "it took more than 8 seconds";
const WALK_MANY: &str = "more than 50,000 files";
/// A newer search of the same workspace began: this one's answer goes
/// to no one.
pub(crate) const STOPPED: &str = "A newer search took its place.";

/// What is looked for.
#[derive(Clone, Debug)]
pub(crate) struct Query {
    pub words: String,
    /// Upper and lower case are told apart.
    pub case: bool,
    /// Only where the words stand alone, not inside a longer word.
    pub word: bool,
    /// Patterns of the files read, and with `!` of those left out.
    pub files: Vec<String>,
    /// The words are a regular expression, read (0.31).
    pub pattern: Option<super::pattern::Pattern>,
}

/// Queries are alike by what they ask.
impl PartialEq for Query {
    fn eq(&self, other: &Query) -> bool {
        (&self.words, self.case, self.word, &self.files, self.pattern.is_some()) == (&other.words, other.case, other.word, &other.files, other.pattern.is_some())
    }
}

impl Eq for Query {}

/// The words and options of `projects find ID …`, after its ID.
pub(crate) fn query(args: &[&str]) -> Result<Query, String> {
    let (words, options) = args.split_first().ok_or(USAGE)?;
    if words.trim().is_empty() || words.len() > WORDS || words.chars().any(char::is_control) {
        return Err("Type the words to find, on one line, up to 1,000 characters.".into());
    }
    let mut query = Query { words: (*words).to_owned(), case: false, word: false, files: Vec::new(), pattern: None };
    let mut regex = false;
    let mut rest = options.iter();
    while let Some(option) = rest.next() {
        match *option {
            "--case" => query.case = true,
            "--word" => query.word = true,
            "--regex" => regex = true,
            "--files" => query.files = patterns(rest.next().ok_or(USAGE)?)?,
            _ => return Err(USAGE.into()),
        }
    }
    if regex {
        query.pattern = Some(super::pattern::Pattern::new(&query.words, query.case)?);
    }
    Ok(query)
}

/// Patterns of files as a person writes them: apart by commas, each
/// `*.rs`, `src/**` or `!tests` to leave out.
pub(crate) fn patterns(text: &str) -> Result<Vec<String>, String> {
    let all: Vec<String> = text.split(',').map(str::trim).filter(|p| !p.is_empty() && *p != "!").map(str::to_owned).collect();
    let bad = |p: &String| p.len() > PATTERN || p.chars().any(char::is_control) || p.matches('*').count() > 8 || p.contains("..");
    if all.len() > 32 || all.iter().any(bad) {
        return Err("Write up to 32 patterns of files, each short, such as *.rs, src/** or !tests.".into());
    }
    Ok(all)
}

/// `projects find ID WORDS …`: the lines of the workspace's project that
/// hold the words, by file, as JSON.
pub(super) fn find(mut core: UnixStream, id: &str, args: &[&str]) -> Result<String, String> {
    let query = query(args)?;
    let folder = super::saved_folder(&mut core, id)?;
    drop(core);
    let folder = Path::new(&folder);
    if !folder.is_dir() {
        return Err("This workspace’s folder is not there any more.".into());
    }
    let (root, git) = root_of(folder);
    let stop = Stop::begin(id);
    let mut found = Found { root: root.to_string_lossy().into_owned(), ..Found::default() };
    found.cut = search(&root, git, &query, &stop, &mut found)?;
    found.weigh(&root);
    Ok(found.json())
}

/// Where the paths found begin: the checkout the folder is in, as the
/// Files card has it, or the folder.
pub(super) fn root_of(folder: &Path) -> (PathBuf, bool) {
    let shown = git(folder).map(|mut git| git.args(["rev-parse", "--show-toplevel"]).stderr(Stdio::null()).output());
    match shown {
        Ok(Ok(out)) if out.status.success() => {
            let root = String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_owned();
            let root = PathBuf::from(root);
            if root.is_absolute() && folder.starts_with(&root) { (root, true) } else { (folder.to_owned(), false) }
        }
        _ => (folder.to_owned(), false),
    }
}

/// By ripgrep, else Git, else a walk: why less was found than there is.
/// A regular expression is read here, the same everywhere: the files are
/// listed by those tools as they would read them, and each is read here.
fn search(root: &Path, git: bool, query: &Query, stop: &Stop, found: &mut Found) -> Result<Option<&'static str>, String> {
    if query.pattern.is_some() {
        return search_by_pattern(root, git, query, stop, found);
    }
    if let Some(rg) = crate::agents::program_path("rg") {
        return by_ripgrep(&rg, root, query, stop, found);
    }
    if git {
        return by_git(root, query, stop, found);
    }
    found.by = "Moonship";
    walk(root, query, stop, found)
}

fn by_ripgrep(rg: &Path, root: &Path, query: &Query, stop: &Stop, found: &mut Found) -> Result<Option<&'static str>, String> {
    found.by = "ripgrep";
    run(ripgrep(rg, root, query), stop, |line| match parse_ripgrep(line) {
        Some((path, number, text)) => found.add(&path, number, &text, query, true),
        None => true,
    })
}

fn by_git(root: &Path, query: &Query, stop: &Stop, found: &mut Found) -> Result<Option<&'static str>, String> {
    found.by = "git grep";
    let marked = git_words(query).is_none();
    run(git_grep(root, query)?, stop, |line| match parse_git(line) {
        Some((path, number, text)) => found.add(&path, number, &text, query, marked),
        None => true,
    })
}

fn ripgrep(rg: &Path, root: &Path, query: &Query) -> Command {
    let mut command = Command::new(rg);
    command.current_dir(root).env_remove("RIPGREP_CONFIG_PATH");
    command.args([
        "--no-config",
        "--null",
        "--line-number",
        "--no-heading",
        "--color=never",
        "--no-messages",
        "--hidden",
        "--glob=!.git",
        "--max-filesize=1M",
        "--max-count=100",
        "--max-columns=4096",
        "--max-columns-preview",
    ]);
    command.arg(if query.case { "--case-sensitive" } else { "--ignore-case" });
    let words = i_in_any_case(query, |c| match c {
        'I' => "[iİı]".into(),
        'ı' => "(?-i:[ıI])".into(),
        'i' | 'İ' => "[iİ]".into(),
        c if r"\.+*?()|[]{}^$#&-~".contains(c) => format!(r"\{c}"),
        c => c.into(),
    });
    if words.is_none() {
        command.arg("--fixed-strings");
    }
    if query.word {
        command.arg("--word-regexp");
    }
    for pattern in &query.files {
        command.arg("--glob").arg(pattern.trim_start_matches("./"));
    }
    command.arg("--regexp").arg(words.as_ref().unwrap_or(&query.words)).arg("--").arg(".");
    command
}

/// The words as a regular expression of a tool's, `written` a character at a
/// time, where they have an i whose case is left aside: a tool takes i and I
/// for one another alone, not İ and i nor ı and I. None where it is to look
/// for the words as they are.
fn i_in_any_case(query: &Query, written: impl Fn(char) -> String) -> Option<String> {
    let i = |c: char| matches!(c, 'i' | 'I' | 'İ' | 'ı');
    (!query.case && query.words.contains(i)).then(|| query.words.chars().map(written).collect())
}

/// `path NUL number : text`, as ripgrep writes with `--null`.
fn parse_ripgrep(line: &[u8]) -> Option<(String, usize, String)> {
    let at = line.iter().position(|b| *b == 0)?;
    let (path, rest) = (&line[..at], &line[at + 1..]);
    let colon = rest.iter().position(|b| *b == b':')?;
    let number = std::str::from_utf8(&rest[..colon]).ok()?.parse().ok()?;
    let path = std::str::from_utf8(path).ok()?;
    Some((path.strip_prefix("./").unwrap_or(path).to_owned(), number, String::from_utf8_lossy(&rest[colon + 1..]).into_owned()))
}

fn git_grep(root: &Path, query: &Query) -> Result<Command, String> {
    let mut command = git(root)?;
    command.args(["grep", "--line-number", "-I", "--null", "--no-color", "--untracked", "--exclude-standard"]);
    if !query.case {
        command.arg("--ignore-case");
    }
    let words = git_words(query);
    command.arg(if words.is_some() { "--extended-regexp" } else { "--fixed-strings" });
    if query.word {
        command.arg("--word-regexp");
    }
    command.arg("-e").arg(words.as_ref().unwrap_or(&query.words)).arg("--");
    for pattern in &query.files {
        let (out, pattern) = match pattern.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, pattern.as_str()),
        };
        let pattern = pattern.trim_start_matches("./").trim_start_matches('/');
        let magic = if out { ":(glob,exclude)" } else { ":(glob)" };
        let anywhere = if pattern.contains('/') { "" } else { "**/" };
        command.arg(format!("{magic}{anywhere}{pattern}")).arg(format!("{magic}{anywhere}{pattern}/**"));
    }
    Ok(command)
}

/// The words as Git's own regular expression, where they need one: each
/// letter that is not ASCII by its bytes, as Git may know nothing else of it.
/// It takes ı for i there too: its lines are looked through again.
fn git_words(query: &Query) -> Option<String> {
    i_in_any_case(query, |c| match c {
        'I' | 'ı' => "(I|ı|İ)".into(),
        'i' | 'İ' => "(i|İ)".into(),
        c if r"\.+*?()|[]{}^$".contains(c) => format!(r"\{c}"),
        c => c.into(),
    })
}

/// `path NUL number NUL text`, as `git grep --null` writes.
fn parse_git(line: &[u8]) -> Option<(String, usize, String)> {
    let mut parts = line.splitn(3, |b| *b == 0);
    let path = std::str::from_utf8(parts.next()?).ok()?.to_owned();
    let number = std::str::from_utf8(parts.next()?).ok()?.parse().ok()?;
    Some((path, number, String::from_utf8_lossy(parts.next()?).into_owned()))
}

/// Git, as the rest of Moonship runs it: no pager, no hooks, no prompt,
/// none of the caller's `GIT_` variables, and no program of the
/// repository's own that a person did not allow.
fn git(folder: &Path) -> Result<Command, String> {
    let mut command = crate::review::ship::programs::git(folder)?;
    command.args(["--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "color.ui=false"]);
    Ok(command)
}

/// Runs a tool, giving each line it writes to `each` until it says to
/// stop: why it found less than there is, or that a newer search came.
fn run(mut command: Command, stop: &Stop, mut each: impl FnMut(&[u8]) -> bool) -> Result<Option<&'static str>, String> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| "The project’s files could not be searched here.".to_owned())?;
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("The project’s files could not be searched here.".into());
    };
    let child = Arc::new(Mutex::new(child));
    let done = Arc::new(AtomicBool::new(false));
    // What stops it while it writes nothing: time, or a newer search.
    let watch = {
        let (child, done, stop) = (child.clone(), done.clone(), stop.0.clone());
        std::thread::Builder::new().name("finding".into()).spawn(move || {
            while !done.load(Ordering::Relaxed) {
                if stop.over() {
                    let _ = child.lock().unwrap_or_else(PoisonError::into_inner).kill();
                    return;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        })
    };
    let mut reader = BufReader::new(out);
    let mut line = Vec::new();
    let mut ended = None;
    loop {
        line.clear();
        match (&mut reader).take(OUTPUT_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if line.last() != Some(&b'\n') && line.len() as u64 >= OUTPUT_LINE {
            // A line too long to read whole: the rest of it is passed.
            let mut rest = Vec::new();
            while matches!((&mut reader).take(OUTPUT_LINE).read_until(b'\n', &mut rest), Ok(n) if n > 0) && rest.last() != Some(&b'\n') {
                rest.clear();
            }
            continue;
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if !each(&line) {
            ended = Some(MANY);
            break;
        }
        if stop.over() {
            break;
        }
    }
    done.store(true, Ordering::Relaxed);
    {
        let mut child = child.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Ok(watch) = watch {
        let _ = watch.join();
    }
    if stop.newer() {
        return Err(STOPPED.into());
    }
    Ok(ended.or_else(|| stop.late().then_some(LATE)))
}

/// The files a regular expression is looked for in, as ripgrep or Git list
/// them (what Git ignores left out), else the walk's; each read here.
fn search_by_pattern(root: &Path, git: bool, query: &Query, stop: &Stop, found: &mut Found) -> Result<Option<&'static str>, String> {
    let mut paths = Vec::new();
    let listed = if let Some(rg) = crate::agents::program_path("rg") {
        found.by = "ripgrep";
        let mut command = Command::new(rg);
        command.current_dir(root).env_remove("RIPGREP_CONFIG_PATH");
        command.args(["--no-config", "--files", "--null", "--hidden", "--glob=!.git", "--max-filesize=1M"]);
        for pattern in &query.files {
            command.arg("--glob").arg(pattern.trim_start_matches("./"));
        }
        Some(command)
    } else if git {
        found.by = "git";
        let mut command = git_command(root)?;
        command.args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"]);
        Some(command)
    } else {
        None
    };
    match listed {
        Some(command) => {
            let ended = run_nul(command, stop, |path| {
                let path = path.strip_prefix("./").unwrap_or(path);
                if wanted(path, &query.files) {
                    paths.push(path.to_owned());
                }
                paths.len() <= WALKED
            })?;
            if ended.is_some() || paths.len() > WALKED {
                return Ok(ended.or(Some(WALK_MANY)));
            }
        }
        None => {
            found.by = "Moonship";
            return walk(root, query, stop, found);
        }
    }
    paths.sort();
    for path in paths {
        if stop.newer() {
            return Err(STOPPED.into());
        }
        if stop.late() {
            return Ok(Some(LATE));
        }
        let full = root.join(&path);
        if !std::fs::symlink_metadata(&full).is_ok_and(|meta| meta.is_file() && meta.len() <= FILE_BYTES) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&full) else { continue };
        if bytes.iter().take(8192).any(|b| *b == 0) {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        for (i, line) in text.lines().enumerate() {
            if !spots(line, query).is_empty() && !found.add(&path, i + 1, line, query, false) {
                return Ok(Some(MANY));
            }
        }
    }
    Ok(None)
}

/// Git as the search runs it.
fn git_command(folder: &Path) -> Result<Command, String> {
    git(folder)
}

/// Runs a tool that writes names apart by NUL, giving each to `each` until
/// it says to stop: why it listed less than there is.
fn run_nul(mut command: Command, stop: &Stop, mut each: impl FnMut(&str) -> bool) -> Result<Option<&'static str>, String> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| "The project’s files could not be searched here.".to_owned())?;
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("The project’s files could not be searched here.".into());
    };
    let mut reader = BufReader::new(out);
    let mut name = Vec::new();
    let mut ended = None;
    loop {
        name.clear();
        match (&mut reader).take(OUTPUT_LINE).read_until(0, &mut name) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if name.last() == Some(&0) {
            name.pop();
        }
        if stop.over() {
            ended = Some(LATE);
            break;
        }
        if let Ok(path) = std::str::from_utf8(&name)
            && !path.is_empty()
            && !each(path)
        {
            ended = Some(WALK_MANY);
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if stop.newer() {
        return Err(STOPPED.into());
    }
    Ok(ended)
}

/// Reads the files itself, where neither ripgrep nor Git is there: those
/// whose names begin with a dot and `node_modules` left out, and links not
/// followed.
fn walk(root: &Path, query: &Query, stop: &Stop, found: &mut Found) -> Result<Option<&'static str>, String> {
    let mut folders = vec![PathBuf::new()];
    let mut read = 0;
    let quick = (!query.case && query.words.is_ascii()).then(|| query.words.to_ascii_lowercase());
    while let Some(folder) = folders.pop() {
        if stop.newer() {
            return Err(STOPPED.into());
        }
        if stop.late() {
            return Ok(Some(LATE));
        }
        let Ok(entries) = std::fs::read_dir(root.join(&folder)) else { continue };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.file_name()));
        for entry in entries {
            // A big folder is stopped in as well as between folders.
            if stop.newer() {
                return Err(STOPPED.into());
            }
            if stop.late() {
                return Ok(Some(LATE));
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let path = folder.join(name);
            let Some(shown) = path.to_str() else { continue };
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                folders.push(path);
                continue;
            }
            if !kind.is_file() || !wanted(shown, &query.files) || entry.metadata().map_or(true, |meta| meta.len() > FILE_BYTES) {
                continue;
            }
            read += 1;
            if read > WALKED {
                return Ok(Some(WALK_MANY));
            }
            let Ok(bytes) = std::fs::read(entry.path()) else { continue };
            if bytes.iter().take(8192).any(|b| *b == 0) {
                continue;
            }
            let Ok(text) = std::str::from_utf8(&bytes) else { continue };
            // Letters of ASCII whose other case may not be of it: İ, ı, and
            // the sign of a Kelvin.
            if let Some(quick) = &quick
                && !text.to_ascii_lowercase().contains(quick.as_str())
                && !text.contains(['İ', 'ı', '\u{212a}'])
            {
                continue;
            }
            for (i, line) in text.lines().enumerate() {
                if !spots(line, query).is_empty() && !found.add(shown, i + 1, line, query, false) {
                    return Ok(Some(MANY));
                }
            }
        }
    }
    Ok(None)
}

/// Whether a file's path is one the patterns read: one of those named, if
/// any is, and none of those left out.
pub(crate) fn wanted(path: &str, patterns: &[String]) -> bool {
    let (out, within): (Vec<&String>, Vec<&String>) = patterns.iter().partition(|p| p.starts_with('!'));
    (within.is_empty() || within.iter().any(|p| matches(p, path))) && !out.iter().any(|p| matches(&p[1..], path))
}

/// A pattern as ripgrep takes `--glob`: without a slash, a name anywhere;
/// with one, from the project's folder; a folder takes what is in it.
fn matches(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim_start_matches("./").trim_start_matches('/').trim_end_matches('/');
    let anywhere = if pattern.contains('/') { "" } else { "**/" };
    let path: Vec<char> = path.chars().collect();
    [format!("{anywhere}{pattern}"), format!("{anywhere}{pattern}/**")].iter().any(|p| glob(&p.chars().collect::<Vec<_>>(), &path))
}

/// A piece of a pattern of files.
#[derive(Clone, Copy)]
enum Piece {
    /// This character.
    Char(char),
    /// `?`: one character of a name.
    One,
    /// `*`: anything in a name.
    Name,
    /// `**`: anything at all.
    Any,
    /// `**/`: no folder, or any folders.
    Folders,
}

/// `*` for anything in a name, `**` for anything at all, `**/` for any
/// folders, `?` for one character of a name. In time as long as the
/// pattern times the path, however many stars: whether each piece on
/// matches the path from each place on, from the last piece back, never
/// going back and forth.
fn glob(p: &[char], s: &[char]) -> bool {
    let mut pieces = Vec::new();
    let mut at = 0;
    while let Some(&c) = p.get(at) {
        let (piece, long) = match (c, p.get(at + 1), p.get(at + 2)) {
            ('*', Some('*'), Some('/')) => (Piece::Folders, 3),
            ('*', Some('*'), _) => (Piece::Any, 2),
            ('*', ..) => (Piece::Name, 1),
            ('?', ..) => (Piece::One, 1),
            (c, ..) => (Piece::Char(c), 1),
        };
        pieces.push(piece);
        at += long;
    }
    // `after[j]`: whether the pieces after this one match the path from
    // its `j`th character on; at first, after the last, only its end.
    let mut after: Vec<bool> = (0..=s.len()).map(|j| j == s.len()).collect();
    let mut here = vec![false; s.len() + 1];
    for piece in pieces.iter().rev() {
        let mut folder_on = false;
        for j in (0..=s.len()).rev() {
            let c = s.get(j).copied();
            let next = |v: &[bool]| v.get(j + 1).copied().unwrap_or(false);
            let fits = match piece {
                Piece::Char(want) => c == Some(*want) && next(&after),
                Piece::One => c.is_some_and(|c| c != '/') && next(&after),
                Piece::Name => after.get(j).copied().unwrap_or(false) || c.is_some_and(|c| c != '/') && next(&here),
                Piece::Any => after.get(j).copied().unwrap_or(false) || c.is_some() && next(&here),
                Piece::Folders => {
                    // A slash at `j` or later, with the rest matching after it.
                    folder_on |= c == Some('/') && next(&after);
                    after.get(j).copied().unwrap_or(false) || folder_on
                }
            };
            if let Some(cell) = here.get_mut(j) {
                *cell = fits;
            }
        }
        std::mem::swap(&mut after, &mut here);
    }
    after.first().copied().unwrap_or(false)
}

/// Where the words are in a line, as ranges of its bytes.
pub(crate) fn spots(line: &str, query: &Query) -> Vec<(usize, usize)> {
    if let Some(pattern) = &query.pattern {
        let found = pattern.all(line).into_iter().map(|f| (f.start, f.end));
        return found.filter(|&(at, end)| !query.word || alone(line, at, end)).collect();
    }
    let same = |want: char, c: char| if query.case { want == c } else { letters::same(want, c) };
    letters::places(line, &query.words, same, |at, end| !query.word || alone(line, at, end))
}

/// Whether the words at `at..end` stand alone in `line`.
pub(crate) fn alone(line: &str, at: usize, end: usize) -> bool {
    let inside = |c: char| c.is_alphanumeric() || c == '_';
    !line[..at].chars().next_back().is_some_and(inside) && !line[end..].chars().next().is_some_and(inside)
}

/// A line as an answer carries it: its indent left out, and a long one
/// cut around its first match, with its ranges moved to match.
fn cut(line: &str, spots: &[(usize, usize)]) -> (String, Vec<(usize, usize)>) {
    let line = line.trim_end_matches(['\r', '\n']);
    let lead = line.len() - line.trim_start().len();
    let line = &line[lead..];
    let spots: Vec<(usize, usize)> = spots.iter().filter(|(at, _)| *at >= lead).map(|(at, end)| (at - lead, end - lead)).collect();
    if line.chars().count() <= SHOWN {
        return (line.to_owned(), spots);
    }
    let first = spots.first().map_or(0, |spot| spot.0);
    let before = line[..first].char_indices().rev().nth(BEFORE.saturating_sub(1)).map_or(0, |(at, _)| at);
    let from = if first == 0 || line[..first].chars().count() <= BEFORE { 0 } else { before };
    let to = line[from..].char_indices().nth(SHOWN).map_or(line.len(), |(at, _)| from + at);
    let head = if from > 0 { "…" } else { "" };
    let tail = if to < line.len() { "…" } else { "" };
    let shown = format!("{head}{}{tail}", &line[from..to]);
    let moved = spots.iter().filter(|(at, end)| *at >= from && *end <= to).map(|(at, end)| (at - from + head.len(), end - from + head.len())).collect();
    (shown, moved)
}

/// A line found: its number, what it says and where the words are in it.
struct Hit {
    line: usize,
    text: String,
    spots: Vec<(usize, usize)>,
}

#[derive(Default)]
struct Found {
    root: String,
    by: &'static str,
    /// By path: the lines, and how many more the file has past its cap.
    files: BTreeMap<String, (Vec<Hit>, usize)>,
    /// What each file found was, for Replace to tell whether it changed
    /// since (0.31).
    digests: BTreeMap<String, String>,
    lines: usize,
    matches: usize,
    cut: Option<&'static str>,
}

impl Found {
    /// Takes in a line a tool or the walk found: whether to go on.
    fn add(&mut self, path: &str, number: usize, text: &str, query: &Query, marked: bool) -> bool {
        if path.is_empty() || path.starts_with('/') || path.split('/').any(|part| part == "..") || path.chars().any(char::is_control) {
            return true;
        }
        let spots = spots(text, query);
        let file = self.files.entry(path.to_owned()).or_default();
        if file.0.len() >= PER_FILE {
            // Counted, though not shown.
            file.1 += 1;
            self.matches += spots.len().max(1);
            return true;
        }
        // A tool found it: its folding of case may differ, and the line is
        // shown even where none is marked.
        if spots.is_empty() && !marked {
            return true;
        }
        self.matches += spots.len().max(1);
        let (text, spots) = cut(text, &spots);
        file.0.push(Hit { line: number, text, spots });
        self.lines += 1;
        self.lines < LINES
    }

    /// The digest of each file found, as it is now; none for one that
    /// cannot be read whole, which Replace then leaves alone.
    fn weigh(&mut self, root: &Path) {
        let begun = Instant::now();
        for path in self.files.iter().filter(|(_, (hits, _))| !hits.is_empty()).map(|(path, _)| path.clone()).collect::<Vec<_>>() {
            if begun.elapsed() > Duration::from_secs(2) {
                break;
            }
            let full = root.join(&path);
            if std::fs::symlink_metadata(&full).is_ok_and(|meta| meta.is_file() && meta.len() <= FILE_BYTES)
                && let Ok(bytes) = std::fs::read(&full)
            {
                self.digests.insert(path, digest(&bytes));
            }
        }
    }

    fn json(&self) -> String {
        let files: Vec<J> = self
            .files
            .iter()
            .filter(|(_, (hits, _))| !hits.is_empty())
            .map(|(path, (hits, more))| {
                let lines = hits
                    .iter()
                    .map(|hit| {
                        let spots = hit.spots.iter().map(|(at, end)| J::Arr(vec![J::from(*at), J::from(*end)])).collect();
                        J::obj().with("line", hit.line).with("text", hit.text.as_str()).with("spots", J::Arr(spots))
                    })
                    .collect();
                let digest = self.digests.get(path).map_or("", String::as_str);
                J::obj().with("path", path.as_str()).with("more", *more).with("digest", digest).with("lines", J::Arr(lines))
            })
            .collect();
        J::obj()
            .with("version", 1usize)
            .with("root", self.root.as_str())
            .with("by", self.by)
            .with("lines", self.lines)
            .with("matches", self.matches)
            .with("complete", self.cut.is_none())
            .with("why", self.cut.unwrap_or(""))
            .with("files", J::Arr(files))
            .text()
    }
}

/// A file's bytes as Replace knows them: their SHA-256, in hex.
pub(crate) fn digest(bytes: &[u8]) -> String {
    crate::sys::sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// When a search is to stop: at its time, or when a newer one of the same
/// workspace begins.
#[derive(Clone)]
struct Bounds {
    id: String,
    mine: u64,
    until: Instant,
}

/// A search's bounds, kept as the newest of its workspace until it ends.
struct Stop(Bounds);

static NEXT: AtomicU64 = AtomicU64::new(1);
/// The newest search of each workspace.
static NEWEST: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

impl Stop {
    fn begin(id: &str) -> Self {
        let mine = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut newest = NEWEST.lock().unwrap_or_else(PoisonError::into_inner);
        newest.retain(|(of, _)| of != id);
        newest.push((id.to_owned(), mine));
        Stop(Bounds { id: id.to_owned(), mine, until: Instant::now() + Duration::from_secs(SECONDS) })
    }

    fn newer(&self) -> bool {
        self.0.newer()
    }

    fn late(&self) -> bool {
        self.0.late()
    }

    fn over(&self) -> bool {
        self.0.over()
    }
}

impl Bounds {
    fn newer(&self) -> bool {
        NEWEST.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|(of, n)| *of == self.id && *n != self.mine)
    }

    fn late(&self) -> bool {
        Instant::now() >= self.until
    }

    fn over(&self) -> bool {
        self.late() || self.newer()
    }
}

impl Drop for Stop {
    fn drop(&mut self) {
        let mut newest = NEWEST.lock().unwrap_or_else(PoisonError::into_inner);
        newest.retain(|(of, n)| !(*of == self.0.id && *n == self.0.mine));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(words: &str, case: bool, word: bool) -> Query {
        Query { words: words.into(), case, word, files: Vec::new(), pattern: None }
    }

    #[test]
    fn words_are_found_where_they_are_in_any_case_and_alone_where_asked() {
        assert_eq!(spots("let Find = find_all(FIND);", &q("find", false, false)), [(4, 8), (11, 15), (20, 24)]);
        assert_eq!(spots("let Find = find_all(FIND);", &q("find", true, false)), [(11, 15)]);
        assert_eq!(spots("let Find = find_all(FIND);", &q("find", false, true)), [(4, 8), (20, 24)]);
        assert_eq!(spots("İstanbul ışık", &q("ışık", false, false)), [(10, 17)]);
        assert_eq!(spots("aaaa", &q("aa", false, false)), [(0, 2), (2, 4)]);
        assert!(spots("", &q("a", false, false)).is_empty());
        // Letter for letter, as Replace writes over it.
        assert_eq!(spots("kır kir KIR KİR", &q("kır", false, false)), [(0, 4), (9, 12)]);
        assert_eq!(spots("kır kir KIR KİR", &q("kir", false, false)), [(5, 8), (9, 12), (13, 17)]);
        assert_eq!(spots("İ i I ı", &q("i", true, false)), [(3, 4)]);
    }

    /// Whichever of them a computer has: the same lines, and each with its
    /// places marked.
    #[test]
    fn ripgrep_git_and_the_walk_find_the_same_lines_whatever_the_case_of_an_i() {
        let dir = std::env::temp_dir().join(format!("ms-find-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lines = ["İstanbul’da", "istanbul", "ISTANBUL", "Istanbul", "kır çiçeği", "KIR", "kir", "KİR", "fix it. (İ) [i] {i} $i ^i| i\\ i*i+i?", "fixxit (i)", "DİKKAT", "a.b (c)", "aXb (c)", "ünlü İŞ, iş", "this is"];
        std::fs::write(dir.join("a.txt"), lines.join("\n") + "\n").unwrap();
        let begun = Command::new("git").args(["init", "-q"]).current_dir(&dir).status();
        let has_git = begun.is_ok_and(|status| status.success());
        let stop = Stop::begin("tools-test");
        let read = |found: Found| -> Vec<usize> {
            let hits = found.files.into_values().flat_map(|(hits, _)| hits);
            hits.map(|hit| if hit.spots.is_empty() { 0 } else { hit.line }).collect()
        };
        for (words, case, word, want) in [
            ("istanbul", false, false, vec![1, 2, 3, 4]),
            ("İstanbul", false, false, vec![1, 2, 3, 4]),
            ("ISTANBUL", false, false, vec![1, 2, 3, 4]),
            ("istanbul", true, false, vec![2]),
            ("İstanbul", true, false, vec![1]),
            ("kır", false, false, vec![5, 6]),
            ("kir", false, false, vec![6, 7, 8]),
            ("KIR", false, false, vec![5, 6, 7, 8]),
            ("it. (İ) [i] {i} $i ^i| i\\ i*i+i?", false, false, vec![9]),
            ("fix it.", false, true, vec![9]),
            ("dikkat", false, false, vec![11]),
            ("a.b (c)", false, false, vec![12]),
            ("iş", false, false, vec![14]),
            ("is", false, false, vec![1, 2, 3, 4, 15]),
            ("is", false, true, vec![15]),
        ] {
            let query = q(words, case, word);
            let mut by = Vec::new();
            let mut found = Found::default();
            assert_eq!(walk(&dir, &query, &stop, &mut found), Ok(None));
            by.push(("the walk", read(found)));
            if let Some(rg) = crate::agents::program_path("rg") {
                let mut found = Found::default();
                assert_eq!(by_ripgrep(&rg, &dir, &query, &stop, &mut found), Ok(None));
                by.push(("ripgrep", read(found)));
            }
            if has_git {
                let mut found = Found::default();
                assert_eq!(by_git(&dir, &query, &stop, &mut found), Ok(None));
                by.push(("git", read(found)));
            }
            for (tool, lines) in by {
                assert_eq!(lines, want, "{words} by {tool}, case {case}, word {word}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_line_is_cut_around_its_first_match_and_its_ranges_move_with_it() {
        let (text, spots) = cut("    let x = 1;", &[(8, 9)]);
        assert_eq!((text.as_str(), spots), ("let x = 1;", vec![(4, 5)]));
        let line = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
        let (text, spots) = cut(&line, &[(300, 306)]);
        assert!(text.starts_with('…') && text.ends_with('…'));
        assert_eq!(text.chars().count(), SHOWN + 2);
        assert_eq!(&text[spots[0].0..spots[0].1], "needle");
        let wide = format!("{}ğ needle", "ş".repeat(400));
        let at = wide.find("needle").unwrap_or(0);
        let (text, spots) = cut(&wide, &[(at, at + 6)]);
        assert_eq!(&text[spots[0].0..spots[0].1], "needle");
    }

    #[test]
    fn patterns_of_files_take_names_anywhere_folders_and_those_left_out() {
        let p = |text: &str| patterns(text).unwrap_or_default();
        assert!(wanted("src/app/main.rs", &p("*.rs")));
        assert!(!wanted("src/app/main.ts", &p("*.rs")));
        assert!(wanted("src/app/main.ts", &p("src/**")));
        assert!(wanted("src/app/main.ts", &p("src")));
        assert!(wanted("crates/x/src/a.rs", &p("src")));
        assert!(!wanted("tests/a.rs", &p("*.rs, !tests")));
        assert!(wanted("src/a.rs", &p("*.rs, !tests")));
        assert!(!wanted("a/b/c.rs", &p("a/*.rs")));
        assert!(wanted("a/b/c.rs", &p("a/**/*.rs")));
        assert!(wanted("a/c.rs", &p("a/**/*.rs")));
        assert!(wanted("main.rs", &p("ma?n.rs")));
        assert!(patterns("../secret").is_err());
        assert!(patterns(&"*".repeat(20)).is_err());
        assert!(wanted("a/x/y/c.rs", &p("a/**/c.rs")) && !wanted("a/xc.rs", &p("a/**/c.rs")));
        assert!(wanted("a/b.rs", &p("**")) && wanted("b.rs", &p("**/b.rs")) && !wanted("ab.rs", &p("**/b.rs")));
    }

    #[test]
    fn a_pattern_of_many_stars_ends_at_once_on_a_long_name() {
        let begun = Instant::now();
        let long = "a".repeat(4000);
        for pattern in ["*a*a*a*a*a*a*a*b", "**a**a**a**a**a**a**a**b", "**/*a*a*a*a*a*a*a*b"] {
            assert!(!wanted(&long, &[pattern.to_owned()]), "{pattern}");
            assert!(!wanted(&format!("{long}/{long}"), &[pattern.to_owned()]), "{pattern}");
        }
        assert!(wanted(&format!("{long}b"), &["*a*a*a*a*a*a*a*b".to_owned()]));
        assert!(begun.elapsed() < Duration::from_secs(2), "{:?}", begun.elapsed());
    }

    #[test]
    fn the_lines_of_ripgrep_and_git_are_read_and_odd_ones_passed() {
        assert_eq!(parse_ripgrep(b"./src/a.rs\x0012:let x = 1;"), Some(("src/a.rs".into(), 12, "let x = 1;".into())));
        assert_eq!(parse_ripgrep(b"src/a.rs\x0012:a:b"), Some(("src/a.rs".into(), 12, "a:b".into())));
        assert_eq!(parse_ripgrep(b"no nul here"), None);
        assert_eq!(parse_git(b"src/a.rs\x007\x00x = 1"), Some(("src/a.rs".into(), 7, "x = 1".into())));
        assert_eq!(parse_git(b"src/a.rs\x00x\x00y"), None);
    }

    #[test]
    fn a_query_takes_its_options_and_refuses_what_it_does_not_know() {
        assert_eq!(query(&["needle", "--case", "--files", "*.rs, !target"]), Ok(Query { words: "needle".into(), case: true, word: false, files: vec!["*.rs".into(), "!target".into()], pattern: None }));
        assert!(query(&[]).is_err());
        assert!(query(&["  "]).is_err());
        // Since 0.31 a regular expression is read, and one that is not is
        // said so.
        assert!(query(&["a+", "--regex"]).is_ok_and(|q| q.pattern.is_some()));
        assert_eq!(query(&["(a", "--regex"]).err().as_deref(), Some(super::super::pattern::INVALID));
        assert!(query(&["a", "--files"]).is_err());
    }

    #[test]
    fn the_walk_finds_lines_and_keeps_to_its_bounds() {
        let dir = std::env::temp_dir().join(format!("ms-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in [("a.rs", "one needle\nnone\n    Needle two\n"), ("sub/b.txt", "needle"), (".hidden/c.rs", "needle"), ("node_modules/d.js", "needle")] {
            let file = dir.join(path);
            let _ = std::fs::create_dir_all(file.parent().unwrap_or(&dir));
            let _ = std::fs::write(file, text);
        }
        let _ = std::fs::write(dir.join("bin.dat"), b"needle\0\0");
        let stop = Stop::begin("walk-test");
        let mut found = Found::default();
        let cut = walk(&dir, &q("needle", false, false), &stop, &mut found);
        assert_eq!(cut, Ok(None));
        let paths: Vec<&String> = found.files.keys().collect();
        assert_eq!(paths, ["a.rs", "sub/b.txt"]);
        assert_eq!(found.files["a.rs"].0.iter().map(|hit| (hit.line, hit.text.as_str())).collect::<Vec<_>>(), [(1, "one needle"), (3, "Needle two")]);
        let mut only = Found::default();
        let mut rs = q("needle", true, false);
        rs.files = vec!["*.rs".into()];
        let _ = walk(&dir, &rs, &stop, &mut only);
        assert_eq!(only.files.keys().collect::<Vec<_>>(), ["a.rs"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
