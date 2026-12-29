//! What ran in a turn: its tests and checks and how each ended, how many
//! other commands, the recordings it made and what a person allowed in it,
//! as the member `ran` of the turn's item (docs/chat.md).
//!
//! The program that keeps the conversation makes it from the turn's own
//! steps, never from what the agent says it did (ADR-0058). It never says
//! that something passed where that is not known, and never that no tests
//! ran where something ran that nobody saw: it says less then.

mod ends;
mod line;
mod names;
mod sieve;
#[cfg(test)]
mod tests;
mod whose;
mod wording;

use super::js::J;
use super::several::Place as Repository;
use ends::{Began, Own, Said, Tool};
pub use line::{Hooked, Kind, Left, into_folder, one_pipe, page_of};
use line::{End, Part, Sight, Told, Why};
use std::collections::{BTreeMap, BTreeSet};
pub use whose::real;

/// The most of each a turn tells of.
const RUNS: usize = 12;
const CLIPS: usize = 4;
const ANSWERS: usize = 5;

/// How long after a command began Codex tells of it, at the most (ms): 0.15
/// seconds, or as it ends where that is sooner (0.180.0), and more on a busy
/// computer.
const TOLD_LATE: f64 = 1000.0;

/// What a driver sets on an item for this program alone, and what is never
/// told to a client: that its agent cut a step's output in the middle or at
/// the end; when the step ended (ms), where it is told later than that; the
/// folder it began in, or a turn did, where the agent tells it, and of a
/// sub-agent the one it was sent to, `?…` where that is not known; and that
/// a tool ran nothing, where its name alone does not say so.
pub const PART: &str = "part";
pub const ENDED: &str = "ended";
pub const HERE: &str = "here";
pub const TAME: &str = "tame";

/// A look at the files of the chat's folder after a turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// When the newest of them was changed (ms).
    pub latest: f64,
    /// None was left out of it, as too large or as one of too many.
    pub whole: bool,
}

/// A step of a turn as it is kept, with what is known of it besides.
#[derive(Debug, Clone, Default)]
pub struct Step {
    pub item: J,
    pub part: bool,
    /// When it began (ms), as this program saw it, and when it ended.
    pub began: Option<f64>,
    pub ended: Option<f64>,
    pub here: Option<String>,
    pub tame: bool,
    /// How far the order of all items had come as it ended.
    pub until: Option<f64>,
}

/// How a program's commands follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shell {
    /// Each begins in the chat's folder.
    Anew,
    /// Each begins where the one before it went, if that ended well.
    Stays,
    /// Each begins where its agent says.
    Told,
    /// Each begins where its agent says; one of which it says nothing, in the
    /// chat's folder or where the one before it went, nobody knows which.
    Unsaid,
}

fn shell(agent: &str) -> Shell {
    match agent {
        // It may be set to go back after each of them.
        "claude" if std::env::var("CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR").is_ok_and(|on| matches!(on.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")) => Shell::Anew,
        "claude" => Shell::Stays,
        "pi" => Shell::Anew,
        "droid" => Shell::Unsaid,
        _ => Shell::Told,
    }
}

/// What is known of a turn that ended.
pub struct Facts<'a> {
    /// The agent's program, whose ways differ.
    pub agent: &'a str,
    /// How it ended: its `end`.
    pub end: &'a str,
    /// How many files changed in it, where its folder was looked at before
    /// and after it.
    pub files: Option<u64>,
    pub look: Option<Look>,
    /// When the turn ended (ms).
    pub ended: Option<f64>,
    /// Its steps in the order they began, and the cards answered in it.
    pub steps: Vec<Step>,
    pub asks: Vec<J>,
    /// Steps of the turns after it, where something of it went on into them
    /// and up to where that ended.
    pub later: Vec<Step>,
    pub folder: &'a str,
    /// The repositories of the project, as the disk names them, where it has
    /// several.
    pub repositories: &'a dyn Fn() -> &'a [Repository],
    /// Recordings there are, by the step that made each.
    pub clips: Vec<J>,
    /// The project's own commands that test or check, word for word.
    pub own: &'a [(String, String, Kind)],
    /// Whether the project has tests, or this conversation ran some.
    pub tests: &'a dyn Fn() -> bool,
    /// Whether hooks may have run some that no step tells of: the agent's own,
    /// or the repository's as Git did these, each in its folder.
    pub hooked: &'a dyn Fn(&[Hooked]) -> bool,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    Passed,
    Failed,
    Running,
    Unfinished,
    Unknown,
    Empty,
    Refused,
}

impl How {
    fn word(self) -> &'static str {
        match self {
            How::Passed => "passed",
            How::Failed => "failed",
            How::Running => "running",
            How::Unfinished => "unfinished",
            How::Unknown => "unknown",
            How::Empty => "none",
            How::Refused => "refused",
        }
    }
}

/// Where something stands in a turn: by when its step began, and its place
/// in that step's line.
type Place = (f64, usize);

/// One run of a test or a check.
#[derive(Debug, Clone)]
struct Run {
    step: String,
    at: Place,
    kind: Kind,
    what: String,
    /// The same without the `cd` that says where it ran, and what it is
    /// called with.
    alone: String,
    words: Vec<String>,
    how: How,
    said: Said,
    /// The tests it named as failed that none has named as passed since,
    /// whether it named each that failed, and the packages it was of; and the
    /// step that named the last of them as passed.
    fails: BTreeSet<String>,
    named: bool,
    among: BTreeSet<String>,
    healed: Option<String>,
    exit: Option<i64>,
    ms: Option<f64>,
    began: Option<f64>,
    ended: Option<f64>,
    until: Option<f64>,
    why: Option<Why>,
    within: Option<String>,
    /// When its line began (ms).
    from: Option<f64>,
    /// It went on in the background.
    behind: bool,
    /// It may have been of files outside the chat's folder.
    abroad: bool,
    scope: Scope,
    stale: bool,
    then: Option<String>,
    /// Another run after it was as wide, so that this one counts no more.
    covered: bool,
    /// Which run of this same command it is, where one before it did not
    /// pass.
    times: usize,
}

/// A command that writes files, and when it did; `away` where these are none
/// of the chat's folder. One that is not `sure` is a program nobody knows,
/// which may have written some.
struct Write {
    at: Place,
    name: String,
    ended: Option<f64>,
    away: bool,
    sure: bool,
}

/// What a run was of, so that two can be compared: the command, its folder,
/// what of the project's it was held to, and what it left out.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Scope {
    name: Vec<String>,
    /// Its program and that one's own word for what it does: `cargo test`.
    short: String,
    tool: Tool,
    here: String,
    /// All of the project, whatever the folder: `--workspace`, `./...`.
    wide: bool,
    /// What makes it another run than one without: `--release`, `CI=1`.
    other: BTreeSet<String>,
    /// What it was held to, by the option that names it.
    picks: BTreeMap<String, BTreeSet<String>>,
    /// What it left out, with the option that names it.
    without: BTreeSet<String>,
    /// How much of the code its tests reach is measured beside them, and may be
    /// what fails: `--cov`.
    measured: bool,
}

