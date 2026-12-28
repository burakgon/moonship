//! The scripts that stand in a command itself: what `python3 - <<'PY'` reads,
//! what `node -e "…"` runs, what `bash -lc '…'` goes through. Which programs
//! run such a script, which of their options says where it stands, and which
//! programs only run another, as `sudo` and `timeout`.
//!
//! These rules and their cases are those of T3 Code's `embeddedScripts.ts` and
//! `commandArguments.ts`, under the MIT License: see LICENSE-T3CODE.

use super::command::{Command, Mapped, Word};

/// The shell's own language, whose scripts can have others in them.
pub const SHELL: &str = "shell";

/// How deep scripts in scripts are looked for.
pub const DEEPEST: usize = 3;

pub struct Script {
    pub language: &'static str,
    pub words: Mapped,
}

/// How the name of a file in a language ends.
pub fn ending(language: &str) -> &str {
    match language {
        SHELL | "fish" => "sh",
        "python" => "py",
        "javascript" => "js",
        "typescript" => "ts",
        "ruby" => "rb",
        "perl" => "pl",
        // Its comments begin with two dashes, too.
        "applescript" => "sql",
        "markdown" => "md",
        language => language,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Reads {
    /// A script on its input where it is given no file.
    Alone,
    Always,
    Never,
}

/// A program that runs a script in its line.
struct Interpreter {
    language: &'static str,
    /// The options a script stands behind; those one may stand behind.
    script: &'static [&'static str],
    maybe: &'static [&'static str],
    /// The letters that may stand before such an option's in one word, `-uc`,
    /// and those of them that take up to so many digits.
    letters: &'static str,
    digits: &'static [(char, usize)],
    /// The options with a word of their own behind them, and those with a file
    /// that is the script.
    valued: &'static [&'static str],
    file: &'static [&'static str],
    /// A file called `-` is its input.
    dash: bool,
    reads: Reads,
    /// The words from this one on are scripts.
    from: Option<usize>,
    /// Several scripts may stand in one line.
    several: bool,
    /// The word a script stands behind.
    behind: Option<&'static str>,
}

const NONE: Interpreter = Interpreter { language: "", script: &[], maybe: &[], letters: "", digits: &[], valued: &[], file: &[], dash: false, reads: Reads::Alone, from: None, several: false, behind: None };

const SQL: Interpreter = Interpreter { language: "sql", valued: &["-d", "-h", "-u", "-U", "--dbname", "--host", "--user", "--username", "-separator", "-newline", "-nullvalue", "-init"], reads: Reads::Always, several: true, ..NONE };

#[rustfmt::skip]
const PYTHON: Interpreter = Interpreter { language: "python", script: &["-c"], letters: "bBdEiIOPqRsStuvx", valued: &["-W", "-X", "--check-hash-based-pycs"], file: &["-m"], ..NONE };
#[rustfmt::skip]
const NODE: Interpreter = Interpreter {
    language: "javascript", script: &["-e", "--eval", "-pe"], maybe: &["-p", "--print"],
    valued: &["-r", "--require", "--import", "--loader", "-C", "--conditions", "--input-type", "--env-file", "--env-file-if-exists", "--experimental-loader", "--title", "--inspect-port", "--dns-result-order", "--heapsnapshot-signal", "--icu-data-dir", "--test-name-pattern", "--test-reporter", "--trace-event-file-pattern", "--v8-pool-size", "--disable-warning", "--unhandled-rejections", "--redirect-warnings"],
    ..NONE
};
#[rustfmt::skip]
const BUN: Interpreter = Interpreter {
    language: "typescript", script: &["-e", "--eval", "-p", "--print"], reads: Reads::Never,
    valued: &["-r", "--preload", "--require", "--import", "-c", "--config", "--cwd", "--env-file", "--conditions", "--port", "--install", "--shell", "--title", "--fetch-preconnect", "--max-http-header-size", "--dns-result-order", "--unhandled-rejections", "--console-depth", "--user-agent", "--elide-lines", "--cpu-prof-name", "--cpu-prof-dir", "--cpu-prof-interval", "--heap-prof-name", "--heap-prof-dir", "--cron-title", "--cron-period", "-d", "--define", "-l", "--loader", "--tsconfig-override", "--main-fields", "--extension-order", "--drop", "--feature", "--jsx-factory", "--jsx-fragment", "--jsx-import-source", "--jsx-runtime"],
    ..NONE
};
#[rustfmt::skip]
const DENO: Interpreter = Interpreter { language: "typescript", valued: &["-c", "--config", "--import-map", "--ext"], reads: Reads::Never, behind: Some("eval"), ..NONE };
#[rustfmt::skip]
const RUBY: Interpreter = Interpreter {
    language: "ruby", script: &["-e"], letters: "acdlnpsSUvwy", digits: &[('0', 3), ('W', 1)], several: true,
    valued: &["-r", "-I", "-C", "-E", "--encoding", "--external-encoding", "--internal-encoding", "--enable", "--disable"],
    ..NONE
};
#[rustfmt::skip]
const PERL: Interpreter = Interpreter { language: "perl", script: &["-e", "-E"], letters: "acdfgnpsStTuUwWX", digits: &[('0', 3), ('l', 4)], valued: &["-I"], several: true, ..NONE };
#[rustfmt::skip]
const OSASCRIPT: Interpreter = Interpreter { language: "applescript", script: &["-e"], valued: &["-l", "-s"], several: true, ..NONE };
#[rustfmt::skip]
const PSQL: Interpreter = Interpreter { script: &["-c", "--command"], letters: "aAbeEHlnqsStwWxXz01", file: &["-f", "--file"], dash: true, ..SQL };
#[rustfmt::skip]
const MYSQL: Interpreter = Interpreter { script: &["-e", "--execute"], letters: "AbBcCEfGHinNoqrstUvVwWX", ..SQL };
#[rustfmt::skip]
const SQLITE: Interpreter = Interpreter { script: &["-cmd"], from: Some(1), ..SQL };
#[rustfmt::skip]
const DUCKDB: Interpreter = Interpreter { script: &["-c", "-cmd", "-s"], file: &["-f"], from: Some(1), ..SQL };

