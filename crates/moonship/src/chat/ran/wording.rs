//! What tools and shells say word for word, for what is asked of a text
//! besides how a run ended by its own numbers: that none of its tests ran,
//! that it never began, that whoever ran it gave up, and that nothing came
//! after its last lines. A table for each of these, a row for each wording.
//!
//! A line fits a pattern that it begins with; `0` in one is any number, `…`
//! is anything.

use super::ends::Tool;
use super::line::name_of;

pub fn fits(line: &str, pattern: &str) -> bool {
    let Some(sign) = pattern.chars().next() else { return true };
    let rest = &pattern[sign.len_utf8()..];
    match sign {
        '0' => {
            let after = line.trim_start_matches(|c: char| c.is_ascii_digit());
            after.len() < line.len() && fits(after, rest)
        }
        '…' => match rest.find(['0', '…']).unwrap_or(rest.len()) {
            0 => line.char_indices().any(|(at, _)| fits(&line[at..], rest)),
            // Wherever the word that comes next stands.
            end => line.len() >= end && line.match_indices(&rest[..end]).any(|(at, _)| fits(&line[at..], rest)),
        },
        sign => line.strip_prefix(sign).is_some_and(|after| fits(after, rest)),
    }
}

/// None of its tests ran: some of them end well with it.
const NONE_RAN: [(Tool, &str); 18] = [
    (Tool::Nextest, "error: no tests to run"),
    // It ends well with --passWithNoTests, --onlyChanged, --changedSince.
    (Tool::Jest, "No tests found, exiting with code "),
    (Tool::Jest, "No tests found related to files changed since "),
    // It does with --passWithNoTests and --changed.
    (Tool::Vitest, "No test files found, exiting with code "),
    (Tool::Vitest, "No affected test files found, exiting with code "),
    (Tool::Vitest, "No changed files found, exiting with code "),
    (Tool::Vitest, "No tests matched the name pattern "),
    (Tool::Playwright, "Error: No tests found"),
    (Tool::Bun, "The following filters did not match any test files"),
    (Tool::Bun, "error: 0 test files matching "),
    (Tool::Deno, "error: No test modules found"),
    // It says so of one project: another may have had some.
    (Tool::Dotnet, "No test is available in "),
    (Tool::Dotnet, "No test matches the given testcase filter "),
    // It ends well with --only and --failed.
    (Tool::Mix, "All tests have been excluded."),
    (Tool::Mix, "There are no tests to run"),
    (Tool::Ctest, "No tests were found!!!"),
    (Tool::Phpunit, "No tests executed!"),
    (Tool::Any, "Error: no test specified"),
];

pub fn none_ran(lines: &[String], tool: Tool) -> bool {
    NONE_RAN.iter().any(|(of, says)| *of == tool && lines.iter().any(|line| fits(line, says)))
}

/// It was asked for what is not there, or outside its project, and began
/// nothing.
const NEVER: [(&str, &str); 41] = [
    // Another folder; no such package, target, command or option.
    ("cargo", "error: could not find `Cargo.toml`"),
    ("cargo", "error: …did not match any packages"),
    ("cargo", "error: …not found in workspace"),
    ("cargo", "error: no …target named "),
    ("cargo", "error: no such command: "),
    ("cargo", "error: unexpected argument "),
    ("cargo", "error: invalid value "),
    ("cargo", "error: the argument …cannot be used "),
    ("cargo", "error: …is not installed"),
    ("go", "go: go.mod file not found"),
    ("go", "go: cannot find main module"),
    ("go", "flag provided but not defined: "),
    ("swift", "error: Could not find Package.swift"),
    ("swift", "error: Unknown option "),
    // No such scheme or simulator: it looks for these before it builds.
    ("xcodebuild", "xcodebuild: error: "),
    ("gradle", "Directory …does not contain a Gradle build"),
    ("gradle", "Task …not found in "),
    ("mvn", "[ERROR] The goal you specified requires a project to execute"),
    ("mvn", "[ERROR] Unknown lifecycle phase "),
    ("dotnet", "MSBUILD : error MSB1003: "),
    ("dotnet", "MSBUILD : error MSB1009: "),
    ("pytest", "ERROR: usage: "),
    ("jest", "● Unrecognized CLI Parameter"),
    ("vitest", "CACError: Unknown option "),
    ("npm", "npm …Missing script: "),
    ("npm", "npm …Could not read package.json"),
    ("npx", "npm …could not determine executable to run"),
    ("npx", "npm …canceled due to missing packages"),
    // Some of its versions put the word in square brackets.
    ("pnpm", "…ERR_PNPM_NO_SCRIPT"),
    ("pnpm", "…ERR_PNPM_NO_IMPORTER_MANIFEST_FOUND"),
    // The first yarn, then those since the second.
    ("yarn", "error Command …not found."),
    ("yarn", "Usage Error: Couldn't find a script named "),
    ("bun", "error: Script not found "),
    ("make", "make: *** No rule to make target "),
    ("make", "make: *** No targets specified"),
    // It wrote the name of its file large, and writes it small.
    ("just", "error: Justfile does not contain recipe "),
    ("just", "error: justfile does not contain recipe "),
    ("just", "error: No justfile found"),
    ("uv", "error: Failed to spawn: "),
    ("poetry", "Command not found: "),
    ("bundle", "bundler: command not found: "),
];