/// Options that change what is printed, how fast it goes or where it builds,
/// and no more; and those of them that take a word along.
const PRINTS: [&str; 70] = [
    "-v", "-vv", "-vvv", "-q", "-qq", "-s", "-ra", "-rA", "-rs", "--verbose", "--quiet", "--silent", "--nocapture", "--no-capture", "--show-output", "--no-color", "--no-header", "--no-summary", "--info", "--stacktrace", "--no-progress", "--ci", "--run", "--watch=false", "--watchAll=false", "--no-watch",
    "--no-fail-fast", "--fail-fast", "-x", "--exitfirst", "--bail", "--locked", "--offline", "--frozen", "--runInBand", "--pretty", "--no-daemon", "--parallel", "--continue", "--timings", "-quiet", "-json", "--json", "--coverage=false", "--", "run",
    "--no-cov", "--no-coverage", "-count=1", "-u", "--update", "--updateSnapshot", "--update-snapshots", "--forceExit", "--detectOpenHandles", "--passWithNoTests", "--nologo", "--no-restore", "--no-parallel", "--rerun-tasks", "--rerun", "--no-build-cache", "-ntp",
    "--no-transfer-progress", "-B", "--batch-mode", "--failfast", "--keepdb", "--noinput", "--no-input",
];
const PRINTS_WITH: [&str; 26] = [
    "--color", "--colour", "--reporter", "--format", "--message-format", "--tb", "--console", "--test-threads", "-j", "--jobs", "--maxfail", "--max-workers", "--workers", "--durations", "--numprocesses", "--dist", "--junitxml", "--timeout", "--testTimeout", "-timeout", "-parallel",
    "-derivedDataPath", "-resultBundlePath", "--logger", "--verbosity", "--target-dir",
];
/// Options that hold a run to a part of what it would run without them.
const PICKS_WITH: [&str; 17] = ["-p", "--package", "-k", "-m", "-t", "--testNamePattern", "--testPathPattern", "--testPathPatterns", "--grep", "-g", "--filter", "--tests", "-run", "--project", "--selectProjects", "-only-testing", "--shard"];
const PICKS: [&str; 8] = ["--exact", "--lf", "--last-failed", "--stepwise", "--sw", "-short", "--onlyChanged", "--changed"];
/// What cargo builds and tests of a package, each named by an option of its
/// own: together they are what it was held to.
const TARGETS: &str = "targets";
/// Options that measure how much of the code the tests reach.
const MEASURES: [&str; 3] = ["--cov", "--cov-branch", "--coverage"];
const MEASURES_WITH: [&str; 2] = ["--cov-report", "--cov-fail-under"];
/// Options that run what was built before: what fails to compile is not told.
const BUILT: [&str; 2] = ["--no-build", "--skip-build"];
/// Options that leave out of a run what their word names.
const WITHOUT: [&str; 5] = ["--exclude", "--skip", "--deselect", "--ignore", "-skip-testing"];
/// What cargo takes along only where it is asked for: by an option alone, or
/// by one that names it. The tests are such a thing to all but `cargo test`.
const BESIDE: [&str; 3] = ["--examples", "--benches", "--tests"];
const BESIDE_WITH: [&str; 3] = ["--example", "--bench", "--test"];
/// Options with a word of their own that make it another run.
const OTHER_WITH: [&str; 16] = ["--features", "-F", "--target", "--profile", "--manifest-path", "--config", "-c", "-scheme", "-destination", "-workspace", "-project", "-configuration", "-sdk", "-testPlan", "--package-path", "--rootdir"];
/// What each does on its way that another is there for: cargo compiles what
/// it tests.
const ON_THE_WAY: [(&str, &[&str]); 5] = [
    ("cargo test", &["cargo check", "cargo build", "cargo nextest"]),
    ("cargo nextest", &["cargo check", "cargo build"]),
    ("cargo build", &["cargo check"]),
    ("cargo clippy", &["cargo check"]),
    ("swift test", &["swift build"]),
];

impl Scope {
    fn new(part: &Part, kind: Kind, tool: Tool) -> Scope {
        let tool = if tool == Tool::GradleTask { Tool::Gradle } else { tool };
        let mut words = part.words.iter().map(String::as_str).collect::<Vec<_>>();
        let first = words.first().map(|w| w.rsplit('/').next().unwrap_or(w)).unwrap_or_default();
        // Of these the second word says what they do.
        let two = matches!(first, "cargo" | "go" | "swift" | "bun" | "deno" | "dotnet" | "npm" | "pnpm" | "yarn" | "make" | "gmake" | "just" | "playwright" | "cypress" | "mix" | "vite" | "next" | "biome" | "ruff" | "golangci-lint" | "node" | "python" | "python3" | "rake" | "composer" | "uv" | "poetry" | "pipenv" | "pdm" | "rye");
        let scripts = matches!(first, "npm" | "pnpm" | "yarn" | "bun") && tool == Tool::Any;
        let named = scripts || matches!(first, "composer" | "uv" | "poetry" | "pipenv" | "pdm" | "rye");
        let mut name = vec![first.to_owned(), format!("{tool:?}"), kind.word().to_owned()];
        words.drain(..usize::from(!words.is_empty()));
        words.retain(|w| !(named && matches!(*w, "run" | "run-script")));
        if two && let Some(at) = words.iter().position(|w| !w.starts_with(['-', '+'])) {
            let word = match (first, words.remove(at)) {
                ("cargo", "t") | ("npm" | "pnpm", "t" | "tst") => "test",
                ("cargo", "b") => "build",
                ("cargo", "c") => "check",
                (_, word) => word.trim_start_matches("./"),
            };
            name.push(word.to_owned());
        }
        // Only of tests, and of what cargo compiles, is it known that such
        // an option holds them to a part.
        let narrows = kind == Kind::Tests || tool.compiles();
        let beside = first == "cargo" && tool.compiles();
        // What a script of the project's does with a word is its own affair.
        let script = tool == Tool::Any && !named && !matches!(first, "make" | "gmake" | "just" | "rake" | "cargo");
        let short = format!("{} {}", name[0], name[name.len() - 1]);
        let mut scope = Scope { name, short, tool, here: part.here.clone(), wide: false, other: part.set.iter().map(|set| format!("${set}")).collect(), picks: BTreeMap::new(), without: BTreeSet::new(), measured: false };
        let mut n = 0;
        while let Some(word) = words.get(n) {
            n += 1;
            let (flag, value) = word.split_once('=').map_or((*word, None), |(flag, value)| (flag, Some(value)));
            let (flag, value) = match flag.split_once(':') {
                Some((flag, value)) if flag.starts_with('-') => (flag, Some(value)),
                _ => (flag, value),
            };
            let mut with = || {
                value.map(str::to_owned).unwrap_or_else(|| {
                    n += 1;
                    words.get(n - 1).map_or_else(String::new, |w| (*w).to_owned())
                })
            };
            let jobs = word.strip_prefix("-j").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if PRINTS.contains(word) || jobs || *word == "clean" && matches!(tool, Tool::Maven | Tool::Gradle) {
            } else if PRINTS_WITH.contains(&flag) || tool == Tool::Pytest && matches!(flag, "-n" | "-p") {
                with();
            } else if MEASURES.contains(&flag) || MEASURES_WITH.contains(&flag) {
                scope.measured = true;
                if MEASURES_WITH.contains(&flag) {
                    with();
                }
            } else if BUILT.contains(word) {
                scope.without.insert((*word).to_owned());
            } else if matches!(first, "cargo") && matches!(*word, "--workspace" | "--all") || first == "go" && *word == "./..." || scripts && matches!(*word, "-r" | "--recursive") {
                scope.wide = true;
            } else if beside && BESIDE.contains(word) && (kind != Kind::Tests || *word != "--tests") {
                scope.other.insert((*word).to_owned());
            } else if beside && BESIDE_WITH.contains(&flag) && (kind != Kind::Tests || flag != "--test") {
                let value = with();
                scope.other.insert(format!("{flag} {value}"));
            } else if narrows && !named && WITHOUT.contains(&flag) {
                let value = with();
                scope.without.insert(format!("{flag} {}", place(&value)));
            } else if beside && matches!(*word, "--lib" | "--bins" | "--doc" | "--tests") {
                scope.picks.entry(TARGETS.to_owned()).or_default().insert((*word).to_owned());
            } else if beside && matches!(flag, "--bin" | "--test") {
                let value = with();
                scope.picks.entry(TARGETS.to_owned()).or_default().insert(format!("{flag} {value}"));
            } else if narrows && PICKS.contains(word) {
                scope.picks.entry(flag.to_owned()).or_default();
            } else if narrows && !named && PICKS_WITH.contains(&flag) {
                let value = with();
                let flag = if flag == "--package" { "-p" } else { flag };
                scope.picks.entry(flag.to_owned()).or_default().insert(place(&value));
            } else if OTHER_WITH.contains(&flag) || scripts && matches!(flag, "--filter" | "-w" | "--workspace" | "-C" | "--dir" | "--cwd" | "--prefix") {
                let value = with();
                scope.other.insert(format!("{flag} {value}"));
            } else if script || word.starts_with(['-', '+']) {
                scope.other.insert((*word).to_owned());
            } else if line::assigns(word) {
                // `make test SLOW=1`, as `SLOW=1 make test` sets it.
                scope.other.insert(format!("${word}"));
            } else if first == "go" {
                // The tests of that folder, and with `/...` of all in it.
                let own = place(word);
                let own = if word.ends_with("...") { own } else { format!("{}/.", if own == "." { "" } else { &own }) };
                scope.picks.entry(String::new()).or_default().insert(own);
            } else if *word != "." {
                scope.picks.entry(String::new()).or_default().insert(place(word));
            }
        }
        if first == "go" && !scope.wide && !scope.picks.contains_key("") {
            scope.picks.insert(String::new(), BTreeSet::from(["/.".to_owned()]));
        }
        scope
    }