fn interpreter(name: &str) -> Option<&'static Interpreter> {
    Some(match name {
        "node" => &NODE,
        "bun" => &BUN,
        "deno" => &DENO,
        "ruby" => &RUBY,
        "perl" => &PERL,
        "osascript" => &OSASCRIPT,
        "psql" => &PSQL,
        "mysql" | "mariadb" => &MYSQL,
        "sqlite3" => &SQLITE,
        "duckdb" => &DUCKDB,
        "py" | "pypy" | "pypy3" => &PYTHON,
        _ => {
            let version = name.strip_prefix("python")?;
            (version.is_empty() || version.split('.').count() <= 2 && version.split('.').all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))).then_some(&PYTHON)?
        }
    })
}

/// The language of a file, by its name.
fn written_in(path: &str) -> Option<&'static str> {
    let name = path.rsplit('/').next()?;
    let ending = name.rsplit_once('.').map_or(name, |(_, ending)| ending).to_ascii_lowercase();
    Some(match ending.as_str() {
        "ts" | "tsx" | "mts" | "cts" => "typescript",
        "jsx" | "mjs" | "cjs" => "javascript",
        "pyi" => "python",
        "zsh" => SHELL,
        "rs" => "rs",
        "go" => "go",
        "swift" => "swift",
        "kt" | "kts" => "kt",
        "java" => "java",
        "c" | "h" => "c",
        "cc" | "cpp" | "hpp" => "cpp",
        "cs" => "cs",
        "php" => "php",
        "scss" => "css",
        "dockerfile" => "dockerfile",
        "makefile" | "mk" => "makefile",
        "plist" => "xml",
        "env" => "env",
        ending => return called(ending),
    })
}

/// The language that the word lines end with names: `<<'SQL'`.
fn called(word: &str) -> Option<&'static str> {
    Some(match word.to_ascii_lowercase().as_str() {
        "py" | "python" => "python",
        "js" | "javascript" => "javascript",
        "ts" | "typescript" => "typescript",
        "sql" => "sql",
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "sh" | "bash" | "shell" => SHELL,
        "rb" | "ruby" => "ruby",
        "html" => "html",
        "css" => "css",
        "md" | "markdown" => "markdown",
        "xml" => "xml",
        _ => return None,
    })
}

fn said(words: &[Word], at: usize) -> Option<&str> {
    words.get(at).map(|word| word.said.text.as_str())
}

fn name_of(word: &str) -> String {
    let name = word.rsplit('/').next().unwrap_or_default().to_lowercase();
    name.strip_suffix(".exe").map_or(name.clone(), str::to_owned)
}

