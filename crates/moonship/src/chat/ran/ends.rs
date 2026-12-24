//! What the last lines of a tool say of how it ended: read whole lines only,
//! as each of them prints them, and only in what that tool printed.
//!
//! A line that says something failed is taken at its word. One that says all
//! went well is taken only where nothing out of sight could say otherwise: a
//! tool may print it and still have failed before, or after.

use super::line::{Kind, Part, Sight};

/// Whose last lines are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// What compiles with cargo: build, check, clippy.
    Cargo,
    CargoTest,
    Nextest,
    Pytest,
    Unittest,
    Jest,
    Vitest,
    Playwright,
    Mocha,
    Bun,
    Deno,
    Swift,
    SwiftBuild,
    Xcode,
    Go,
    Gradle,
    /// One task of several that Gradle was asked for at once.
    GradleTask,
    Maven,
    Tsc,
    Mypy,
    Pyright,
    Ruff,
    Eslint,
    /// Known by a name of the project's: whichever of them it runs.
    Any,
    /// Its exit status alone says how it ended.
    Other,
}

impl Tool {
    /// Whether it says "Finished" and "could not compile" as cargo does.
    pub fn compiles(self) -> bool {
        matches!(self, Tool::Cargo | Tool::CargoTest | Tool::Nextest)
    }
}

/// How a run ended by its own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    Passed,
    Failed,
    /// No test met what was asked for.
    Empty,
    /// None ran of what is in sight, and that is not all.
    Unseen,
}

/// What the last lines say; numbers only where nothing is out of sight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Said {
    pub how: Option<Own>,
    pub passed: Option<u64>,
    pub failed: Option<u64>,
    pub skipped: Option<u64>,
}

fn only(how: Own) -> Said {
    Said { how: Some(how), ..Said::default() }
}

/// None ran: of all there was, or of what is in sight of it.
fn none(whole: bool) -> Said {
    only(if whole { Own::Empty } else { Own::Unseen })
}

/// Numbers of a run, as its tool counts them.
#[derive(Debug, Clone, Copy, Default)]
struct Count {
    passed: u64,
    failed: u64,
    skipped: u64,
    /// It counts what is no test, too, so that its numbers say too much.
    vague: bool,
}

impl Count {
    /// What a run with these numbers is, where all it says is in sight.
    fn said(self, whole: bool) -> Said {
        let how = match self {
            Count { failed: 1.., .. } | Count { vague: true, .. } => Own::Failed,
            Count { passed: 0, .. } => Own::Empty,
            _ => Own::Passed,
        };
        if !whole || self.vague || how == Own::Empty {
            return only(how);
        }
        let some = |n: u64| (n > 0).then_some(n);
        Said { how: Some(how), passed: some(self.passed), failed: some(self.failed), skipped: some(self.skipped) }
    }
}

/// The text without the signs that colour it, each line without the space
/// around it; what a line writes over itself is a line of its own.
fn plain(text: &str) -> Vec<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(if c == '\r' { '\n' } else { c });
            continue;
        }
        if chars.next_if_eq(&'[').is_some() {
            while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {}
        }
    }
    out.lines().map(|line| line.trim().to_owned()).collect()
}

/// "42 passed" as its number and the rest.
fn number(text: &str) -> Option<(u64, &str)> {
    let text = text.trim();
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    Some((text.get(..end)?.parse().ok()?, text[end..].trim()))
}

/// The numbers of a list such as "1 failed, 41 passed": each with its word.
/// None where a part of it is something else.
fn list(text: &str, between: char) -> Option<Vec<(u64, &str)>> {
    text.split(between).map(number).collect()
}