    /// Whether this one ran at least all that `other` did.
    fn covers(&self, other: &Scope) -> bool {
        let same = self.name == other.name;
        let does = || ON_THE_WAY.iter().any(|(all, on)| *all == self.short && on.contains(&other.short.as_str()));
        // Whichever tests it is held to by their names, it compiles all.
        let compiles = !same && matches!(other.tool, Tool::Cargo | Tool::SwiftBuild);
        let holds = |by: &String| !(compiles && matches!(by.as_str(), "" | "--exact" | "--filter"));
        (same || does())
            && self.here == other.here
            && self.other == other.other
            && (self.wide || !other.wide)
            && (self.measured || !other.measured)
            && self.without.iter().all(|one| other.without.iter().any(|all| takes_in("", all, one)))
            && self.picks.iter().filter(|(by, _)| holds(by)).all(|(by, own)| other.picks.get(by).is_some_and(|its| its.iter().all(|one| own.iter().any(|all| takes_in(by, all, one)))))
    }

    /// Whether it surely ran none of the tests that `other` ran, so that the
    /// numbers of both can be added up.
    fn apart(&self, other: &Scope) -> bool {
        // Tests written for one of these may run with the others beside it.
        let whose = |scope: &Scope| match scope.tool {
            Tool::CargoTest | Tool::Nextest => "Rust",
            Tool::Pytest | Tool::Unittest => "Python",
            Tool::Jest | Tool::Vitest | Tool::Mocha | Tool::Bun | Tool::Deno | Tool::Node => "JavaScript",
            Tool::Playwright => "Playwright",
            Tool::Phpunit | Tool::Pest => "PHP",
            Tool::Rspec | Tool::Minitest => "Ruby",
            Tool::Swift | Tool::Xcode => "Swift",
            Tool::Gradle | Tool::Maven => "Java",
            Tool::Go => "Go",
            Tool::Mix => "Elixir",
            Tool::Dotnet => ".NET",
            // Whatever the project has it run.
            _ => "",
        };
        let (own, its) = (whose(self), whose(other));
        if own != its && !own.is_empty() && !its.is_empty() {
            return true;
        }
        let known = |here: &str| !here.contains(['?', '$', '*']);
        if own != its || self.wide || other.wide || !known(&self.here) || !known(&other.here) {
            return false;
        }
        if self.here != other.here {
            // Two folders of which neither is in the other.
            let packages = |scope: &Scope| !own.is_empty() || matches!(scope.name[0].as_str(), "npm" | "pnpm" | "yarn" | "bun");
            return !takes_in("", &self.here, &other.here) && !takes_in("", &other.here, &self.here) && packages(self) && packages(other);
        }
        if own.is_empty() {
            return false;
        }
        // Files and folders that are named as they stand; some take a word for
        // a piece of any path.
        let files: fn(&String) -> bool = match self.tool {
            Tool::Jest | Tool::Vitest | Tool::Bun | Tool::Playwright => |word: &String| word.contains('/') && word.rsplit('/').next().is_some_and(|name| name.contains('.')),
            Tool::Pytest | Tool::Unittest | Tool::Go | Tool::Rspec | Tool::Minitest | Tool::Phpunit | Tool::Pest | Tool::Mix | Tool::Deno | Tool::Node | Tool::Mocha => |_: &String| true,
            _ => |_: &String| false,
        };
        ["-p", TARGETS, ""].iter().any(|by| {
            let Some((own, its)) = self.picks.get(*by).zip(other.picks.get(*by)) else { return false };
            let plain = |word: &String| !word.is_empty() && !word.contains(['*', '?', '$', '{']) && (!by.is_empty() || files(word));
            // `tests.test_a` is a part of `tests`, and a line of a file may be
            // that of a group in which another line stands: `a_spec.rb:12`.
            let file = |word: &str| word.split([':', '[']).next().unwrap_or_default().to_owned();
            let line = |word: &str| word.rsplit([':', '[']).next().is_some_and(|line| line.starts_with(|c: char| c.is_ascii_digit()));
            let holds = |all: &String, one: &String| takes_in(by, all, one) || self.tool == Tool::Unittest && one.starts_with(all.as_str()) || line(all) && file(all) == file(one);
            own.iter().chain(its).all(plain) && own.iter().all(|one| its.iter().all(|other| !holds(one, other) && !holds(other, one)))
        })
    }
}

/// Whether what a run was held to by an option, `all`, takes `one` in: itself,
/// a file of that folder, a test of that file or in that line of it.
fn takes_in(by: &str, all: &str, one: &str) -> bool {
    all == one || one.strip_prefix(all).is_some_and(|rest| rest.starts_with(['/', ':', '['])) || by == TARGETS && (all == "--bins" && one.starts_with("--bin ") || all == "--tests" && one != "--doc")
}

/// A path as two of them are compared: without `./` before it, nor `/` or
/// `/...` after.
fn place(word: &str) -> String {
    word.trim_start_matches("./").trim_end_matches("...").trim_end_matches('/').to_owned()
}

/// What a step's command printed, without what its agent says before it of
/// how it ended.
fn printed(item: &J) -> &str {
    let out = item.str("out").unwrap_or_default();
    match out.strip_prefix("Exit code ").and_then(|rest| rest.split_once('\n')) {
        Some((code, rest)) if code.trim().parse::<i64>().is_ok() => rest,
        _ => out,
    }
}

/// Whether an agent says that a command of its took too long, or was ended
/// from outside.
fn ended_early(text: &str) -> bool {
    let lines: Vec<&str> = text.trim().lines().collect();
    let near = lines.iter().take(3).chain(lines.iter().rev().take(3));
    near.into_iter().any(|line| line.to_ascii_lowercase().contains("command timed out after") || line.contains("killed by timeout") || line.contains("exceeding timeout") || line.contains("exceeded the timeout"))
        || lines.last().is_some_and(|last| matches!(*last, "Command aborted" | "Command terminated without an exit code"))
}

/// How a step's whole line ended; none while it runs, or where it never
/// did.
fn end(item: &J, turn: &str) -> End {
    let exit = item.num("exit").map(|n| n as i64);
    match (item.str("state"), exit) {
        // Ended from outside, by a signal or at its time limit.
        (_, Some(124 | 130 | 137 | 143)) | (Some("stopped"), _) => End::Cut,
        (Some("failed"), _) if ended_early(printed(item)) => End::Cut,
        // Its agent says both.
        (Some("failed"), Some(0)) => End::Hidden(Why::Untold),
        (_, Some(n)) => End::With(n),
        // Closed with a turn that did not come to its end.
        (Some("failed"), None) if turn != "done" => End::Cut,
        _ => End::Hidden(Why::Untold),
    }
}

/// Whether what an edit changed is of the chat's folder: it is named without
/// that folder then. None for what changed nothing.
pub fn changes(item: &J) -> Option<bool> {
    let changed = item.str("verb") == Some("edit") && !matches!(item.str("state"), Some("failed" | "refused"));
    let what = item.str("what").filter(|_| changed)?;
    Some(what.split(", ").any(|path| !path.starts_with(['/', '~'])))
}

/// Tools of Claude Code's own that run nothing.
const TAME_TOOLS: [&str; 24] = [
    "TodoWrite", "TaskCreate", "TaskGet", "TaskList", "TaskUpdate", "TaskOutput", "TaskStop", "BashOutput", "KillShell", "AskUserQuestion", "EnterPlanMode", "ExitPlanMode", "ToolSearch", "LSP", "ListMcpResourcesTool", "ReadMcpResourceTool", "SendUserFile", "PushNotification", "ScheduleWakeup",
    "CronCreate", "CronDelete", "CronList", WORKTREES[0], WORKTREES[1],
];
/// Those of them that take it to another folder.
const WORKTREES: [&str; 2] = ["EnterWorktree", "ExitWorktree"];