/// The name by which these tables have a program.
fn called(word: &str) -> &str {
    match name_of(word) {
        "gradlew" => "gradle",
        "mvnw" | "mvnd" => "mvn",
        "gmake" => "make",
        "py.test" => "pytest",
        name => name,
    }
}

/// Whether one of these lines says that a program `by` names began nothing.
pub fn refused(lines: &[String], by: &[String]) -> bool {
    let own: Vec<&str> = NEVER.iter().filter(|(who, _)| by.iter().any(|need| called(need) == *who)).map(|(_, says)| *says).collect();
    lines.iter().any(|line| refuses(line, &own))
}

/// Whether a line says so of any of them.
pub fn refuses_any(line: &str) -> bool {
    refuses(line, &NEVER.map(|(_, says)| says))
}

/// But for a file that a target needs and that is not there.
fn refuses(line: &str, of: &[&str]) -> bool {
    of.iter().any(|says| fits(line, says)) && !line.contains(", needed by ")
}

/// What is not there, in the words of a shell, or of a program that only
/// begins another: `bash: line 1: pytest: command not found`, and as zsh has
/// it, `(eval):cd:1: no such file or directory: web`. `own` are the names of
/// scripts that say it with their own.
pub fn not_there<'a>(line: &'a str, own: &[String]) -> Option<&'a str> {
    const BY: [&str; 17] = ["bash", "sh", "zsh", "dash", "ksh", "fish", "(eval)", "cd", "pushd", "source", "env", "timeout", "gtimeout", "nohup", "nice", "make", "gmake"];
    const SAYS: [&str; 9] = ["not found", "no such file or directory", "not a directory", "permission denied", "can't cd to", "no matches found", "cannot execute", "bad interpreter", "unknown command"];
    if let Some((_, module)) = line.split_once(": No module named ") {
        return Some(module);
    }
    let (by, rest) = line.split_once(':')?;
    let by = by.rsplit('/').next().unwrap_or(by).trim_start_matches('-');
    let low = rest.to_ascii_lowercase();
    ((BY.contains(&by) || own.iter().any(|own| name_of(own) == by)) && SAYS.iter().any(|says| low.contains(says))).then_some(rest)
}

/// What whoever runs a script says at its end where that did not go well.
const GAVE_UP: [&str; 11] = ["npm ERR!", "npm error", "make: ***", "gmake: ***", "error: Recipe ", "error: recipe ", "error: script ", "error Command failed", "…ELIFECYCLE", "…ERR_PNPM_", "Script …returned with error code 0"];

pub fn gave_up(line: &str) -> bool {
    GAVE_UP.iter().any(|says| fits(line, says))
}

/// What whoever runs a script does once one of its tools failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fails {
    /// It ends, and says so in its last lines.
    Says,
    /// It ends without a word.
    Ends,
    /// It may go on.
    GoesOn,
}

/// Who does what, and the words with which it goes on instead, or says
/// nothing. A script of a shell's goes on.
const SCRIPTS: [(&str, Fails, &[&str]); 8] = [
    // make: *** [Makefile:3: test] Error 1
    ("make", Fails::Says, &["-k", "--keep-going", "-i", "--ignore-errors"]),
    // error: Recipe `test` failed on line 3 with exit code 1
    ("just", Fails::Says, &["-q", "--quiet"]),
    // ELIFECYCLE  Test failed. See above for more details. And of several
    // packages ERR_PNPM_RECURSIVE_RUN_FIRST_FAIL.
    ("pnpm", Fails::Says, &["-s", "--silent"]),
    // error: script "test" exited with code 1
    ("bun", Fails::Says, &["--silent", "--filter", "--workspaces"]),
    // Script phpunit handling the test event returned with error code 1
    ("composer", Fails::Says, &["-q", "--quiet"]),
    // It said so up to its sixth version, and leaves it to the script since.
    ("npm", Fails::Ends, &["-ws", "--workspaces"]),
    // The first says "error Command failed with exit code 1.", those since
    // the second nothing.
    ("yarn", Fails::Ends, &["workspaces"]),
    ("rake", Fails::Ends, &["-m", "--multitask"]),
];