/// Whether `text` is a time as tools print it: "0.12s", "(15ms)", "1.2m".
fn time(text: &str) -> bool {
    let text = text.trim_matches(['(', ')']);
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    !digits.is_empty() && digits.len() < text.len() && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// What the agent, or the tool, left out of what it shows says so itself.
fn cut_inside(lines: &[String]) -> bool {
    lines.iter().any(|line| line.starts_with("<persisted-output>") || line.starts_with("Output too large (") || line.starts_with(['.', '…', '[', '<', '-']) && line.contains("truncated"))
}

/// What is in sight of a text its agent may have cut: Pi keeps the end.
pub fn in_sight(text: &str, sight: Sight) -> Sight {
    let lines = plain(text);
    if cut_inside(&lines) {
        sight.min(Sight::Some)
    } else if lines.iter().rev().filter(|line| !line.is_empty()).take(2).any(|line| line.starts_with("[Showing l")) {
        sight.min(Sight::End)
    } else {
        sight
    }
}

/// Whether a shell said that it knows no program `name`, so that nothing
/// ran.
pub fn never_ran(text: &str, name: &str) -> bool {
    let short = name.rsplit('/').next().unwrap_or(name);
    let about = |line: &str| line.split([':', ' ']).any(|word| word == name || word == short || word == "cd");
    plain(text).iter().any(|line| match line {
        line if line.contains("command not found") || line.contains(": not found") || line.contains("No such file or directory") || line.contains("No module named ") => about(line),
        line => line.contains("Missing script: ") || line.contains("No rule to make target") || line.starts_with("error: no such command"),
    })
}

/// What a run printed, as its own tool words its end. `sure` where its exit
/// status says that it went well: then only the numbers are asked for.
pub fn said(part: &Part, text: &str, sure: bool) -> Said {
    let Some((kind, tool)) = part.check else { return Said::default() };
    let sight = in_sight(text, part.sight);
    if part.mixed || sight == Sight::Nothing || text.trim().is_empty() {
        return Said::default();
    }
    let lines = plain(text);
    let whole = sight == Sight::Whole;
    // Held to some of a name, by one of these options.
    let picked = |by: &[&str]| part.words.iter().any(|w| by.contains(&w.split([':', '=']).next().unwrap_or_default()));
    // Where it did not go well for another reason than its tests.
    if !sure && lines.iter().any(|line| line.contains("coverage") && (line.contains("not reached") || line.contains("not met") || line.contains("does not meet"))) {
        return Said::default();
    }
    match tool {
        Tool::Cargo if part.beside => Said::default(),
        Tool::Cargo => compiled(&lines),
        Tool::CargoTest => cargo_test(&lines, part, sight, sure),
        Tool::Nextest => nextest(&lines, whole),
        Tool::Pytest => pytest(&lines, whole),
        Tool::Unittest => unittest(&lines, whole),
        Tool::Jest => jest(&lines, whole),
        Tool::Vitest => vitest(&lines, sight),
        Tool::Playwright => playwright(&lines, sight, true),
        Tool::Mocha => mocha(&lines, sight),
        Tool::Bun => bun(&lines, sight),
        Tool::Deno => deno(&lines, whole),
        // It runs two kinds of tests, and may have been ended between them.
        Tool::Swift => swift(&lines, if part.limited && !sure { sight.min(Sight::End) } else { sight }, picked(&["--filter", "--skip"])),
        Tool::Xcode => xcode(&lines, whole, kind == Kind::Tests, picked(&["-only-testing", "-skip-testing"])),
        // It has no line of its own for all of them: one that was ended
        // from outside is not told from one that went well.
        Tool::Go => Some(go(&lines, sight)).filter(|said| sure || !part.limited || said.how == Some(Own::Failed)).unwrap_or_default(),
        Tool::Gradle | Tool::GradleTask => gradle(&lines, tool, &part.words, whole),
        Tool::Maven => ends(&lines, "BUILD SUCCESS", "BUILD FAILURE"),
        Tool::SwiftBuild => ends(&lines, "Build complete!", "error:"),
        Tool::Mypy => ends(&lines, "Success: no issues found", "Found "),
        Tool::Ruff => ends(&lines, "All checks passed!", "Found "),
        Tool::Tsc if lines.iter().any(|line| line.contains(": error TS") || line.starts_with("error TS") || number(line.strip_prefix("Found ").unwrap_or_default()).is_some_and(|(n, rest)| n > 0 && rest.starts_with("error"))) => only(Own::Failed),
        Tool::Pyright => match lines.iter().rev().find_map(|line| number(line).filter(|(_, rest)| rest.starts_with("error") && rest.contains("warning"))) {
            Some((0, _)) => only(Own::Passed),
            Some(_) => only(Own::Failed),
            None => Said::default(),
        },
        Tool::Eslint if lines.iter().any(|line| line.split_once("problem").filter(|(before, _)| before.starts_with('✖')).and_then(|(_, rest)| number(rest.split_once('(')?.1)).is_some_and(|(n, _)| n > 0)) => only(Own::Failed),
        Tool::Any if kind == Kind::Tests => any(&lines, part, sight, sure),
        Tool::Other if kind == Kind::Tests => silent(&lines, whole),
        Tool::Tsc | Tool::Eslint | Tool::Any | Tool::Other => Said::default(),
    }
}

/// One line at the end says how all of it went.
fn ends(lines: &[String], well: &str, badly: &str) -> Said {
    let bare = |line: &String| line.trim_start_matches("[INFO]").trim_start_matches("[ERROR]").trim().to_owned();
    match lines.iter().map(bare).rev().find(|line| line.starts_with(well) || line.starts_with(badly)) {
        Some(line) if line.starts_with(badly) => only(Own::Failed),
        Some(_) => only(Own::Passed),
        None => Said::default(),
    }
}

/// A line of cargo's own about something that went wrong.
fn error(line: &str) -> bool {
    line.starts_with("error:") || line.starts_with("error[")
}

fn compiled(lines: &[String]) -> Said {
    if lines.iter().any(|line| error(line)) {
        only(Own::Failed)
    } else if lines.iter().any(|line| line.starts_with("Finished ") && line.contains("target(s)")) {
        only(Own::Passed)
    } else {
        Said::default()
    }
}

/// Whether cargo was asked for tests of a name, which none may have.
fn named(words: &[String]) -> bool {
    const VALUED: [&str; 17] = ["-p", "--package", "--test", "--bin", "--example", "--bench", "--features", "-F", "--target", "--profile", "--manifest-path", "--exclude", "-j", "--jobs", "--color", "--target-dir", "--test-threads"];
    words.iter().enumerate().skip(2).any(|(n, w)| !w.starts_with(['-', '+']) && !VALUED.contains(&words[n - 1].as_str()))
}

/// `test result: ok. 42 passed; 0 failed; 3 ignored; 0 measured; 0 filtered
/// out; finished in 1.02s`, one for each program, added up.
fn cargo_test(lines: &[String], part: &Part, sight: Sight, sure: bool) -> Said {
    let mut count = Count::default();
    let (mut ran, mut bad, mut sieved) = (0, false, false);
    for line in lines.iter().filter_map(|line| line.strip_prefix("test result: ")) {
        let Some((how, rest)) = line.split_once(". ") else { continue };
        ran += 1;
        bad |= how == "FAILED";
        for (n, word) in rest.split(';').filter_map(number) {
            match word {
                "passed" => count.passed += n,
                "failed" => count.failed += n,
                "ignored" => count.skipped += n,
                "filtered out" => sieved |= n > 0,
                _ => {}
            }
        }
    }
    let whole = sight == Sight::Whole;
    if bad || count.failed > 0 {
        return count.said(whole);
    }
    if lines.iter().any(|line| error(line) && (line.contains("test failed") || line.contains("target failed") || line.contains("targets failed") || !part.beside && line.contains("could not compile"))) {
        return only(Own::Failed);
    }
    // A program that ended without its line is told of among the errors,
    // unless those were thrown away. All of them may have been ended from
    // outside without a word: then one began after the last of these lines,
    // where that is in sight.
    let begins = |line: &String| line.strip_prefix("running ").and_then(number).is_some_and(|(_, rest)| matches!(rest, "test" | "tests"));
    let begun = lines.iter().filter(|line| begins(line)).count();
    let open = lines.iter().rev().take_while(|line| !line.starts_with("test result: ")).any(|line| begins(line) || line.starts_with("Doc-tests ") || line.starts_with("Running ") && line.ends_with(')'));
    let least = if part.limited { Sight::End } else { Sight::Errors };
    let certain = sight >= least && !part.quiet && !open && !lines.iter().any(|line| error(line));
    if ran == 0 || !sure && !certain || whole && begun > ran {
        return Said::default();
    }
    if count.passed == 0 && !whole {
        // The last program had none. Others may have had some, unless a
        // name was asked for that no test has.
        return only(if sieved || named(&part.words) { Own::Unseen } else { Own::Passed });
    }
    count.said(whole)
}

/// `Summary [   0.012s] 43 tests run: 41 passed (1 slow), 1 failed, 1
/// skipped`.
fn nextest(lines: &[String], whole: bool) -> Said {
    if lines.iter().any(|line| line.starts_with("error: no tests to run")) {
        return only(Own::Empty);
    }
    let mut all = lines.iter().filter(|line| line.starts_with("Summary ["));
    let Some(rest) = all.next_back().and_then(|line| line.split_once(" run: ").or_else(|| line.split_once(" run:"))) else { return Said::default() };
    let (mut count, mut depth) = (Count::default(), 0);
    // Without what stands in brackets.
    let bare: String = rest
        .1
        .chars()
        .filter(|c| {
            depth += i32::from(*c == '(');
            let out = depth == 0;
            depth -= i32::from(*c == ')');
            out
        })
        .collect();
    for (n, word) in bare.split(',').filter_map(number) {
        match word {
            "passed" => count.passed = n,
            "skipped" => count.skipped = n,
            "failed" => count.failed = n,
            _ => count.vague |= n > 0,
        }
    }
    count.said(whole && all.next().is_none())
}

/// `1 failed, 41 passed, 3 skipped in 0.12s`, with or without its frame.
fn pytest(lines: &[String], whole: bool) -> Said {
    let read = |line: &String| {
        let line = line.trim_matches(['=', ' ']);
        let (before, after) = line.rsplit_once(" in ")?;
        if !time(after.split(' ').next()?) {
            return None;
        }
        if before == "no tests ran" {
            return Some(Count::default());
        }
        let mut count = Count::default();
        for (n, word) in list(before, ',')? {
            match word {
                "passed" => count.passed = n,
                "failed" => count.failed = n,
                "skipped" => count.skipped = n,
                "error" | "errors" => count.vague |= n > 0,
                "xfailed" | "xpassed" | "warning" | "warnings" | "deselected" | "rerun" | "reruns" | "subtests passed" => {}
                _ => return None,
            }
        }
        Some(count)
    };
    once(lines.iter().filter_map(read), whole)
}

/// What is said once alone has numbers; said more often, all of it counts.
fn once(mut all: impl Iterator<Item = Count>, whole: bool) -> Said {
    let Some(first) = all.next() else { return Said::default() };
    let mut said = first.said(whole);
    for next in all {
        let next = next.said(false);
        said = match (said.how, next.how) {
            (Some(Own::Failed), _) | (_, Some(Own::Failed)) => only(Own::Failed),
            (Some(Own::Passed), _) | (_, Some(Own::Passed)) => only(Own::Passed),
            _ => next,
        };
    }
    said
}

/// `Ran 42 tests in 0.012s`, then `OK (skipped=2)` or `FAILED (failures=1)`.
fn unittest(lines: &[String], whole: bool) -> Said {
    let mut counts = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some((n, rest)) = line.strip_prefix("Ran ").and_then(number) else { continue };
        if !rest.strip_prefix("tests in ").or_else(|| rest.strip_prefix("test in ")).is_some_and(time) {
            continue;
        }
        let Some(end) = lines[at + 1..].iter().find(|line| !line.is_empty()) else { continue };
        let within = |name: &str| end.split(['(', ',', ')']).find_map(|part| part.trim().strip_prefix(name)?.strip_prefix('=')?.parse::<u64>().ok()).unwrap_or(0);
        let skipped = within("skipped");
        if *end == "OK" || end.starts_with("OK (") || *end == "NO TESTS RAN" {
            counts.push(Count { passed: n.saturating_sub(skipped), skipped, ..Count::default() });
        } else if end == "FAILED (failures=1)" {
            counts.push(Count { passed: n.saturating_sub(1), failed: 1, ..Count::default() });
        } else if end.starts_with("FAILED (") {
            // Parts of one test are counted each.
            counts.push(Count { vague: true, ..Count::default() });
        }
    }
    once(counts.into_iter(), whole)
}