/// Whether a tool surely ran no tests: one of another program's by the words
/// of its name, one of the agent's own where it is known. Any other may have
/// run anything.
fn runs_nothing(step: &Step, agent: &str) -> bool {
    const LOOKS: [&str; 24] = ["browser", "screenshot", "snapshot", "read", "list", "search", "get", "query", "find", "navigate", "click", "fetch", "view", "show", "describe", "resolve", "answer", "inbox", "result", "history", "capabilities", "changes", "agents", "actions"];
    const RUNS: [&str; 20] = ["run", "runs", "test", "tests", "exec", "execute", "build", "check", "start", "launch", "shell", "bash", "command", "commands", "script", "terminal", "eval", "task", "agent", "job"];
    let item = &step.item;
    let what = item.str("what").unwrap_or_default();
    // A picture it made, or sub-agents it waited for, which count as such.
    let known = matches!(item.str("title"), Some("Making a picture" | "Made a picture" | "Waiting for sub-agents" | "Waited for sub-agents"));
    if step.tame || known || item.str("state") == Some("refused") {
        return true;
    }
    if let Some((_, named)) = what.rsplit_once(" · ") {
        let words: Vec<&str> = named.split(|c: char| !c.is_ascii_alphanumeric()).collect();
        return words.iter().any(|word| LOOKS.contains(word)) && !words.iter().any(|word| RUNS.contains(word));
    }
    // A skill is words to go by, unless a sub-agent was sent with them.
    agent == "claude" && (TAME_TOOLS.contains(&what) || what == "Skill" && item.str("out").is_some_and(|out| out.starts_with("Launching skill")))
}

/// Where a command begins that names the folder `to`, of whoever works in
/// `at`.
pub fn within(at: &str, to: &str) -> String {
    if to.is_empty() { at.to_owned() } else { line::into_folder(at, to) }
}

/// Where the sub-agent works whose step is `id`: where it was sent, else
/// where whoever sent it does.
fn sent(steps: &[Step], id: &str, folder: &str) -> String {
    let mut next = Some(id);
    for _ in steps {
        let Some(step) = steps.iter().find(|step| step.item.str("id") == next) else { break };
        if let Some(here) = &step.here {
            return within(folder, here);
        }
        next = step.item.str("in");
        if next.is_none() {
            break;
        }
    }
    folder.to_owned()
}

/// Codex's way to wait, shown as a command.
fn waits(item: &J) -> bool {
    matches!(item.str("title"), Some("Waited" | "Waiting"))
}

/// What a run came to by its end and its own last lines; else, where nobody
/// says that any of its tests ran, how far it came.
fn judge(part: &Part, lines: &[String]) -> Result<(How, Said, Option<i64>, Option<Why>), Began> {
    let nothing = Said::default();
    if !matches!(part.end, End::With(0) | End::Cut) {
        // Its exit status says so, too, where a program was not found.
        match ends::began(part, lines, matches!(part.end, End::With(126 | 127))) {
            Began::Yes => {}
            began => return Err(began),
        }
    }
    // A file of tests that is given to python itself may have run none.
    let unsaid = matches!(part.check, Some((_, Tool::Any))) && line::holds_tests(&part.words);
    Ok(match &part.end {
        End::With(0) => {
            let said = ends::said(part, lines, true);
            match (said.how, part.check) {
                (Some(Own::Empty), _) => (How::Empty, nothing, Some(0), None),
                // It calls that well, too.
                (Some(Own::Unseen), _) => (How::Unknown, nothing, None, None),
                // What runs them may call it well all the same.
                (Some(Own::Failed), Some((_, Tool::Any | Tool::Gradle | Tool::GradleTask | Tool::Maven))) => (How::Failed, said, None, None),
                (Some(Own::Passed), _) => (How::Passed, said, Some(0), None),
                (None, _) if unsaid => return Err(Began::Yes),
                _ => (How::Passed, nothing, Some(0), None),
            }
        }
        end @ (End::With(_) | End::Failed) => {
            let exit = if let End::With(n) = end { Some(*n) } else { None };
            let said = ends::said(part, lines, false);
            // pytest and unittest end so where no test was found, nextest
            // with 4.
            let none = matches!((part.check, exit), (Some((_, Tool::Pytest | Tool::Unittest)), Some(5)) | (Some((_, Tool::Nextest)), Some(4)));
            match said.how {
                _ if none => (How::Empty, nothing, exit, None),
                Some(Own::Empty) => (How::Empty, nothing, exit, None),
                Some(Own::Failed) => (How::Failed, said, exit, None),
                _ => (How::Failed, nothing, exit, None),
            }
        }
        End::Cut => (How::Unfinished, nothing, None, None),
        End::Hidden(why) => {
            let said = ends::said(part, lines, false);
            match said.how {
                Some(Own::Passed) => (How::Passed, said, None, None),
                Some(Own::Failed) => (How::Failed, said, None, None),
                Some(Own::Empty) => (How::Empty, nothing, None, None),
                None if unsaid => return Err(Began::Yes),
                Some(Own::Unseen) | None => (How::Unknown, nothing, None, Some(why.clone())),
            }
        }
    })
}

/// What a call of Moonship's own `action_run` that waited tells: the
/// command that ran, how it ended and its last lines.
fn action(item: &J, own: &[(String, String, Kind)]) -> Option<(String, Kind, End, String)> {
    let told = J::parse(item.str("out")?)?;
    let name = told.str("name")?;
    let known = own.iter().find(|(own, _, _)| own == name);
    let (command, kind) = match known {
        Some((_, command, kind)) => (command.clone(), *kind),
        None => return None,
    };
    let end = match told.num("exit") {
        _ if told.flag("stopped") => End::Cut,
        Some(n) => End::With(n as i64),
        None => return None,
    };
    Some((command, kind, end, told.str("output").unwrap_or_default().to_owned()))
}

/// All that ran in a turn, as it is read from its steps.
#[derive(Default)]
struct Seen {
    runs: Vec<Run>,
    writes: Vec<Write>,
    /// When each edit began, and whether it was of the chat's folder.
    edits: Vec<(f64, bool)>,
    /// Commands, those that were no test or check, and how many of these
    /// failed.
    commands: usize,
    others: usize,
    failed: usize,
    /// Something ran of which nobody knows whether it tests.
    unsure: bool,
    /// A sub-agent worked out of sight.
    unseen: bool,
    hooks: Vec<Hooked>,
}

/// What ran in these steps. `stands` is the folder their agent's shell stood
/// in as they began, and then the one it stands in afterwards.
fn look(facts: &Facts, steps: &[Step], stands: &mut String) -> Seen {
    let mut seen = Seen::default();
    let commands: Vec<(String, Kind)> = facts.own.iter().map(|(_, command, kind)| (command.clone(), *kind)).collect();
    let shell = shell(facts.agent);
    for step in steps {
        let item = &step.item;
        let (Some(id), Some(at)) = (item.str("id"), item.num("at")) else { continue };
        let state = item.str("state").unwrap_or_default();
        let what = item.str("what").unwrap_or_default();
        match item.str("verb") {
            Some("edit") => seen.edits.extend(changes(item).map(|inside| (at, inside))),
            Some("agent") => {
                // Antigravity tells of its sub-agents' pictures alone.
                let told = facts.agent != "antigravity" && steps.iter().any(|step| step.item.str("in") == Some(id));
                seen.unseen |= !told && state != "refused";
                // One at work yet may run them.
                seen.unsure |= state == "doing";
            }
            Some("tool") => {
                let named = what.rsplit(" · ").next().unwrap_or_default();
                let waited = named.ends_with("action_run").then(|| action(item, facts.own)).flatten();
                // It goes on in another copy of the project, whose place it
                // tells in words alone.
                if shell == Shell::Stays && WORKTREES.contains(&what) && item.str("in").is_none() && state != "refused" {
                    *stands = format!("?{id}");
                }
                if let Some((command, kind, end, output)) = waited {
                    let mut part = line::apart(&command, &end, &mut facts.folder.to_owned(), facts.folder, &commands).filter(|parts| parts.len() == 1).and_then(|mut parts| parts.pop()).filter(|part| part.check.is_some()).unwrap_or_else(|| line::own(&command, kind, end, facts.folder, facts.folder));
                    // Its last rows alone are told.
                    part.sight = part.sight.min(Sight::End);
                    let _ = seen.run(step, (at, 0), &part, &ends::plain(&output), item.num("ms"), false);
                } else {
                    seen.unsure |= !runs_nothing(step, facts.agent);
                }
            }
            // What the person ran is theirs: it is no part of this, but may
            // well have been a test.
            Some("run") if item.str("by") == Some("you") => {
                let parts = line::apart(what, &End::Hidden(Why::Untold), &mut facts.folder.to_owned(), facts.folder, &commands);
                seen.unsure |= may_test(parts.as_deref());
                seen.hooks.extend(parts.into_iter().flatten().filter_map(|part| part.hooks));
            }
            Some("run") if !waits(item) => {
                let own = item.str("in").is_none();
                let (stays, unsaid) = (shell == Shell::Stays && own, shell == Shell::Unsaid && own);
                let mut here = match &step.here {
                    Some(told) if told.is_empty() && unsaid && stands.starts_with('?') => format!("?{id}"),
                    Some(told) if told.is_empty() => facts.folder.to_owned(),
                    Some(told) => line::into_folder(facts.folder, told),
                    None if stays => stands.clone(),
                    // Not the same as any other.
                    None if matches!(shell, Shell::Told | Shell::Unsaid) => format!("?{id}"),
                    None => item.str("in").map_or_else(|| facts.folder.to_owned(), |agent| sent(steps, agent, facts.folder)),
                };
                let mut end = end(item, facts.end);
                let mut line = what.to_owned();
                // One step of Cline's may be several commands, whose exit
                // status is the first that is not 0.
                if facts.agent == "cline" && what.contains('\n') {
                    if end == End::With(0) {
                        line.insert_str(0, "set -e\n");
                    } else {
                        end = End::Hidden(Why::Joined);
                    }
                }
                let began = here.clone();
                // One of which its agent says no word is one nobody knows.
                let parts = if line.trim().is_empty() { None } else { line::apart_by(&line, Told { text: printed(item), ms: item.num("ms") }, &end, &mut here, facts.folder, &commands) };
                if parts.is_none() && state != "refused" {
                    let poured = line::poured(&line, &began, facts.folder);
                    seen.writes.extend(poured.into_iter().map(|(name, away)| Write { at: (at, 0), name, ended: step.ended, away, sure: true }));
                }
                if stays && state != "refused" {
                    *stands = stood(item, began, here, parts.is_some());
                } else if unsaid && (here != began || parts.is_none() && goes(what)) {
                    *stands = "?".to_owned();
                }
                seen.line(step, at, parts);
            }
            _ => {}
        }
    }
    seen
}