pub fn fails(words: &[String]) -> Fails {
    let own: Vec<&str> = words.iter().map(String::as_str).take_while(|w| *w != "--").collect();
    let who = own.first().map(|w| called(w)).unwrap_or_default();
    // npm goes through all of the packages it is asked for.
    let several = own.iter().filter(|w| **w == "-w" || w.starts_with("--workspace")).count() > 1;
    match SCRIPTS.iter().find(|(name, _, _)| *name == who) {
        Some((_, does, but)) if !several && !own.iter().any(|w| but.contains(w)) => *does,
        _ => Fails::GoesOn,
    }
}

/// The lines a tool ends with: how the first of them begins, what else may
/// stand under that, and what of its end these hold.
struct Last {
    tool: Tool,
    holds: Holds,
    first: &'static [&'static str],
    under: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// How it ended and all of its numbers, and nothing else of either comes.
    All,
    /// All of its numbers; what failed may come after them.
    Numbers,
    /// Those of its last program or package alone, or none.
    Some,
}

const LAST: [Last; 23] = [
    // What failed it tells once more under this, as an error.
    Last { tool: Tool::CargoTest, holds: Holds::Some, first: &["test result: ok. 0 passed; ", "error: test failed, to rerun pass ", "error: 0 target"], under: &["all doctests ran in 0", "`"] },
    // What was slow, or passed only when it was run again.
    Last { tool: Tool::Nextest, holds: Holds::Numbers, first: &["Summary ["], under: &["SLOW [", "FLAKY ", "LEAK [", "TRY "] },
    Last { tool: Tool::Pytest, holds: Holds::All, first: &["0 …in 0.0s", "no tests ran in 0.0s"], under: &[] },
    // Django takes its database away after them.
    Last { tool: Tool::Unittest, holds: Holds::All, first: &["Ran 0 test"], under: &["OK", "FAILED (", "NO TESTS RAN", "Destroying test database ", "Preserving test database "] },
    Last { tool: Tool::Jest, holds: Holds::All, first: &["Test Suites: "], under: &["Tests: ", "Snapshots: ", "Time: ", "Ran all test suites", "Force exiting Jest"] },
    Last { tool: Tool::Vitest, holds: Holds::All, first: &["Test Files  "], under: &["Tests  ", "Snapshots  ", "Type Errors  no errors", "Seed  ", "Start at  ", "Duration  ", "Per blob  ", "Tapes  ", "Cache  ", "JUNIT report written to ", "JSON report written to ", "HTML  Report is generated"] },
    // The reporter that writes a page says how to open it.
    Last { tool: Tool::Playwright, holds: Holds::Some, first: &["0 passed ("], under: &["To open last HTML report run:", "npx playwright show-report"] },
    Last { tool: Tool::Mocha, holds: Holds::Numbers, first: &["0 passing ("], under: &["0 pending"] },
    Last { tool: Tool::Bun, holds: Holds::All, first: &["0 pass"], under: &["0 skip", "0 todo", "0 fail", "0 error", "0 snapshots", "0 expect() calls", "Ran 0 tests across "] },
    Last { tool: Tool::Deno, holds: Holds::Numbers, first: &["ok | 0 passed"], under: &[] },
    // Swift Testing's are its last, also where a package has XCTest's alone.
    Last { tool: Tool::Swift, holds: Holds::Some, first: &["Executed 0 test", "…Test run with 0 test"], under: &[] },
    Last { tool: Tool::Xcode, holds: Holds::Some, first: &["** TEST SUCCEEDED **", "** TEST FAILED **"], under: &["Testing started"] },
    // A package without tests is told of among the others.
    Last { tool: Tool::Go, holds: Holds::Some, first: &["ok  \t", "FAIL"], under: &["?   \t", "…\tcoverage: 0.0% of statements"] },
    Last { tool: Tool::Rspec, holds: Holds::Numbers, first: &["0 example"], under: &["Randomized with seed 0"] },
    Last { tool: Tool::Minitest, holds: Holds::Numbers, first: &["0 runs, "], under: &["You have skipped tests."] },
    Last { tool: Tool::Phpunit, holds: Holds::Numbers, first: &["OK (0 test"], under: &["Generating code coverage report "] },
    Last { tool: Tool::Pest, holds: Holds::Numbers, first: &["Tests: …assertion"], under: &["Duration: ", "Random Order Seed: ", "Parallel: "] },
    Last { tool: Tool::Mix, holds: Holds::Numbers, first: &["0 test", "0 doctest", "0 propert", "Result: 0"], under: &["Randomized with seed 0"] },
    Last { tool: Tool::Node, holds: Holds::Numbers, first: &["ℹ tests 0", "# tests 0"], under: &["ℹ ", "# "] },
    Last { tool: Tool::Ctest, holds: Holds::Numbers, first: &["100% tests passed"], under: &["Total Test time (real) = "] },
    Last { tool: Tool::Dotnet, holds: Holds::Some, first: &["Passed!  - ", "Test summary: ", "Test run summary: Passed!"], under: &["total: 0", "failed: 0", "succeeded: 0", "skipped: 0", "duration: ", "Build succeeded"] },
    Last { tool: Tool::Gradle, holds: Holds::Some, first: &["BUILD SUCCESSFUL in "], under: &["0 actionable task", "Configuration cache entry ", "Publishing build scan", "https://"] },
    Last { tool: Tool::Maven, holds: Holds::Some, first: &["[INFO] BUILD SUCCESS"], under: &["[INFO] ---", "[INFO] Total time: ", "[INFO] Finished at: "] },
];