/// `Tests:       1 failed, 41 passed, 42 total`, and of the files `Test
/// Suites: …`, which fail without a test of theirs.
fn jest(lines: &[String], whole: bool) -> Said {
    if lines.iter().any(|line| line.starts_with("No tests found, exiting with code")) {
        return only(Own::Empty);
    }
    let of = |name: &str| -> Vec<Count> {
        lines
            .iter()
            .filter_map(|line| {
                let mut count = Count::default();
                for (n, word) in list(line.strip_prefix(name)?, ',')? {
                    match word {
                        "passed" => count.passed = n,
                        "failed" => count.failed = n,
                        "skipped" => count.skipped = n,
                        _ => {}
                    }
                }
                Some(count)
            })
            .collect()
    };
    let (tests, files) = (of("Tests:"), of("Test Suites:"));
    let broken = files.iter().any(|count| count.failed > 0);
    match tests.as_slice() {
        [] if broken => only(Own::Failed),
        all if all.iter().any(|count| count.failed > 0) => once(tests.into_iter(), whole),
        _ if broken => only(Own::Failed),
        // Of the files nothing is in sight: one may have failed.
        _ if files.len() < tests.len() || tests.is_empty() => Said::default(),
        _ => once(tests.into_iter(), whole),
    }
}

/// `Tests  1 failed | 41 passed (42)`, and of the files `Test Files  …`.
fn vitest(lines: &[String], sight: Sight) -> Said {
    let whole = sight == Sight::Whole;
    if lines.iter().any(|line| line.starts_with("No test files found, exiting with code")) {
        return only(Own::Empty);
    }
    let of = |name: &str| -> Vec<Count> {
        lines
            .iter()
            .filter_map(|line| {
                let rest = line.strip_prefix(name)?.trim();
                if rest == "no tests" {
                    return Some(Count::default());
                }
                let mut count = Count::default();
                for (n, word) in list(rest.split(" (").next()?, '|')? {
                    match word {
                        "passed" => count.passed = n,
                        "failed" => count.failed = n,
                        "skipped" => count.skipped = n,
                        _ => {}
                    }
                }
                Some(count)
            })
            .collect()
    };
    let (tests, files) = (of("Tests  "), of("Test Files  "));
    let broken = files.iter().any(|count| count.failed > 0) || lines.iter().any(|line| line.starts_with("Errors  ") || line.starts_with("Type Errors  ") && !line.ends_with("no errors"));
    match tests.as_slice() {
        [] if broken && !files.is_empty() => only(Own::Failed),
        all if all.iter().any(|count| count.failed > 0) => once(tests.into_iter(), whole),
        [] => Said::default(),
        _ if broken => only(Own::Failed),
        // What went wrong beside the tests stands under them.
        _ if files.len() < tests.len() || sight < Sight::End => Said::default(),
        _ => once(tests.into_iter(), whole),
    }
}