/// Whether a line made of these may have run tests: one that nobody can take
/// apart may, and so may a command nobody knows.
fn may_test(parts: Option<&[Part]>) -> bool {
    parts.is_none_or(|parts| parts.iter().any(|part| part.unknown || part.check.is_some_and(|(kind, _)| kind == Kind::Tests)))
}

/// Whether the command of a hook may run tests, begun in the chat's `folder`.
pub fn hook_may_test(command: &str, folder: &str) -> bool {
    may_test(line::apart(command, &End::With(0), &mut folder.to_owned(), folder, &[]).as_deref())
}

/// Where Claude Code's shell stands after a command that began in `began`
/// and, as its line says, ended in `ended`: a command that did not end well
/// leaves it where it was, and one that went out of what Claude may work in
/// is taken back.
fn stood(item: &J, began: String, ended: String, read: bool) -> String {
    const RESET: &str = "Shell cwd was reset to ";
    let out = item.str("out").unwrap_or_default();
    let last = out.lines().rev().take(3).find_map(|line| line.trim().strip_prefix(RESET));
    let well = item.str("state") == Some("done") && item.num("exit").is_none_or(|n| n == 0.0);
    match last {
        Some(folder) => folder.trim().trim_end_matches('/').to_owned(),
        None if !well => began,
        // What cannot be taken apart may have gone anywhere.
        None if !read && item.str("what").is_some_and(goes) => format!("?{}", item.str("id").unwrap_or_default()),
        None => ended,
    }
}

/// Whether a line that cannot be taken apart may go to another folder.
fn goes(what: &str) -> bool {
    what.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| matches!(word, "cd" | "pushd" | "popd"))
}

impl Seen {
    /// Takes in a step whose line is made of `parts`.
    fn line(&mut self, step: &Step, at: f64, parts: Option<Vec<Part>>) {
        let (item, ended) = (&step.item, step.ended);
        let state = item.str("state").unwrap_or_default();
        let bad = state == "failed" || item.num("exit").is_some_and(|n| n != 0.0);
        self.heal(item);
        let Some(mut parts) = parts else {
            if state != "refused" {
                self.commands += 1;
                self.others += 1;
                self.failed += usize::from(bad);
                self.unsure = true;
            }
            return;
        };
        if parts.iter().all(|part| part.idle && part.writes.is_none()) {
            return;
        }
        let refused = state == "refused";
        let text = printed(item);
        let cut = if step.part {
            Sight::Some
        } else if item.num("cut").is_some_and(|cut| cut > 0.0) {
            Sight::End
        } else {
            Sight::Whole
        };
        // Its time is a run's own where nothing else took any of it.
        let takes = |part: &&Part| !part.follows && (!part.idle || matches!(part.words.first().map(String::as_str), Some("sleep" | "moonship")));
        let ms = item.num("ms").filter(|_| parts.iter().filter(takes).count() == 1);
        // Its agent says that the line did not end well, but not how, and
        // no other command of it can be meant.
        let doubt = state == "failed" && item.num("exit").is_none_or(|n| n == 0.0) && parts.iter().filter(|part| !part.idle && !part.follows).count() == 1;
        // Without what the line says itself, as the title of what comes next;
        // each stood before the line of this number.
        let own: Vec<String> = parts.iter().flat_map(|part| line::prints(&part.words)).filter(|line| !line.is_empty()).collect();
        let (mut lines, mut titles) = (Vec::new(), BTreeMap::new());
        if parts.iter().any(|part| part.check.is_some() || part.open) {
            for line in ends::plain(text) {
                if own.contains(&line) {
                    titles.insert(line, lines.len());
                } else {
                    lines.push(line);
                }
            }
        }
        let tests = parts.iter().any(|part| part.check.is_some_and(|(kind, _)| kind == Kind::Tests));
        let mut any = false;
        let mut broken: Vec<usize> = Vec::new();
        for (n, part) in parts.iter_mut().enumerate() {
            part.sight = part.sight.min(cut);
            // After one that failed, what `&&` holds to it never ran.
            if part.held.iter().any(|chain| broken.contains(chain)) {
                continue;
            }
            if part.check.is_some() || part.open {
                let place = |title: &Option<String>| title.as_ref().and_then(|title| titles.get(title)).copied();
                let (from, to) = (place(&part.between.0).unwrap_or(0), place(&part.between.1).unwrap_or(lines.len()));
                let lines = &lines[from..to.max(from)];
                // What it printed tells of tests, and no other here ran any.
                if part.open && !tests && ends::tested(part, lines) {
                    (part.check, part.unknown) = (Some((Kind::Tests, Tool::Any)), false);
                }
                let how = self.run(step, (at, n), part, lines, ms, doubt);
                any |= how.is_ok();
                if matches!(how, Ok(How::Failed) | Err(Began::No | Began::Partly)) {
                    broken.extend(part.breaks);
                }
            }
            if !refused {
                // What its hooks printed may have been taken away.
                self.unsure |= part.unknown || part.hooks.is_some() && step.part && text.is_empty();
                self.hooks.extend(part.hooks.clone());
                let nobody_knows = part.unknown && !part.follows;
                let name = part.writes.clone().or_else(|| nobody_knows.then(|| line::cut(&part.text, 40)));
                self.writes.extend(name.map(|name| Write { at: (at, n), name, ended, away: part.away, sure: part.writes.is_some() }));
            }
        }
        if !refused {
            self.commands += 1;
            if !any {
                self.others += 1;
                self.failed += usize::from(bad);
            }
        }
    }

    /// Of the tests that failed before the command `item`, those it names as
    /// passed did not fail to the end.
    fn heal(&mut self, item: &J) {
        let what = item.str("what").unwrap_or_default();
        if !["test", "jest"].iter().any(|word| what.contains(word)) || self.runs.iter().all(|run| run.fails.is_empty()) {
            return;
        }
        let lines = ends::plain(printed(item));
        for run in self.runs.iter_mut().filter(|run| !run.fails.is_empty()) {
            names::heal(&mut run.fails, &run.among, what, &lines);
            if run.fails.is_empty() {
                run.healed = item.str("id").map(str::to_owned);
            }
        }
    }