/// What may stand under the last lines of any, and tells nothing of how a run
/// ended: whoever ran the tool, on its way out, how long it all took, and how
/// much of the code the tests reached. So does what Git says of the files after
/// it in its line.
const UNDER: [&str; 20] = [
    // git status --short, and git diff --stat
    "M ", "A ", "?? ", "… | 0 ", "0 file… changed, 0 ",
    "make[0]: Leaving directory ", "gmake[0]: Leaving directory ", "Done in 0", "✨  Done in 0", "npm notice", "Shell cwd was reset to ", "real\t", "user\t", "sys\t", "% Coverage report from ", "…| …| …| …| ", "---", "Coverage report generated ", "Line Coverage: ", "Branch Coverage: ",
];

/// Where whoever runs a script says which, in two lines: `> web@1.0.0 test`
/// and `> jest`, or `yarn run v1.22.22` and `$ jest`.
fn title(lines: &[String], at: usize) -> bool {
    let next = |sign: &str| lines.get(at + 1).is_some_and(|line| line.starts_with(sign));
    fits(&lines[at], "> …@0") && next("> ") || fits(&lines[at], "yarn run v0") && next("$ ")
}

/// Where the script that `words` ask for begins to speak, if whoever runs it
/// names it there and once: `> web@1.0.0 test`.
pub fn titled(lines: &[String], words: &[String]) -> Option<usize> {
    let asks = |name: &str| words.iter().skip(1).any(|w| w == name || name == "test" && matches!(w.as_str(), "t" | "tst"));
    let mut all = (0..lines.len()).filter(|at| title(lines, *at) && lines[*at].split(' ').nth(2).is_some_and(asks));
    all.next().filter(|_| all.next().is_none())
}

/// Whether the last lines of a tool hold all of its numbers.
pub fn sums(tool: Tool) -> bool {
    LAST.iter().any(|last| last.tool == tool && last.holds != Holds::Some)
}

/// Where the last lines end of each run of a tool that all of these are of, as
/// the place after them; none where something else of one may come after them.
pub fn ends_of(lines: &[String], tool: Tool) -> Vec<usize> {
    let Some(last) = LAST.iter().find(|last| last.tool == tool && last.holds == Holds::All) else { return Vec::new() };
    let is = |line: &str, all: &[&str]| all.iter().any(|says| fits(line.trim_matches(['=', ' ']), says));
    let mut ends: Vec<usize> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if is(line, last.first) {
            ends.push(at + 1);
        } else if let Some(end) = ends.last_mut()
            && lines[*end..at].iter().all(String::is_empty)
            && is(line, last.under)
        {
            *end = at + 1;
        }
    }
    ends
}

/// Whose last lines a text ends with, and where they begin; none where
/// something else came after them. What a tool says among its errors stands
/// above the title of its script where that alone went through a pipe.
pub fn at_its_end(lines: &[String]) -> Option<(usize, Tool)> {
    let mut titles = (0..lines.len()).filter(|at| title(lines, *at));
    let title = titles.next().filter(|_| titles.next().is_none());
    let bare = |at: usize| lines[at].trim_matches(['=', ' ']);
    let tells = |at: &usize| !bare(*at).is_empty() && !title.is_some_and(|title| (title..title + 2).contains(at)) && !UNDER.iter().any(|under| fits(&lines[*at], under));
    let end = (0..lines.len()).rev().find(tells)?;
    LAST.iter().find_map(|last| {
        let mut all = (0..=end).rev().take_while(|at| !tells(at) || last.under.iter().chain(last.first).any(|says| fits(bare(*at), says)));
        let first = all.find(|at| last.first.iter().any(|says| fits(bare(*at), says)))?;
        Some((first, last.tool))
    })
}