/// `41 passed (3.2s)`, the last of a block in which what failed, was
/// skipped or passed only later stands before it.
fn playwright(lines: &[String], sight: Sight, own: bool) -> Said {
    if own && lines.iter().any(|line| line == "Error: No tests found") {
        return only(Own::Empty);
    }
    let whole = sight == Sight::Whole;
    let last = |line: &String| number(line).and_then(|(n, rest)| rest.strip_prefix("passed ").filter(|took| took.starts_with('(') && time(took)).map(|_| n));
    let ends: Vec<(usize, u64)> = lines.iter().enumerate().filter_map(|(at, line)| Some((at, last(line)?))).collect();
    let word = |line: &str, all: &[&str]| number(line).filter(|(_, rest)| all.contains(rest)).map(|(n, _)| n);
    let bad = lines.iter().filter_map(|line| word(line, &["failed", "interrupted"])).sum::<u64>();
    if ends.is_empty() {
        return if own && bad > 0 { Count { failed: bad, ..Count::default() }.said(whole) } else { Said::default() };
    }
    let (at, passed) = ends[ends.len() - 1];
    let skipped = lines[..at].iter().filter_map(|line| word(line, &["skipped"])).sum();
    let count = Count { passed, failed: bad, skipped, vague: false };
    if bad > 0 {
        return count.said(whole && ends.len() == 1);
    }
    // Up to the empty line before the block, or it is not all in sight.
    let above = lines[..at].iter().rev().find(|line| word(line, &["skipped", "flaky", "did not run"]).is_none() && !line.starts_with('['));
    if whole || sight == Sight::End && above.is_some_and(String::is_empty) { count.said(whole && ends.len() == 1) } else { Said::default() }
}