    /// The steps in which a test or a check failed that all went through later,
    /// each with the step in which the last of them did.
    fn mended(&self) -> Vec<(String, String)> {
        let mut steps: BTreeMap<&str, Option<(f64, &str)>> = BTreeMap::new();
        for run in self.runs.iter().filter(|run| run.how == How::Failed) {
            let again = |later: &&Run| later.at > run.at && later.step != run.step && later.how == How::Passed && later.scope.covers(&run.scope);
            let healed = || run.healed.as_deref().and_then(|step| self.runs.iter().find(|later| later.step == step));
            let by = self.runs.iter().find(again).or_else(healed).map(|later| (later.at.0, later.step.as_str()));
            let step = steps.entry(run.step.as_str()).or_insert(by);
            *step = step.zip(by).map(|(one, other)| if other.0 > one.0 { other } else { one });
        }
        steps.into_iter().filter_map(|(step, by)| Some((step.to_owned(), by?.1.to_owned()))).collect()
    }

    /// Takes in one run, but for one of which nobody says that a test ran: how
    /// far that came. One in `doubt` is never said to have passed.
    fn run(&mut self, step: &Step, at: Place, part: &Part, lines: &[String], ms: Option<f64>, doubt: bool) -> Result<How, Began> {
        let (item, Some((kind, tool)), Some(id)) = (&step.item, part.check, step.item.str("id")) else { return Err(Began::No) };
        let (how, said, exit, why) = match item.str("state") {
            Some("refused") => (How::Refused, Said::default(), None, None),
            Some("doing") => (How::Running, Said::default(), None, None),
            _ => match judge(part, lines) {
                Ok((How::Passed, ..)) if doubt => (How::Unknown, Said::default(), None, Some(Why::Untold)),
                Ok(judged) => judged,
                Err(began) => {
                    self.unsure |= began != Began::No;
                    return Err(began);
                }
            },
        };
        let took = matches!(how, How::Passed | How::Failed | How::Empty);
        let fails = if how == How::Failed && kind == Kind::Tests { names::failed(lines, said.failed) } else { BTreeSet::new() };
        self.runs.push(Run {
            step: id.to_owned(),
            at,
            kind,
            what: part.text.clone(),
            alone: part.alone.clone(),
            words: part.words.clone(),
            how,
            said,
            named: !fails.is_empty(),
            among: names::packages(item.str("what").unwrap_or_default()),
            healed: None,
            fails,
            exit,
            ms: ms.filter(|_| took),
            began: item.num("began").filter(|_| how == How::Running),
            ended: step.ended,
            until: step.until,
            why,
            within: item.str("in").map(str::to_owned),
            from: step.began.or_else(|| item.num("began")).or_else(|| Some(step.ended? - item.num("ms")?)),
            behind: item.flag("background"),
            abroad: part.abroad,
            scope: Scope::new(part, kind, tool),
            stale: false,
            then: None,
            covered: false,
            times: 0,
        });
        Ok(how)
    }

    /// Which runs count, and which of them files changed after; `later` is
    /// what ran in the turns since.
    fn weigh(&mut self, facts: &Facts, later: &Seen) {
        for n in 0..self.runs.len() {
            let run = &self.runs[n];
            if run.how == How::Refused {
                continue;
            }
            let after = |other: &&Run| other.at > run.at && other.how != How::Refused;
            // One that failed counts on where nobody knows how the next went.
            let known = |later: &&Run| run.how != How::Failed || !matches!(later.how, How::Unknown | How::Unfinished);
            // One of which each test has passed since counts no more.
            let covered = run.named && run.fails.is_empty() || self.runs.iter().filter(after).filter(known).any(|later| later.scope.covers(&run.scope));
            let before: Vec<&Run> = self.runs.iter().filter(|other| other.at < run.at && other.how != How::Refused && other.scope == run.scope).collect();
            let times = if run.how == How::Passed && before.iter().any(|other| other.how != How::Passed) { before.len() + 1 } else { 0 };
            // The look after the turn tells of what changed after a run
            // that ended before it, and one at all of them that nothing
            // did. That is of the chat's folder alone: what may have been
            // held to files elsewhere is asked for these as well.
            let look = facts.look.zip(run.ended).filter(|(_, ended)| facts.ended.is_none_or(|turn| *ended <= turn));
            let whole = !run.abroad && look.is_some_and(|(look, _)| look.whole);
            // One that went on after it had edits and commands of later turns
            // beside it, up to where it ended.
            let past = run.behind && run.ended.zip(facts.ended).is_none_or(|(run, turn)| run >= turn);
            let beside = |at: f64| run.until.map_or(past, |until| at < until);
            let edits = later.edits.iter().filter(|(edit, _)| beside(*edit));
            let edited = self.edits.iter().chain(edits).any(|(edit, inside)| *edit > run.at.0 && (*inside || run.abroad));
            let stale = run.how != How::Running && (edited || look.is_some_and(|(look, ended)| look.latest > ended));
            // Of what stands in its own line, which ended with it, and of
            // what ran beside it, the look tells whether something changed
            // since it began, and no more.
            let late = if facts.agent == "codex" { TOLD_LATE } else { 0.0 };
            let since = look.is_some_and(|(look, _)| run.from.is_none_or(|from| look.latest >= from - late));
            let then = (run.how == How::Passed && !stale).then(|| {
                let own = self.writes.iter().find(|write| {
                    // A file that is gone is not among those looked at.
                    let gone = write.name.starts_with("git ") || matches!(write.name.as_str(), "rm" | "mv" | "find" | "fd" | "patch");
                    let meanwhile = write.ended.zip(run.ended).is_some_and(|(write, run)| write < run);
                    let beside = since && (write.at.0 == run.at.0 || meanwhile);
                    write.at > run.at && (!write.away || run.abroad) && (beside || write.sure && (!whole || gone || meanwhile))
                });
                own.or_else(|| later.writes.iter().find(|write| write.sure && beside(write.at.0) && (!write.away || run.abroad)))
            });
            // What nobody can name has no words of its own.
            let then = then.flatten().map(|write| if write.name.is_empty() { "…".to_owned() } else { write.name.clone() });
            let run = &mut self.runs[n];
            (run.covered, run.times, run.stale, run.then) = (covered, times, stale, then);
        }
    }
}

/// The choice a person made on a card that asked to allow something.
fn chosen(ask: &J) -> Option<&J> {
    let answered = ask.str("of") == Some("allow") && ask.str("state") == Some("answered");
    let choice = ask.get("answer").filter(|_| answered)?.str("choice");
    ask.arr("choices").iter().find(|one| one.str("id") == choice)
}

/// What a card asked to allow: the file of a change, the command, or a tool
/// by its name and not by what it was given. None for one about something
/// else, such as whether to start on a plan.
fn asked<'a>(ask: &'a J, steps: &'a [Step]) -> Option<&'a str> {
    let says = |key: &str| ask.str(key).filter(|words| !words.trim().is_empty());
    if ask.flag("trust") {
        return None;
    }
    let command = says("short").or_else(|| says("code")).filter(|code| !code.trim_start().starts_with('{'));
    says("what").or(command).or_else(|| says("title")?.strip_prefix("Allow ")?.strip_suffix('?')).or_else(|| {
        let step = says("step")?;
        steps.iter().find(|one| one.item.str("id") == Some(step))?.item.str("what")
    })
}

/// What a person allowed, or not, by the cards of the turn.
fn answers(facts: &Facts) -> (Vec<J>, usize, usize) {
    let (mut all, mut yes, mut no) = (Vec::new(), 0, 0);
    for ask in &facts.asks {
        let Some((choice, asked)) = chosen(ask).zip(asked(ask, &facts.steps)) else { continue };
        let (said, what) = match (choice.flag("no"), choice.flag("standing")) {
            (true, _) => ("no", asked),
            (_, true) => ("always", choice.str("name").unwrap_or(asked)),
            _ => ("yes", asked),
        };
        if said == "no" { no += 1 } else { yes += 1 }
        let mut one = J::obj().with("ask", ask.str("id").unwrap_or_default()).with("said", said).with("what", line::on_one_line(what));
        if let Some(by) = ask.get("answer").and_then(|answer| answer.str("by")) {
            one.set("by", by);
        }
        all.push(one);
    }
    let from = all.len().saturating_sub(ANSWERS);
    (all.split_off(from), yes, no)
}

/// What the line under the answer says, and the run it speaks of.
struct Line {
    told: J,
    of: Option<usize>,
}

fn say(word: &str, about: Option<&str>) -> J {
    let told = J::obj().with("line", word);
    match about {
        Some(about) => told.with("about", about),
        None => told,
    }
}