fn is_shell(name: &str) -> bool {
    matches!(name, "sh" | "bash" | "zsh" | "dash" | "ash" | "ksh" | "fish")
}

/// Whether `word` is a dash and letters of `letters` alone, one at least.
fn all_of(word: &str, letters: &str) -> bool {
    word.strip_prefix('-').is_some_and(|word| !word.is_empty() && word.chars().all(|c| letters.contains(c)))
}

/// Letters of `flags`, then one of `last` with nothing behind it (`Some(false)`)
/// or with more (`Some(true)`).
fn ends_with(word: &str, flags: &str, last: &str) -> Option<bool> {
    let word = word.strip_prefix('-')?;
    let rest = word.trim_start_matches(|c| flags.contains(c));
    let c = rest.chars().next().filter(|c| last.contains(*c))?;
    Some(rest.len() > c.len_utf8())
}

fn number(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|c| c.is_ascii_digit())
}

/// How many words an option of `env` or `sudo` takes with itself; none where
/// what runs cannot be told.
fn option_of(program: &str, word: &str, next: bool) -> Option<usize> {
    let env = program == "env";
    let (valued, long): (&str, &[&str]) = if env { ("aCu", &["--argv0", "--chdir", "--unset"]) } else { ("CDghpRrTtu", &["--close-from", "--chdir", "--group", "--host", "--prompt", "--chroot", "--role", "--command-timeout", "--type", "--user"]) };
    let (flags, words): (&str, &[&str]) = if env { ("0iv", &["-", "--null", "--ignore-environment", "--debug"]) } else { ("ABbEHikNnPSs", &["--askpass", "--bell", "--background", "--set-home", "--login", "--reset-timestamp", "--no-update", "--non-interactive", "--preserve-groups", "--stdin", "--shell", "--preserve-env"]) };
    if words.contains(&word) || word.starts_with("--") && word.contains('=') && !word.starts_with("--split-string") {
        return Some(1);
    }
    if word.starts_with("--") {
        return (long.contains(&word) && next).then_some(2);
    }
    let letters = &word[1..];
    for (k, c) in letters.char_indices() {
        if valued.contains(c) {
            return if k + c.len_utf8() < letters.len() { Some(1) } else { next.then_some(2) };
        }
        if !flags.contains(c) {
            return None;
        }
    }
    (!letters.is_empty()).then_some(1)
}