/// `42 passing (15ms)`, then `3 pending`, then `1 failing`.
fn mocha(lines: &[String], sight: Sight) -> Said {
    let of = |word: &str| -> Vec<u64> { lines.iter().filter_map(|line| number(line).filter(|(_, rest)| *rest == word || rest.strip_prefix(word).is_some_and(|took| took.starts_with(" (") && time(took.trim()))).map(|(n, _)| n)).collect() };
    let (passed, failed, skipped) = (of("passing"), of("failing"), of("pending"));
    if passed.is_empty() && failed.is_empty() || failed.is_empty() && sight < Sight::End {
        return Said::default();
    }
    let alone = passed.len() <= 1 && failed.len() <= 1;
    Count { passed: passed.iter().sum(), failed: failed.iter().sum(), skipped: skipped.iter().sum(), vague: false }.said(sight == Sight::Whole && alone)
}

/// `42 pass`, `3 skip`, `1 fail`, each a line.
fn bun(lines: &[String], sight: Sight) -> Said {
    let whole = sight == Sight::Whole;
    if lines.iter().any(|line| line.contains("did not match any test files")) {
        return only(Own::Empty);
    }
    let of = |word: &str| lines.iter().rev().find_map(|line| number(line).filter(|(_, rest)| *rest == word).map(|(n, _)| n));
    let failed = of("fail");
    if of("error").or(of("errors")).unwrap_or(0) > 0 && failed.is_some() {
        return only(Own::Failed);
    }
    match (of("pass"), failed) {
        (passed, Some(failed @ 1..)) => Count { passed: passed.unwrap_or(0), failed, skipped: of("skip").unwrap_or(0), vague: false }.said(whole && passed.is_some()),
        (Some(passed), Some(0)) if sight >= Sight::End => Count { passed, skipped: of("skip").unwrap_or(0), ..Count::default() }.said(whole),
        _ => Said::default(),
    }
}