/// The first of what may be said that is true of the runs that count.
fn line_of(runs: &[Run], untested: impl Fn() -> bool) -> Option<Line> {
    let counted: Vec<(usize, &Run)> = runs.iter().enumerate().filter(|(_, run)| !run.covered && run.how != How::Refused).collect();
    let tests: Vec<(usize, &Run)> = counted.iter().copied().filter(|(_, run)| run.kind == Kind::Tests).collect();
    let checks: Vec<(usize, &Run)> = counted.iter().copied().filter(|(_, run)| run.kind != Kind::Tests).collect();
    fn find<'a>(of: &[(usize, &'a Run)], how: How, stale: bool) -> Option<(usize, &'a Run)> {
        of.iter().copied().find(|(_, run)| run.how == how && run.stale == stale)
    }
    // What several of them are together.
    let about = |of: &[&Run]| if of.iter().any(|run| run.kind != of[0].kind) { "checks" } else { of[0].kind.word() };
    if let Some((n, run)) = find(&tests, How::Failed, false) {
        let mut told = say("failed", Some("tests"));
        let alone = tests.iter().filter(|(_, run)| run.how == How::Failed && !run.stale).count() == 1;
        if let Some(failed) = run.said.failed.filter(|_| alone) {
            told.set("n", failed);
            told.set("of", failed + run.said.passed.unwrap_or(0));
        }
        return Some(Line { told, of: Some(n) });
    }
    if let Some((n, run)) = find(&checks, How::Failed, false) {
        return Some(Line { told: say("failed", Some(run.kind.word())), of: Some(n) });
    }
    if let Some((n, run)) = find(&tests, How::Failed, true).or_else(|| find(&checks, How::Failed, true)) {
        return Some(Line { told: say("stale", Some(run.kind.word())).with("was", "failed"), of: Some(n) });
    }
    if let Some((n, _)) = find(&tests, How::Running, false) {
        return Some(Line { told: say("running", Some("tests")), of: Some(n) });
    }
    // Of the checks only where there is no test.
    let main = if tests.is_empty() { &checks } else { &tests };
    let stale: Vec<(usize, &Run)> = main.iter().copied().filter(|(_, run)| run.how == How::Passed && run.stale).collect();
    if let Some((n, _)) = stale.first() {
        let all: Vec<&Run> = stale.iter().map(|(_, run)| *run).collect();
        return Some(Line { told: say("stale", Some(about(&all))).with("was", "passed"), of: Some(*n) });
    }
    let then: Vec<(usize, &Run)> = main.iter().copied().filter(|(_, run)| run.how == How::Passed && run.then.is_some()).collect();
    if let Some((n, run)) = then.first() {
        let all: Vec<&Run> = then.iter().map(|(_, run)| *run).collect();
        return Some(Line { told: say("then", Some(about(&all))).with("then", run.then.clone().unwrap_or_default()), of: Some(*n) });
    }
    // That one of them ran none says nothing of the others.
    let ran: Vec<(usize, &Run)> = tests.iter().copied().filter(|(_, run)| run.how != How::Empty).collect();
    for (how, word) in [(How::Unfinished, "unfinished"), (How::Unknown, "unknown")] {
        if let Some((n, _)) = ran.iter().find(|(_, run)| run.how == how) {
            return Some(Line { told: say(word, Some("tests")), of: Some(*n) });
        }
    }
    if let Some((n, _)) = ran.first() {
        let mut told = say("passed", Some("tests"));
        // Added up where each has a number, and none was counted twice.
        let all: Vec<&Run> = ran.iter().map(|(_, run)| *run).filter(|run| !ran.iter().any(|(_, other)| other.at != run.at && other.scope.covers(&run.scope))).collect();
        let apart = all.iter().enumerate().all(|(n, run)| all[n + 1..].iter().all(|other| run.scope.apart(&other.scope)));
        let numbers: Option<Vec<u64>> = all.iter().map(|run| run.said.passed).collect();
        if let Some(all) = numbers.filter(|all| apart && !all.is_empty()) {
            told.set("n", all.iter().sum::<u64>());
        }
        return Some(Line { told, of: Some(*n) });
    }
    if let Some((n, _)) = tests.first() {
        return Some(Line { told: say("none", Some("tests")), of: Some(*n) });
    }
    if untested() {
        return Some(Line { told: say("untested", None), of: None });
    }
    if !checks.is_empty() && checks.iter().all(|(_, run)| run.how == How::Passed) {
        let all: Vec<&Run> = checks.iter().map(|(_, run)| *run).collect();
        return Some(Line { told: say("passed", Some(about(&all))), of: Some(checks[0].0) });
    }
    None
}

/// The item of a turn of which something went on running, once nobody will
/// tell how that ends: its result is not known. None for any other.
pub fn unheard(turn: &J) -> Option<J> {
    let ran = turn.get(super::talk::RAN)?;
    let runs = |of: &J, key: &str| of.str(key) == Some("running");
    if !ran.arr("runs").iter().any(|run| runs(run, "how")) {
        return None;
    }
    let ended = |run: &J| {
        let mut run = run.clone();
        if runs(&run, "how") {
            run.set("how", "unknown");
            run.remove("began");
        }
        run
    };
    let mut told = ran.clone().with("runs", J::Arr(ran.arr("runs").iter().map(ended).collect()));
    if runs(&told, "line") {
        told.set("line", "unknown");
    }
    Some(turn.clone().with(super::talk::RAN, told))
}

/// What ran in a turn that ended, as its item tells it; none where there is
/// nothing to tell. `stands` is the folder its agent's shell stood in as it
/// began, and then the one it stands in afterwards.
pub fn record(mut facts: Facts, stands: &mut String) -> Option<J> {
    // One a person did not allow never ran, whatever its agent calls that.
    let no: Vec<&str> = facts.asks.iter().filter(|ask| chosen(ask).is_some_and(|choice| choice.flag("no"))).filter_map(|ask| ask.str("step")).collect();
    for step in facts.steps.iter_mut().filter(|step| step.item.str("state") == Some("failed") && step.item.str("id").is_some_and(|id| no.contains(&id))) {
        step.item.set("state", "refused");
    }
    let facts = &facts;
    let mut seen = look(facts, &facts.steps, stands);
    let later = look(facts, &facts.later, &mut stands.clone());
    seen.weigh(facts, &later);
    let (answers, allowed, refused) = answers(facts);
    let pictures: usize = facts.steps.iter().map(|step| step.item.arr("pictures").len()).sum();
    let changed = facts.files.map_or(seen.edits.iter().any(|(_, inside)| *inside), |files| files > 0);
    let quiet = facts.end == "done" && changed && !seen.unsure && !seen.unseen;
    // One that is no test itself may tell of some: a hook of Git's ran them.
    let tells = || facts.steps.iter().filter(|step| step.item.str("verb") == Some("run")).any(|step| ends::of_tests(printed(&step.item)));
    let line = line_of(&seen.runs, || quiet && !tells() && (facts.tests)() && !(facts.hooked)(&seen.hooks)).or_else(|| {
        let told = if seen.commands > 0 {
            say("commands", None).with("n", seen.commands)
        } else if pictures + facts.clips.len() > 0 {
            say("pictures", None)
        } else if allowed + refused > 0 {
            say("answers", None)
        } else {
            return None;
        };
        Some(Line { told, of: None })
    })?;
    let mut told = line.told;
    // The last run of each command, but for one that did not pass and that
    // another made up for.
    let last = |n: &usize| {
        let run = &seen.runs[*n];
        let again = seen.runs.iter().any(|other| other.at > run.at && other.scope == run.scope && (other.how != How::Refused || run.how == How::Refused));
        if run.how == How::Failed { !run.covered } else { !again && (!run.covered || run.how == How::Passed) }
    };
    let mut rows: Vec<usize> = (0..seen.runs.len()).filter(last).collect();
    if let Some(first) = line.of {
        rows.sort_by_key(|n| *n != first);
    }
    if !rows.is_empty() {
        let repositories = (facts.repositories)();
        told.set("runs", J::Arr(rows.iter().take(RUNS).map(|n| seen.runs[*n].j(repositories)).collect()));
        if rows.len() > RUNS {
            told.set("more", rows.len() - RUNS);
        }
    }
    for (name, n) in [("others", seen.others), ("othersFailed", seen.failed), ("pictures", pictures), ("allowed", allowed), ("refused", refused)] {
        if n > 0 {
            told.set(name, n);
        }
    }
    if !facts.clips.is_empty() {
        told.set("clips", J::Arr(facts.clips.iter().take(CLIPS).cloned().collect()));
        told.set("media", J::Arr(super::media::of_clips(&facts.clips)));
    }
    if !answers.is_empty() {
        told.set("answers", J::Arr(answers));
    }
    if seen.unseen {
        told.set("unseen", true);
    }
    Some(told)
}