/// Where the program stands that `words[at]` only runs: `timeout 30 make`.
fn run_by(name: &str, words: &[Word], at: usize) -> Option<usize> {
    let word = |k: usize| said(words, k);
    let mut k = at + 1;
    // Past the options one by one, by how many words each takes.
    let mut past = |takes: &dyn Fn(&str) -> Option<usize>| -> Option<usize> {
        loop {
            match word(k)? {
                "--" => return word(k + 1).map(|_| k + 1),
                option if option.starts_with('-') => k += takes(option)?,
                _ => return Some(k),
            }
        }
    };
    let one = |is: bool| is.then_some(1);
    match name {
        "bundle" => (word(at + 1) == Some("exec") && word(at + 2).is_some()).then_some(at + 2),
        "nohup" | "builtin" => past(&|_| None),
        "command" => past(&|option| one(all_of(option, "p"))),
        "exec" => past(&|option| match ends_with(option, "cl", "a") {
            Some(more) => Some(if more { 1 } else { 2 }),
            None => one(all_of(option, "cl")),
        }),
        "nice" => past(&|option| match option {
            "-n" | "--adjustment" => Some(2),
            _ => one(number(option.trim_start_matches("--adjustment=").trim_start_matches("-n").trim_start_matches(['-', '+']))),
        }),
        "time" | "gtime" => past(&|option| match option {
            "--format" | "--output" => Some(2),
            _ => one(all_of(option, "ahlpqv") || matches!(option, "--append" | "--portability" | "--quiet" | "--verbose") || option.starts_with("--format=") || option.starts_with("--output=")).or_else(|| ends_with(option, "ahlpqv", "fo").map(|more| if more { 1 } else { 2 })),
        }),
        "stdbuf" => past(&|option| match option {
            "-i" | "-o" | "-e" | "--input" | "--output" | "--error" => Some(2),
            _ => one(ends_with(option, "", "ioe").is_some() || ["--input=", "--output=", "--error="].iter().any(|long| option.starts_with(long))),
        }),
        "setsid" => past(&|option| one(all_of(option, "cfw") || matches!(option, "--ctty" | "--fork" | "--wait"))),
        "caffeinate" => past(&|option| one(all_of(option, "dimsu")).or_else(|| ends_with(option, "dimsu", "tw").map(|more| if more { 1 } else { 2 }))),
        "ionice" => past(&|option| match option {
            "-c" | "-n" | "-tc" | "-tn" | "--class" | "--classdata" => Some(2),
            _ => one(matches!(option, "-t" | "--ignore") || option.starts_with("--class") || ends_with(option, "t", "cn").is_some()),
        }),
        "arch" => past(&|option| match option {
            "-arch" | "-d" | "-e" => Some(2),
            _ => one(matches!(option, "-arm64" | "-arm64e" | "-i386" | "-x86_64" | "-c")),
        }),
        // A Mac has no `timeout`: `perl -e 'alarm shift; exec @ARGV' 30 make`.
        "perl" => {
            let plain: String = word(at + 2).filter(|_| word(at + 1) == Some("-e"))?.split(|c: char| c.is_whitespace() || "();".contains(c)).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
            let to = at + if plain == "alarm shift exec @ARGV" { 4 } else if plain.strip_prefix("alarm ")?.strip_suffix(" exec @ARGV").is_some_and(number) { 3 } else { return None };
            word(to).map(|_| to)
        }
        "timeout" | "gtimeout" => {
            let to = past(&|option| match option {
                "--kill-after" | "--signal" => Some(2),
                _ => one(all_of(option, "fpv") || matches!(option, "--foreground" | "--preserve-status" | "--verbose") || option.starts_with("--kill-after=") || option.starts_with("--signal=")).or_else(|| ends_with(option, "fpv", "ks").map(|more| if more { 1 } else { 2 })),
            })?;
            let long = word(to)?;
            let long = long.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(long);
            (long.split('.').count() <= 2 && long.bytes().all(|c| c.is_ascii_digit() || c == b'.') && long.bytes().any(|c| c.is_ascii_digit()) && word(to + 1).is_some()).then_some(to + 1)
        }
        // `script -q log make`, as a Mac has it.
        "script" => {
            let options = (at + 1..words.len()).take_while(|k| word(*k).is_some_and(|word| all_of(word, "adefkpqr"))).count();
            let to = at + options + 2;
            (options > 0 && word(at + options + 1).is_some_and(|file| !file.starts_with('-')) && word(to).is_some_and(|word| !word.starts_with('-'))).then_some(to)
        }
        _ => None,
    }
}

/// Which of a command's words names what runs: behind what is set for it, and
/// behind programs that only run another.
pub fn program(words: &[Word]) -> usize {
    let mut at = 0;
    while let Some(word) = said(words, at) {
        let name = name_of(word);
        if matches!(name.as_str(), "env" | "sudo") {
            at += 1;
            let mut options = true;
            while let Some(word) = said(words, at) {
                let sets = word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && !name.as_bytes()[0].is_ascii_digit() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
                if sets {
                    at += 1;
                } else if options && word == "--" {
                    options = false;
                    at += 1;
                } else if options && word.starts_with('-') {
                    let Some(takes) = option_of(&name, word, at + 1 < words.len()) else { return words.len() };
                    at += takes;
                } else {
                    break;
                }
            }
        } else if let Some(to) = run_by(&name, words, at) {
            at = to;
        } else {
            break;
        }
    }
    at
}