/// `ok | 42 passed (3 steps) | 0 failed | 2 ignored (15ms)`.
fn deno(lines: &[String], whole: bool) -> Said {
    if lines.iter().any(|line| line.starts_with("error: No test modules found")) {
        return only(Own::Empty);
    }
    let read = |line: &String| {
        let rest = line.strip_prefix("ok | ").or_else(|| line.strip_prefix("FAILED | "))?;
        let mut count = Count::default();
        for (n, word) in rest.split('|').filter_map(number) {
            match word.split(" (").next() {
                Some("passed") => count.passed = n,
                Some("failed") => count.failed = n,
                Some("ignored") => count.skipped = n,
                _ => {}
            }
        }
        // One whose module did not load failed without a test of its own.
        count.vague = line.starts_with("FAILED") && count.failed == 0;
        rest.contains("passed").then_some(count)
    };
    once(lines.iter().filter_map(read), whole)
}

/// XCTest's `Executed 42 tests, with 0 failures (0 unexpected) in …` after
/// the line of all or the chosen tests, and Swift Testing's `Test run with 42
/// tests in 3 suites passed after …`. Both run, one after the other.
fn apple(lines: &[String]) -> (Vec<Count>, Vec<Count>) {
    let all = |line: &String| line.starts_with("Test Suite 'All tests' ") || line.starts_with("Test Suite 'Selected tests' ");
    let executed = |line: &String| {
        let (n, rest) = number(line.strip_prefix("Executed ")?)?;
        let rest = rest.strip_prefix("tests, with ").or_else(|| rest.strip_prefix("test, with "))?;
        let (skipped, rest) = match rest.split_once(" and ") {
            Some((skipped, rest)) => (number(skipped)?.0, rest),
            None => (0, rest),
        };
        let (failures, word) = number(rest)?;
        // It counts what was found wrong, of which one test may have more.
        word.starts_with("failure").then_some(Count { passed: n.saturating_sub(skipped), skipped, failed: 0, vague: failures > 0 })
    };
    let first = lines.windows(2).filter(|two| all(&two[0])).filter_map(|two| executed(&two[1])).collect();
    let second = lines
        .iter()
        .filter_map(|line| {
            let (n, rest) = number(line.split_once("Test run with ")?.1)?;
            let how = rest.strip_prefix("tests ").or_else(|| rest.strip_prefix("test "))?;
            let how = if let Some(rest) = how.strip_prefix("in ") { rest.split_once(' ')?.1.split_once(' ')?.1 } else { how };
            (how.starts_with("passed after ") || how.starts_with("failed after ")).then_some(Count { passed: n, vague: how.starts_with("failed"), ..Count::default() })
        })
        .collect();
    (first, second)
}

fn together(first: &[Count], second: &[Count], whole: bool) -> Said {
    let sum = first.iter().chain(second).fold(Count::default(), |sum, one| Count { passed: sum.passed + one.passed, failed: 0, skipped: sum.skipped + one.skipped, vague: sum.vague || one.vague });
    sum.said(whole && first.len() <= 1 && second.len() <= 1)
}

/// Whether none ran by any of these numbers, where there are some.
fn all_none(first: &[Count], second: &[Count]) -> bool {
    first.len() + second.len() > 0 && first.iter().chain(second).all(|count| count.passed == 0)
}

/// `picked` where some were asked for by a name, which none may have.
fn swift(lines: &[String], sight: Sight, picked: bool) -> Said {
    let (first, second) = apple(lines);
    if first.iter().chain(&second).any(|count| count.vague) {
        return only(Own::Failed);
    }
    let whole = sight == Sight::Whole;
    if picked && !whole && all_none(&first, &second) {
        return none(false);
    }
    // The one that ran first may have failed out of sight.
    if first.is_empty() && second.is_empty() || !whole && (first.is_empty() || second.is_empty() || sight < Sight::End) {
        return if lines.iter().any(|line| line.starts_with("error:")) { only(Own::Failed) } else { Said::default() };
    }
    together(&first, &second, whole)
}