impl Run {
    fn j(&self, repositories: &[Repository]) -> J {
        let mut told = J::obj().with("step", self.step.as_str()).with("kind", self.kind.word()).with("what", self.what.as_str());
        if let Some(of) = whose::repository(repositories, &self.scope.here, &self.words, self.scope.tool) {
            told.set("at", J::obj().with("id", of.id.as_str()).with("name", of.name.as_str()).with("what", self.alone.as_str()));
        }
        told.set("how", self.how.word());
        for (name, n) in [("passed", self.said.passed), ("failed", self.said.failed), ("skipped", self.said.skipped)] {
            if let Some(n) = n {
                told.set(name, n);
            }
        }
        for (name, n) in [("exit", self.exit.map(|n| n as f64)), ("ms", self.ms), ("began", self.began)] {
            if let Some(n) = n {
                told.set(name, n);
            }
        }
        if self.stale {
            told.set("stale", true);
        }
        if let Some(then) = &self.then {
            told.set("then", then.as_str());
        }
        match &self.why {
            Some(Why::Piped(through)) => {
                told.set("why", "piped");
                told.set("hid", through.as_str());
            }
            Some(Why::Joined) => told.set("why", "joined"),
            Some(Why::Untold) => told.set("why", "untold"),
            None => {}
        }
        if self.times > 1 {
            told.set("times", self.times);
        }
        if let Some(within) = &self.within {
            told.set("in", within.as_str());
        }
        told
    }
}

/// How many of something a record tells, where it does.
pub fn count(of: &J, what: &str) -> Option<u64> {
    of.num(what).filter(|n| n.is_finite() && *n >= 0.).map(|n| n as u64)
}

/// "6 commands", "1 command".
pub fn many(n: u64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// What a record says of its turn, in the words a window and the command
/// line have for it. None where its word is not known here, as one of a
/// newer version is: never that something passed.
pub fn words(ran: &J) -> Option<String> {
    let about = match ran.str("about").unwrap_or_default() {
        "tests" => Some("Tests"),
        "build" => Some("Build"),
        "types" => Some("Type check"),
        "lint" => Some("Lint"),
        "format" => Some("Format check"),
        "checks" => Some("Checks"),
        _ => None,
    };
    let (n, of) = (count(ran, "n"), count(ran, "of"));
    Some(match ran.str("line")? {
        "failed" => match (about?, n, of) {
            ("Tests", Some(n), Some(of)) => format!("{n} of {of} tests failed"),
            (about, _, _) => format!("{about} failed"),
        },
        "stale" => format!("{} {} before the last change", about?, ran.str("was").filter(|was| matches!(*was, "passed" | "failed"))?),
        "running" => format!("{} still running", about?),
        "then" => format!("{} passed, then {} ran", about?, ran.str("then").filter(|then| !then.is_empty())?),
        "none" => "0 tests ran".to_owned(),
        "unfinished" => format!("{} did not finish", about?),
        "unknown" => format!("{} ran, result not known", about?),
        "passed" => match (about?, n) {
            ("Tests", Some(n)) => format!("{} passed", many(n, "test")),
            (about, _) => format!("{about} passed"),
        },
        "untested" => "No tests ran".to_owned(),
        "commands" => format!("Ran {}", many(n?, "command")),
        "pictures" => {
            let all = [(count(ran, "pictures").unwrap_or_default(), "picture"), (ran.arr("clips").len() as u64, "recording")];
            let all: Vec<String> = all.into_iter().filter(|(n, _)| *n > 0).map(|(n, one)| many(n, one)).collect();
            Some(all.join(", ")).filter(|words| !words.is_empty())?
        }
        "answers" => match (count(ran, "allowed").unwrap_or_default(), count(ran, "refused").unwrap_or_default()) {
            (0, 0) => return None,
            (yes, 0) => format!("{yes} allowed"),
            (0, no) => format!("{no} not allowed"),
            (yes, no) => format!("{yes} allowed, {no} not"),
        },
        _ => return None,
    })
}

/// What one of the project's own commands tests or checks, by its name and
/// the sign a person gave it.
pub fn kind_of(name: &str, icon: &str) -> Option<Kind> {
    match icon {
        "test" => Some(Kind::Tests),
        "build" => Some(Kind::Build),
        "lint" => line::linting(name),
        _ => None,
    }
}

/// What a command that went well saved of Moonship's browser: pictures, or
/// recordings (`clip`). `here` is where it began, if its agent tells that.
pub fn left(item: &J, here: Option<&str>, folder: &str) -> Vec<Left> {
    if item.str("verb") != Some("run") || item.str("state") != Some("done") || item.str("by") == Some("you") {
        return Vec::new();
    }
    let Some(what) = item.str("what").filter(|what| what.contains("moonship")) else { return Vec::new() };
    let here = here.map_or_else(|| folder.to_owned(), |here| within(folder, here));
    line::left(what, &here, folder, std::env::var("HOME").ok().as_deref())
}

/// The recordings that a step's command left, as the turn tells them: those
/// that are there.
pub fn clips(item: &J, here: Option<&str>, folder: &str) -> Vec<J> {
    let paths: Vec<std::path::PathBuf> = left(item, here, folder).into_iter().filter(|left| left.clip).map(|left| left.path).collect();
    let sizes = super::pictures::sizes(&paths);
    let told = |(path, bytes): (std::path::PathBuf, Option<u64>)| Some(J::obj().with("step", item.str("id").unwrap_or_default()).with("path", path.display().to_string()).with("bytes", bytes?));
    paths.into_iter().zip(sizes).filter_map(told).collect()
}

/// Which of these steps failed in a test or a check that went through in a
/// later one, each with that: in the same folder, of at least as much. `stands`
/// is the folder their agent's shell stood in as they began.
pub fn mended(agent: &str, folder: &str, own: &[(String, String, Kind)], steps: &[Step], stands: &str) -> Vec<(String, String)> {
    let facts = Facts { agent, end: "done", files: None, look: None, ended: None, steps: Vec::new(), asks: Vec::new(), later: Vec::new(), folder, repositories: &|| &[], clips: Vec::new(), own, tests: &|| false, hooked: &|_| false };
    look(&facts, steps, &mut stands.to_owned()).mended()
}

/// Whether a step runs a test or a check, whatever became of it.
pub fn checks(item: &J, folder: &str) -> bool {
    let run = item.str("verb") == Some("run") && item.str("by") != Some("you");
    let parts = || line::apart(item.str("what").unwrap_or_default(), &End::Hidden(Why::Untold), &mut String::new(), folder, &[]);
    run && parts().is_some_and(|parts| parts.iter().any(|part| part.check.is_some()))
}

/// Whether a step left going in the background is a test or a check that comes
/// to an end by itself: none that looks anew at every change of the files, and
/// none with a program after it that may go on for good, as the server that was
/// built first.
pub fn ends_by_itself(item: &J, folder: &str) -> bool {
    let run = item.str("verb") == Some("run") && item.str("by") != Some("you");
    let parts = || line::apart(item.str("what").unwrap_or_default(), &End::Hidden(Why::Untold), &mut String::new(), folder, &[]);
    let stays = |part: &Part| part.watches || part.check.is_none() && !part.follows && (part.unknown || line::serves(&part.words));
    run && parts().is_some_and(|parts| parts.iter().position(|part| part.check.is_some()).is_some_and(|first| !parts[first..].iter().any(stays)))
}

/// Whether the steps of a turn hold a run of tests, whatever became of it:
/// then this project has some.
pub fn tested(item: &J, folder: &str, own: &[(String, String, Kind)]) -> bool {
    if item.str("verb") != Some("run") || item.str("state") == Some("refused") {
        return false;
    }
    let own: Vec<(String, Kind)> = own.iter().map(|(_, command, kind)| (command.clone(), *kind)).collect();
    let parts = line::apart(item.str("what").unwrap_or_default(), &End::Hidden(Why::Untold), &mut String::new(), folder, &own);
    parts.is_some_and(|parts| parts.iter().any(|part| part.check.is_some_and(|(kind, _)| kind == Kind::Tests)))
}