/// Where in the words of a shell its script stands, from which of that word's
/// bytes on, and whether it reads one.
fn shell_runs(shell: &str, words: &[Word], start: usize) -> (Option<(usize, usize)>, bool) {
    let (mut inline, mut reads) = (false, false);
    let script = |at: usize, from: usize| (Some((at, from)), false);
    let operand = |at: usize, inline: bool, reads: bool| if inline { script(at, 0) } else { (None, reads || matches!(said(words, at), None | Some("-"))) };
    let mut at = start;
    while let Some(option) = said(words, at) {
        if matches!(option, "--" | "-") {
            return operand(at + 1, inline, reads);
        }
        if !option.starts_with(['-', '+']) {
            return operand(at, inline, reads);
        }
        if shell == "fish" {
            if option == "--command" {
                return script(at + 1, 0);
            }
            if option.starts_with("--command=") {
                return script(at, "--command=".len());
            }
            match (ends_with(option, "hilnNPv", "c"), ends_with(option, "hilnNPv", "CdDopf")) {
                (Some(true), _) => return script(at, option.find('c').unwrap_or(0) + 1),
                (Some(false), _) => return script(at + 1, 0),
                (_, Some(false)) => at += 1,
                _ if matches!(option, "--init-command" | "--debug" | "--debug-stack-frames" | "--debug-output" | "--profile" | "--profile-startup" | "--features") => at += 1,
                _ => {}
            }
        } else if option.starts_with("--") {
            if option == "--command" {
                return script(at + if said(words, at + 1) == Some("--") { 2 } else { 1 }, 0);
            }
            if (inline || reads) && matches!(shell, "bash" | "sh" | "dash") {
                return (None, false);
            }
            if matches!(option, "--rcfile" | "--init-file") || shell == "zsh" && option == "--emulate" {
                at += 1;
            }
        } else {
            // These two may have an option's name right behind an `o`, whose
            // letters say nothing.
            let attaches = matches!(shell, "zsh" | "ksh");
            let flags = if attaches { option.split('o').next().unwrap_or_default() } else { option };
            if flags[1..].bytes().all(|c| c.is_ascii_alphabetic()) {
                inline |= flags.contains('c') && (shell == "zsh" || flags.starts_with('-'));
                if flags.contains('s') {
                    reads = flags.starts_with('-');
                }
                at += if attaches { usize::from(option.strip_prefix(flags) == Some("o")) } else { flags.bytes().filter(|c| matches!(c, b'o' | b'O')).count() };
                if shell == "zsh" && flags.contains('b') {
                    return operand(at + 1, inline, reads);
                }
            }
        }
        at += 1;
    }
    operand(words.len(), inline, reads)
}

/// How long a dash is with the letters behind it that take nothing.
fn bundled(of: &Interpreter, flag: &str) -> usize {
    let mut at = 1;
    while let Some(c) = flag[at..].chars().next() {
        if of.letters.contains(c) {
            at += c.len_utf8();
        } else if let Some((_, most)) = of.digits.iter().find(|(letter, _)| *letter == c) {
            at += 1 + flag[at + 1..].bytes().take(*most).take_while(|c| (b'0'..=b'7').contains(c)).count();
        } else {
            break;
        }
    }
    at
}