/// Its own line at the end, `** TEST SUCCEEDED **`, and how many by the
/// lines of the tests.
fn xcode(lines: &[String], whole: bool, tests: bool, picked: bool) -> Said {
    let own = lines.iter().rev().find(|line| line.starts_with("** ") && (line.ends_with(" SUCCEEDED **") || line.ends_with(" FAILED **")));
    match own {
        None => Said::default(),
        Some(line) if line.ends_with(" FAILED **") => only(Own::Failed),
        Some(line) if tests && line.contains("TEST") && !line.contains("TEST BUILD") => {
            let (first, second) = apple(lines);
            match whole && first.len() + second.len() > 0 && first.len() <= 1 && second.len() <= 1 {
                _ if (whole || picked) && all_none(&first, &second) => none(whole),
                true => together(&first, &second, true),
                false => only(Own::Passed),
            }
        }
        Some(line) if tests && line.contains("BUILD") && !line.contains("TEST") => Said::default(),
        Some(_) => only(Own::Passed),
    }
}

/// `ok`, the package and how long it took, in a line for each package, and
/// `FAIL` at the end where one failed. It counts packages, not tests.
fn go(lines: &[String], sight: Sight) -> Said {
    if lines.iter().any(|line| line == "FAIL" || line.starts_with("FAIL\t") || line.starts_with("--- FAIL: ")) {
        return only(Own::Failed);
    }
    let empty = |line: &String| line.contains("[no tests to run]") || line.contains("[no test files]");
    if lines.iter().any(|line| line.starts_with("ok ") && line.contains('\t') && !empty(line)) {
        // Of the others some may have failed out of sight.
        if sight < Sight::End { Said::default() } else { only(Own::Passed) }
    } else if lines.iter().any(empty) {
        none(sight == Sight::Whole)
    } else {
        Said::default()
    }
}

/// `BUILD SUCCESSFUL in 3s` for all its tasks; which of them failed says a
/// line of its own, `> Task :app:testDebugUnitTest FAILED`.
fn gradle(lines: &[String], tool: Tool, words: &[String], whole: bool) -> Said {
    let task = |line: &String| line.strip_prefix("> Task ").map(|rest| rest.split(' ').next().unwrap_or_default().rsplit(':').next().unwrap_or_default().to_owned());
    let tests = |name: &str| name == "test" || name.ends_with("Test") || name.ends_with("Tests");
    let own = lines.iter().rev().find(|line| line.starts_with("BUILD SUCCESSFUL") || line.starts_with("BUILD FAILED"));
    let Some(own) = own else { return Said::default() };
    if own.starts_with("BUILD FAILED") {
        // Of several tasks the one it names; of one alone whatever it says.
        let asked = words.get(1).map(|w| w.rsplit(':').next().unwrap_or(w)).unwrap_or_default();
        let builds = asked.starts_with("assemble") || asked == "build";
        let its = lines.iter().filter(|line| line.ends_with(" FAILED")).filter_map(task).any(|failed| failed == asked || builds && !tests(&failed));
        return if its || tool == Tool::Gradle { only(Own::Failed) } else { Said::default() };
    }
    let mut ran = lines.iter().filter(|line| task(line).is_some_and(|name| tests(&name))).peekable();
    let asks = words.iter().skip(1).any(|w| tests(w.rsplit(':').next().unwrap_or(w)));
    if asks && ran.peek().is_some() && ran.all(|line| line.ends_with(" NO-SOURCE")) { none(whole) } else { only(Own::Passed) }
}

/// Those whose exit status says how they ended call it well, too, where no
/// test ran, and have a line for that: RSpec, CTest, .NET, Node and PHPUnit.
fn silent(lines: &[String], whole: bool) -> Said {
    // .NET says it of each project.
    let ran = lines.iter().any(|line| line.starts_with("Passed!  - ") || line == "Test Run Successful.");
    let says = |line: &String| matches!(line.as_str(), "0 examples, 0 failures" | "No tests were found!!!" | "\u{2139} tests 0" | "# tests 0" | "No tests executed!") || line.starts_with("No test matches the given testcase filter");
    if !ran && lines.iter().any(says) { none(whole) } else { Said::default() }
}

/// Whether what a command printed that is no test itself tells of tests all
/// the same, as those that a hook of Git's runs.
pub fn of_tests(text: &str) -> bool {
    let part = super::line::own("", Kind::Tests, super::line::End::With(0), "", "");
    let lines = plain(text);
    any(&lines, &part, Sight::Whole, true).how.or(go(&lines, Sight::Whole).how).is_some()
}