/// The scripts in an interpreter's words, each with the byte its word has it
/// from, and whether it reads one from its input.
fn runs<'a>(of: &Interpreter, words: &'a [Word]) -> (Vec<(&'a Word, usize)>, bool) {
    let (mut scripts, mut plain): (Vec<(&Word, usize)>, Vec<&Word>) = (vec![], vec![]);
    let (mut over, mut from_file, mut from_input) = (false, false, false);
    let mut at = 0;
    while let Some(word) = words.get(at) {
        let flag = word.said.text.as_str();
        at += 1;
        if !over && flag == "--" {
            over = true;
            continue;
        }
        if over || !flag.starts_with('-') || flag == "-" {
            plain.push(word);
            if of.reads != Reads::Always && of.behind.is_none() {
                break;
            }
            continue;
        }
        // The option itself, and what stands right behind it in the word.
        let (mut name, mut value) = match flag.split_once('=').filter(|_| flag.starts_with("--")) {
            Some((name, value)) => (name.to_owned(), Some(value)),
            None => (flag.to_owned(), None),
        };
        if !of.letters.is_empty() && !flag.starts_with("--") {
            let past = bundled(of, flag);
            if let Some(c) = flag[past..].chars().next() {
                name = format!("-{c}");
                value = Some(&flag[past + c.len_utf8()..]).filter(|value| !value.is_empty());
            }
        }
        let name = name.as_str();
        if of.file.contains(&name) {
            let file = value.or(said(words, at));
            let Some(file) = file.filter(|_| of.several) else { return (scripts, false) };
            from_input |= of.dash && file == "-";
            from_file = true;
            at += usize::from(value.is_none());
        } else if of.script.contains(&name) || of.maybe.contains(&name) {
            let next = words.get(at);
            if of.maybe.contains(&name) && value.is_none() && next.is_none_or(|next| next.said.text.starts_with('-')) {
                continue;
            }
            match (value, next) {
                (Some(value), _) => scripts.push((word, flag.len() - value.len())),
                (None, Some(next)) => scripts.push((next, 0)),
                (None, None) => return (scripts, false),
            }
            if !of.several {
                return (scripts, false);
            }
            at += usize::from(value.is_none());
        } else if value.is_none() && of.valued.contains(&name) {
            at += 1;
        }
    }
    if let Some(behind) = of.behind {
        let runs = plain.first().is_some_and(|word| word.said.text == behind);
        return (plain.into_iter().skip(1).take(usize::from(runs)).map(|word| (word, 0)).collect(), false);
    }
    if let Some(from) = of.from {
        scripts.extend(plain.iter().skip(from).map(|word| (*word, 0)));
    }
    let reads = match of.reads {
        Reads::Never => false,
        _ if from_input => true,
        // Those take the name of what they open, and no script's.
        Reads::Always => scripts.is_empty() && !from_file,
        Reads::Alone => scripts.is_empty() && plain.first().is_none_or(|word| word.said.text == "-"),
    };
    (scripts, reads)
}

/// Whether the last `-l` of an `osascript` asks for JavaScript.
fn in_javascript(words: &[Word]) -> bool {
    let (mut language, mut at) = ("", 0);
    while let Some(word) = said(words, at) {
        match word {
            "-l" => {
                language = said(words, at + 1).unwrap_or(language);
                at += 1;
            }
            "-e" | "-s" => at += 1,
            "-" | "--" => break,
            _ if word.starts_with("-l") => language = &word[2..],
            _ if !word.starts_with('-') => break,
            _ => {}
        }
        at += 1;
    }
    language == "JavaScript"
}

/// The scripts that stand in one command of `text`, and where in that.
pub fn scripts(command: &Command, text: &str) -> Vec<Script> {
    let at = program(&command.words);
    let Some(word) = said(&command.words, at) else { return vec![] };
    let (name, words) = (name_of(word), &command.words[at + 1..]);
    let mut found = vec![];
    let mut push = |language: &'static str, words: Mapped| {
        if !words.text.trim().is_empty() {
            found.push(Script { language, words });
        }
    };
    // What it reads, if that is a script.
    let mut reads = None;
    if is_shell(&name) {
        let language = if name == "fish" { "fish" } else { SHELL };
        let (script, input) = shell_runs(&name, &command.words, at + 1);
        if let Some((word, from)) = script.and_then(|(at, from)| Some((command.words.get(at)?, from))).filter(|(word, _)| !word.unsure) {
            push(language, word.said.clone().after(from));
        }
        reads = input.then_some(language);
    } else if let Some(of) = interpreter(&name) {
        let language = if name == "osascript" && in_javascript(words) { "javascript" } else { of.language };
        let (scripts, input) = runs(of, words);
        for (word, from) in scripts.into_iter().filter(|(word, _)| !word.unsure) {
            push(language, word.said.clone().after(from));
        }
        reads = input.then_some(language);
    }
    if let (Some(language), Some(given)) = (reads, command.given.as_ref().filter(|word| !word.unsure)) {
        push(language, given.said.clone());
    }
    // `cat > app.ts <<EOF` writes a file, as `tee app.ts` does.
    let file = match name.as_str() {
        "cat" => command.into.as_deref(),
        "tee" => words.iter().map(|word| word.said.text.as_str()).find(|word| !word.starts_with('-')),
        _ => None,
    };
    for fed in &command.fed {
        let language = if fed.read { reads.or_else(|| written_in(file?)) } else { None };
        if let Some(language) = language.or_else(|| called(&fed.until)) {
            push(language, Mapped::of(text, fed.lines.clone()));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::command::scripts_in;
    use super::*;

    const PACKAGES: &str = "from pathlib import Path
import json

# print every package.json name and version
for p in sorted(Path('.').glob('**/package.json')):
    data = json.loads(p.read_text())
    print(f\"{data['name']:16} {data.get('version', '?')}\")
";

    fn found(command: &str) -> Vec<(&'static str, String, String)> {
        scripts_in(command)
    }

    #[test]
    fn a_script_in_a_script_is_found_as_it_is_written() {
        let inner = "console.log('interrupt fixture tool started'); setTimeout(() => {}, 30000)";
        let command = format!(r#"/bin/bash -lc "node -e \"{inner}\"""#);
        assert_eq!(found(&command), [(SHELL, format!(r#"node -e "{inner}""#), format!(r#"node -e \"{inner}\""#)), ("javascript", inner.to_owned(), inner.to_owned())]);
        let command = format!("python3 - <<'PY'\n{PACKAGES}PY");
        assert_eq!(found(&command), [("python", PACKAGES.to_owned(), PACKAGES.to_owned())]);
    }

    #[test]
    fn a_script_is_found_behind_its_programs_own_option() {
        for (command, language, script) in [
            ("bash -euo pipefail -c 'echo hi'", SHELL, "echo hi"),
            ("python3 -c 'print(1)'", "python", "print(1)"),
            (r#"node --eval "process.exit(0)""#, "javascript", "process.exit(0)"),
            (r#"sqlite3 app.db "select * from users""#, "sql", "select * from users"),
            ("env FOO=1 sudo -u bob python3 -c 'print(1)'", "python", "print(1)"),
            ("timeout 30 python3 -c 'print(1)'", "python", "print(1)"),
            ("arch -arch x86_64 node -e 'console.log(1)'", "javascript", "console.log(1)"),
            ("arch -d DEBUG -e FOO=1 -arm64 ruby -e 'puts 1'", "ruby", "puts 1"),
            ("bun --cwd dir -e 'console.log(1)'", "typescript", "console.log(1)"),
            ("bun -d FOO:3 -l .js:jsx -e 'console.log(FOO)'", "typescript", "console.log(FOO)"),
            ("zsh +bc 'echo hi'", SHELL, "echo hi"),
            ("FOO=$(python3 -c 'print(1)')", "python", "print(1)"),
            ("export FOO=$(node -e 'console.log(1)')", "javascript", "console.log(1)"),
            ("ARR=($(python3 -c 'print(1)'))", "python", "print(1)"),
            ("a[$(python3 -c 'print(1)')]=2", "python", "print(1)"),
            ("(( x = $(python3 -c 'print(1)') ))", "python", "print(1)"),
            ("for (( i = $(python3 -c 'print(0)'); i < 1; i++ )); do :; done", "python", "print(0)"),
            // Others that stand in the lines of agents.
            ("cd web && nice -n 5 deno eval 'console.log(1)' | head -3", "typescript", "console.log(1)"),
            ("perl -e 'alarm shift; exec @ARGV' 30 python3 -uc 'print(1)'", "python", "print(1)"),
            ("perl -0777ne 'print $1' notes.txt", "perl", "print $1"),
            ("psql -Atc 'select 1' orbit", "sql", "select 1"),
            ("osascript -l JavaScript -e 'Application(\"Notes\")'", "javascript", "Application(\"Notes\")"),
            ("if test -f a; then ruby -e 'puts 1'; fi", "ruby", "puts 1"),
            ("python3 <<< 'print(1)'", "python", "print(1)"),
        ] {
            assert_eq!(found(command), [(language, script.to_owned(), script.to_owned())], "{command}");
        }
    }

    #[test]
    fn lines_given_to_a_command_are_in_the_language_of_what_reads_or_keeps_them() {
        for (command, language) in [
            ("cat > src/app.ts <<'EOF'\nconst a = 1;\nEOF", "typescript"),
            ("kubectl apply -f - <<'YAML'\nkind: Pod\nYAML", "yaml"),
            ("tee -a notes.md <<EOF\n# Notes\nEOF", "markdown"),
            ("bash <<-'EOF'\n\techo hi\n\tEOF\necho done", SHELL),
        ] {
            assert_eq!(found(command).iter().map(|(language, ..)| *language).collect::<Vec<_>>(), [language], "{command}");
        }
        // A line may end as on Windows.
        let command = "cat <<'EOF' > x.ts\r\nconst a = 1;\r\nEOF\r\npython3 -c 'print(1)'\r\necho done";
        assert_eq!(found(command), [("typescript", "const a = 1;\n".to_owned(), "const a = 1;\r\n".to_owned()), ("python", "print(1)".to_owned(), "print(1)".to_owned())]);
    }

    #[test]
    fn what_is_no_script_is_not_taken_for_one() {
        for command in [
            "python3 build.py <<EOF\ndata\nEOF",
            r#"rg -n "foo" src && git status"#,
            "bun run dev -p 3000",
            "zsh -b -c 'echo hi'",
            "echo $(( $(python3 -c 'print(1)' | ) ))",
            // Nothing is guessed of a line that does not read.
            "python3 -c 'print(1)' && ; echo",
            "echo 'python3 -c",
            "",
        ] {
            assert_eq!(found(command), [], "{command}");
        }
    }
}