/// Whether what a line says itself, with `echo` or `printf`, may be taken for
/// a word of the tool `of` beside it, of whose own this much is in sight. That
/// something failed is true whoever says it.
pub fn echoes(words: &[String], of: Tool, sight: Sight) -> bool {
    let Some(("echo" | "printf", rest)) = words.split_first().map(|(first, rest)| (first.as_str(), rest)) else { return false };
    let all = rest.join(" ").replace("\\n", "\n").replace("\\t", "\t");
    all.lines().chain(rest.iter().map(String::as_str)).any(|line| {
        let line = line.trim().trim_matches(['=', ' ']);
        let counts = |name: &&str| line.strip_prefix(*name).is_some_and(|rest| rest.contains(|c: char| c.is_ascii_digit()));
        number(line).is_some_and(|(_, rest)| ["pass", "fail", "skip", "pending", "error"].iter().any(|word| rest.starts_with(word)))
            || ["Tests:", "Tests  ", "Test Suites:", "Test Files  ", "Ran ", "Executed ", "Test run with "].iter().any(counts)
            || ["test result: ", "Summary [", "ok | ", "BUILD SUCCESS", "Build complete!", "Success: no issues", "All checks passed!"].iter().any(|own| line.starts_with(own))
            || line.starts_with("ok ") && line.contains('\t')
            || line.starts_with("Finished ") && line.contains("target(s)")
            || line.starts_with("** ") && line.ends_with(" SUCCEEDED **")
            // unittest's own stands under how many it ran.
            || matches!(of, Tool::Unittest | Tool::Any) && sight < Sight::Whole && (line == "OK" || line.starts_with("OK ("))
    })
}

/// Whether these words run a recipe, or a script of a package. Such a one goes
/// no further once one of its tools failed, and most say so at their end; a
/// script of a shell's goes on without a word, and so does what runs the
/// scripts of several packages.
fn stops(words: &[String]) -> bool {
    const GOES_ON: [&str; 11] = ["-s", "--silent", "--workspaces", "-ws", "workspaces", "-k", "--keep-going", "--no-bail", "-r", "--recursive", "--parallel"];
    let own: Vec<&str> = words.iter().map(String::as_str).take_while(|w| *w != "--").collect();
    let packages = own.iter().filter(|w| **w == "-w" || w.starts_with("--workspace")).count();
    matches!(own.first().and_then(|w| w.rsplit('/').next()), Some("npm" | "pnpm" | "yarn" | "bun" | "make" | "gmake" | "just")) && packages < 2 && !own.iter().any(|w| GOES_ON.contains(w))
}

/// A script of the project's: whichever tools it runs say how those went.
fn any(lines: &[String], part: &Part, sight: Sight, sure: bool) -> Said {
    let whole = sight == Sight::Whole;
    // `make` found a file that is called as its target is, and ran nothing.
    let nothing = |line: &String| line.trim_start_matches('g').starts_with("make: ") && (line.ends_with(" is up to date.") || line.contains(": Nothing to be done for "));
    if lines.iter().any(nothing) && lines.iter().all(|line| line.is_empty() || nothing(line)) {
        return only(Own::Empty);
    }
    // Whoever ran it says that it did not end well, whatever the tests say.
    let given_up = lines.iter().any(|line| line.starts_with("npm ERR!") || line.starts_with("npm error") || line.contains("ELIFECYCLE") || line.starts_with("error Command failed") || line.starts_with("make: ***") || line.starts_with("error: Recipe ") || line.starts_with("error: script "));
    let all = [
        cargo_test(lines, part, sight, sure),
        nextest(lines, whole),
        pytest(lines, whole),
        unittest(lines, whole),
        jest(lines, whole),
        vitest(lines, sight),
        playwright(lines, sight, false),
        mocha(lines, sight),
        bun(lines, sight),
        deno(lines, whole),
        swift(lines, sight, false),
        xcode(lines, whole, true, false),
        silent(lines, false),
    ];
    let told: Vec<Said> = all.into_iter().filter(|said| said.how.is_some()).collect();
    let is = |how: Own| told.iter().any(|one| one.how == Some(how));
    let said = match told.as_slice() {
        [] => Said::default(),
        _ if is(Own::Failed) && told.len() > 1 => only(Own::Failed),
        _ if given_up && !is(Own::Failed) => Said::default(),
        [one] => *one,
        _ if is(Own::Passed) => only(Own::Passed),
        _ => none(is(Own::Empty)),
    };
    match said.how {
        Some(Own::Failed) => said,
        // Another of its tools may have run some.
        Some(Own::Empty) if !whole => none(false),
        // One before the last may have failed, and one may be still to come.
        Some(Own::Passed) if !sure && (part.limited || !whole && !stops(&part.words)) => Said::default(),
        _ => said,
    }
}
