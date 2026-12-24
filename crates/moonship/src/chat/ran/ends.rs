//! What the last lines of a tool say of how it ended: read whole lines only,
//! as each of them prints them, and only in what that tool printed.
//!
//! A line that says something failed is taken at its word. One that says all
//! went well is taken only where nothing out of sight could say otherwise: a
//! tool may print it and still have failed before, or after.

use super::line::{Among, End, Kind, Part, Sight};
use super::wording::{Fails, at_its_end, ends_of, fails, gave_up, none_ran, not_there, refused, refuses_any, sums, titled};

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
    Dotnet,
    Ctest,
    Rspec,
    Minitest,
    Phpunit,
    /// What Laravel and Pest say over PHPUnit's own numbers.
    Pest,
    Mix,
    Node,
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
    /// Of two that have none in common.
    fn and(self, other: Count) -> Count {
        Count { passed: self.passed + other.passed, failed: self.failed + other.failed, skipped: self.skipped + other.skipped, vague: self.vague || other.vague }
    }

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
/// around it, and one empty line for several; what a line writes over itself
/// is a line of its own.
pub fn plain(text: &str) -> Vec<String> {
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
    let mut lines: Vec<String> = out.lines().map(|line| line.trim().to_owned()).collect();
    lines.dedup_by(|next, line| next.is_empty() && line.is_empty());
    lines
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
    lines.iter().any(|line| line.starts_with("<persisted-output>") || line.starts_with("Output too large (") || line.starts_with(['.', '…', '[', '<', '-']) && line.contains("truncated") || marks_a_cut(line))
}

/// Whether what an agent puts where it left something out stands in a line,
/// wherever that is: `…21371 chars truncated…`, `[omitted 120 of 400 lines]`.
fn marks_a_cut(line: &str) -> bool {
    if !line.contains("truncated") && !line.contains("omitted") {
        return false;
    }
    let words: Vec<&str> = line.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let gone = |word: &str| matches!(word, "truncated" | "omitted");
    let many = |words: &[&str]| words.len() > 1 && words[0].bytes().all(|b| b.is_ascii_digit()) && matches!(words[1], "chars" | "characters" | "tokens" | "lines" | "bytes");
    (0..words.len()).filter(|at| gone(words[*at])).any(|at| at > 1 && many(&words[at - 2..]) || many(&words[at + 1..]) || words.get(at + 2) == Some(&"of") && many(&words[at + 3..]))
}

/// What is in sight of a text its agent may have cut: Pi keeps the end.
fn in_sight(lines: &[String], sight: Sight) -> Sight {
    if cut_inside(lines) {
        sight.min(Sight::Some)
    } else if lines.iter().rev().filter(|line| !line.is_empty()).take(2).any(|line| line.starts_with("[Showing l")) {
        sight.min(Sight::End)
    } else {
        sight
    }
}

/// Whether a run that did not go well, or of which nobody says how it went,
/// came to run at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Began {
    Yes,
    No,
    /// None of its tests did, but something else of the script may have.
    Partly,
}

/// Whether a run ran at all. Where its tool, or any that a script of the
/// project's runs, tells of tests, some did, whatever else was not there;
/// `gone` where its own exit status says that something was not.
pub fn began(part: &Part, lines: &[String], gone: bool) -> Began {
    let script = matches!(part.check, Some((_, Tool::Any)));
    // A script that has begun may ask for another that is not there.
    let within = script && lines.iter().any(|line| line.starts_with("> ") || line.starts_with("$ "));
    let needs = |says: &str| says.split([':', ' ', '\'', '"', '`', '‘', '’']).any(|word| !word.is_empty() && part.needs.iter().any(|need| need == word));
    let never = !within && refused(lines, &part.needs) || lines.iter().filter_map(|line| not_there(line, &[])).any(needs);
    // That is its last word then, but for what those say that ran it.
    let last = lines.iter().rev().find(|line| !line.is_empty() && !gave_up(line));
    let partly = gone || last.is_some_and(|line| not_there(line, &part.needs).is_some() || refuses_any(line)) || lines.iter().any(|line| gave_up(line) && refuses_any(line));
    if !(never || partly) || tells(lines) || lines.iter().any(|line| line.starts_with("> Task ") || line.contains("Tests run: ")) {
        return Began::Yes;
    }
    match never {
        false if script => Began::Partly,
        false if !gone => Began::Yes,
        _ => Began::No,
    }
}

/// What a run printed, as its own tool words its end. `sure` where its exit
/// status says that it went well: then only the numbers are asked for.
pub fn said(part: &Part, lines: &[String], sure: bool) -> Said {
    let Some((kind, tool)) = part.check else { return Said::default() };
    let sight = in_sight(lines, part.sight);
    if sight == Sight::Nothing || lines.iter().all(String::is_empty) {
        return Said::default();
    }
    if part.among != Among::Own {
        return among(part, tool, lines, sight, sure);
    }
    // The last lines of some hold the numbers of all of it.
    let sight = if sight == Sight::End && sums(tool) { Sight::Whole } else { sight };
    let whole = sight == Sight::Whole;
    // Held to some of a name, by one of these options.
    let picked = |by: &[&str]| part.words.iter().any(|w| by.contains(&w.split([':', '=']).next().unwrap_or_default()));
    // Where it did not go well for another reason than its tests.
    if !sure && lines.iter().any(|line| short_of_coverage(line)) {
        return Said::default();
    }
    match tool {
        Tool::Cargo if part.beside => Said::default(),
        Tool::Cargo => compiled(lines),
        Tool::CargoTest => cargo_test(lines, part, sight, sure),
        Tool::Nextest => nextest(lines, whole),
        Tool::Pytest => pytest(lines, whole),
        Tool::Unittest => unittest(lines, whole),
        Tool::Jest => jest(lines, whole),
        Tool::Vitest => vitest(lines, sight),
        Tool::Playwright => playwright(lines, sight, true),
        Tool::Mocha => mocha(lines, sight),
        Tool::Bun => bun(lines, sight),
        Tool::Deno => deno(lines, whole),
        // It runs two kinds of tests, and may have been ended between them.
        Tool::Swift => swift(lines, if part.limited && !sure { sight.min(Sight::End) } else { sight }, picked(&["--filter", "--skip"]), true),
        Tool::Xcode => xcode(lines, whole, kind == Kind::Tests, picked(&["-only-testing", "-skip-testing"])),
        // It has no line of its own for all of them: one that was ended
        // from outside is not told from one that went well.
        Tool::Go => Some(go(lines, sight, true)).filter(|said| sure || !part.limited || said.how == Some(Own::Failed)).unwrap_or_default(),
        Tool::Gradle | Tool::GradleTask => gradle(lines, tool, &part.words, whole),
        Tool::Maven if kind == Kind::Tests => maven(lines, whole),
        Tool::Maven => ends(lines, "BUILD SUCCESS", "BUILD FAILURE"),
        Tool::SwiftBuild => ends(lines, "Build complete!", "error:"),
        Tool::Mypy => ends(lines, "Success: no issues found", "Found "),
        Tool::Ruff => ends(lines, "All checks passed!", "Found "),
        Tool::Tsc if lines.iter().any(|line| line.contains(": error TS") || line.starts_with("error TS") || number(line.strip_prefix("Found ").unwrap_or_default()).is_some_and(|(n, rest)| n > 0 && rest.starts_with("error"))) => only(Own::Failed),
        Tool::Pyright => match lines.iter().rev().find_map(|line| number(line).filter(|(_, rest)| rest.starts_with("error") && rest.contains("warning"))) {
            Some((0, _)) => only(Own::Passed),
            Some(_) => only(Own::Failed),
            None => Said::default(),
        },
        Tool::Eslint if lines.iter().any(|line| line.split_once("problem").filter(|(before, _)| before.starts_with('✖')).and_then(|(_, rest)| number(rest.split_once('(')?.1)).is_some_and(|(n, _)| n > 0)) => only(Own::Failed),
        Tool::Dotnet => dotnet(lines, sight, true),
        Tool::Ctest => ctest(lines, whole),
        Tool::Rspec | Tool::Minitest | Tool::Mix => counted(lines, tool, whole),
        Tool::Phpunit => phpunit(lines, whole),
        Tool::Pest => pest(lines, whole),
        Tool::Node => node(lines, whole),
        Tool::Any if kind == Kind::Tests => any(lines, part, sight, sure),
        Tool::Tsc | Tool::Eslint | Tool::Any | Tool::Other => Said::default(),
    }
}

/// What it says where the words of others stand among its own, `sight` of
/// them all.
fn among(part: &Part, tool: Tool, lines: &[String], sight: Sight, sure: bool) -> Said {
    // As if these were its own alone.
    let own = |lines: &[String], sight: Sight| {
        let mut own = part.clone();
        (own.among, own.sight) = (Among::Own, sight);
        said(&own, lines, sure)
    };
    let all = own(lines, sight);
    // It ran after all the others, and what it said is the end of this: as far
    // as that surely is its own, where only so many of its lines are in sight.
    // An empty one of them at the end may be gone.
    let last = || {
        if sight < Sight::End || part.quiet {
            return None;
        }
        let its = |at: &usize| part.rows.is_none_or(|rows| lines.len() - at < rows);
        if tool == Tool::Any {
            return titled(lines, &part.words).filter(its).map(|at| own(&lines[at..], Sight::Whole));
        }
        let at = at_its_end(lines).filter(|(_, its)| *its == tool).map(|(at, _)| at).filter(its)?;
        let end = own(&lines[at..], Sight::End);
        // Go says a line of each folder, and has no word for all of them.
        if tool == Tool::Go && lines.iter().rev().find(|line| !line.is_empty()).is_some_and(|line| no_tests(line)) {
            return None;
        }
        match (end.how, all.how) {
            // That of cargo goes another way than the rest it prints.
            (Some(Own::Failed), _) if part.both || tool != Tool::CargoTest => Some(end),
            (Some(Own::Passed), Some(Own::Passed)) => Some(end),
            _ => None,
        }
    };
    let told = match part.among {
        // Whatever it said is among these lines, and none tells of a test.
        Among::Last | Among::Runs(..) if all.how == Some(Own::Empty) => Some(all),
        Among::Last => last(),
        Among::Runs(nth, of) => {
            let ends = ends_of(lines, tool);
            if ends.len() == of {
                Some(own(&lines[if nth == 0 { 0 } else { ends[nth - 1] }..ends[nth]], Sight::End))
            } else if all_well(part, tool, lines, all.how, of) {
                Some(only(Own::Passed))
            } else if nth + 1 == of {
                last()
            } else {
                None
            }
        }
        Among::Own | Among::Others => None,
    };
    match told {
        Some(said) => said,
        // It may be another that says so, but nobody says that any ran.
        None if sure && matches!(all.how, Some(Own::Empty | Own::Unseen)) => only(Own::Unseen),
        None => Said::default(),
    }
}

/// Whether `of` runs of cargo or of go in one line all went well, `how` being
/// what their words say taken as one: each that did not says so at its end,
/// and none does.
fn all_well(part: &Part, tool: Tool, lines: &[String], how: Option<Own>, of: usize) -> bool {
    let many = |is: &dyn Fn(&&String) -> bool| lines.iter().filter(is).count() >= of;
    if part.quiet || part.limited {
        return false;
    }
    match tool {
        // One in which none had the name asked for may be all of a run.
        Tool::CargoTest => {
            let mut open = false;
            let closed = lines.iter().all(|line| {
                let was = open;
                open = begins(line) || open && !line.starts_with("test result: ");
                !(was && begins(line))
            });
            how == Some(Own::Passed) && closed && many(&|line| line.starts_with("test result: ")) && !lines.iter().any(|line| line.starts_with("test result: ok. 0 passed") && !line.contains("; 0 filtered out"))
        }
        Tool::Go => how == Some(Own::Passed) && many(&|line| line.starts_with("ok ") && line.contains('\t')) && !lines.iter().any(|line| no_tests(line)),
        Tool::Cargo => compiled(lines).how == Some(Own::Passed) && many(&|line| finished(line)),
        _ => false,
    }
}

/// Whether a line says that the tests reached too little of the code: pytest's
/// `FAIL Required test coverage of 90% not reached`, Jest's `coverage threshold
/// for lines (90%) not met`, Vitest's `ERROR: Coverage for lines (45%) does not
/// meet global threshold (90%)`, SimpleCov's `Line coverage (45.00%) is below
/// the expected minimum coverage (90.00%)`.
fn short_of_coverage(line: &str) -> bool {
    line.to_ascii_lowercase().contains("coverage") && ["not reached", "not met", "does not meet", "below the expected minimum"].iter().any(|short| line.contains(short))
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

fn finished(line: &str) -> bool {
    line.starts_with("Finished ") && line.contains("target(s)")
}

fn compiled(lines: &[String]) -> Said {
    if lines.iter().any(|line| error(line)) {
        only(Own::Failed)
    } else if lines.iter().any(|line| finished(line)) {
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

/// Where one of cargo's programs begins with its tests: `running 42 tests`.
fn begins(line: &str) -> bool {
    line.strip_prefix("running ").and_then(number).is_some_and(|(_, rest)| matches!(rest, "test" | "tests"))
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
    // Which program it was that failed, or did not end by itself.
    let failed = |line: &String| error(line) && (line.contains("test failed") || line.contains("target failed") || line.contains("targets failed") || !part.beside && line.contains("could not compile"));
    if lines.iter().any(|line| failed(line) || !sure && line.starts_with("process didn't exit successfully: ")) {
        return only(Own::Failed);
    }
    // A program that ended without its line is told of among the errors,
    // unless those were thrown away. All of them may have been ended from
    // outside without a word: then one began after the last of these lines,
    // where that is in sight.
    let begun = lines.iter().filter(|line| begins(line)).count();
    let open = lines.iter().rev().take_while(|line| !line.starts_with("test result: ")).any(|line| begins(line) || line.starts_with("Doc-tests ") || line.starts_with("Running ") && line.ends_with(')'));
    let least = if part.limited { Sight::End } else { Sight::Errors };
    let certain = sight >= least && !part.quiet && !open && !lines.iter().any(|line| error(line));
    if whole && begun > ran {
        // One of its tests ended the program: cargo calls it well where that
        // was with 0.
        return if sure { only(Own::Unseen) } else { Said::default() };
    }
    if ran == 0 || !sure && !certain {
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
    if none_ran(lines, Tool::Nextest) {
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
                "error" | "errors" | "subtests failed" => count.vague |= n > 0,
                "xfailed" | "xpassed" | "warning" | "warnings" | "deselected" | "rerun" | "reruns" | "subtests passed" | "subtests skipped" => {}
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
/// Suites: …`, which fail without a test of theirs. Laravel's line begins so,
/// too, and has no total.
fn jest(lines: &[String], whole: bool) -> Said {
    if none_ran(lines, Tool::Jest) {
        return only(Own::Empty);
    }
    let of = |name: &str| -> Vec<Count> {
        lines
            .iter()
            .filter_map(|line| {
                let mut count = Count::default();
                for (n, word) in list(line.strip_prefix(name).filter(|rest| rest.ends_with(" total"))?, ',')? {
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
    if none_ran(lines, Tool::Vitest) {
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
    let broken = files.iter().any(|count| count.failed > 0) || lines.iter().any(|line| line.starts_with("Errors  ") || line.starts_with("Leaks  ") || line.starts_with("Type Errors  ") && !line.ends_with("no errors"));
    match tests.as_slice() {
        [] if broken && !files.is_empty() => only(Own::Failed),
        all if all.iter().any(|count| count.failed > 0) => once(tests.into_iter(), whole),
        [] => Said::default(),
        _ if broken => only(Own::Failed),
        // What went wrong beside the tests stands under them.
        _ if files.len() < tests.len() || sight < Sight::Errors => Said::default(),
        _ => once(tests.into_iter(), whole),
    }
}

/// `41 passed (3.2s)`, the last of a block in which what failed, was
/// skipped or passed only later stands before it. What failed beside the
/// tests, as the server they need, stands under it.
fn playwright(lines: &[String], sight: Sight, own: bool) -> Said {
    if own && none_ran(lines, Tool::Playwright) {
        return only(Own::Empty);
    }
    let whole = sight == Sight::Whole;
    let last = |line: &String| number(line).and_then(|(n, rest)| rest.strip_prefix("passed ").filter(|took| took.starts_with('(') && time(took)).map(|_| n));
    let ends: Vec<(usize, u64)> = lines.iter().enumerate().filter_map(|(at, line)| Some((at, last(line)?))).collect();
    let word = |line: &str, all: &[&str]| number(line).filter(|(_, rest)| all.contains(rest)).map(|(n, _)| n);
    let bad = lines.iter().filter_map(|line| word(line, &["failed", "interrupted"])).sum::<u64>();
    if (own || !ends.is_empty()) && lines.iter().any(|line| number(line).is_some_and(|(_, rest)| rest.starts_with("error was not a part of any test") || rest.starts_with("errors were not a part of any test"))) {
        return only(Own::Failed);
    }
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
    if none_ran(lines, Tool::Bun) {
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
    if none_ran(lines, Tool::Deno) {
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
            // A sign of its own stands before it.
            let (before, rest) = line.split_once("Test run with ")?;
            let (n, rest) = number(rest).filter(|_| !before.contains(|c: char| c.is_alphanumeric()))?;
            let how = rest.strip_prefix("tests ").or_else(|| rest.strip_prefix("test "))?;
            let how = if let Some(rest) = how.strip_prefix("in ") { rest.split_once(' ')?.1.split_once(' ')?.1 } else { how };
            (how.starts_with("passed after ") || how.starts_with("failed after ")).then_some(Count { passed: n, vague: how.starts_with("failed"), ..Count::default() })
        })
        .collect();
    (first, second)
}

fn together(first: &[Count], second: &[Count], whole: bool) -> Said {
    let sum = first.iter().chain(second).copied().fold(Count::default(), Count::and);
    sum.said(whole && first.len() <= 1 && second.len() <= 1)
}

/// Whether none ran by any of these numbers, where there are some.
fn all_none(first: &[Count], second: &[Count]) -> bool {
    first.len() + second.len() > 0 && first.iter().chain(second).all(|count| count.passed == 0)
}

/// `picked` where some were asked for by a name, which none may have; `own`
/// where swift was called itself, and not by a script, in which any may say
/// `error:`.
fn swift(lines: &[String], sight: Sight, picked: bool, own: bool) -> Said {
    let (first, second) = apple(lines);
    if first.iter().chain(&second).any(|count| count.vague) {
        return only(Own::Failed);
    }
    let whole = sight == Sight::Whole;
    // The one that ran first may have failed out of sight.
    if !first.is_empty() && !second.is_empty() && sight >= Sight::End || whole && !(first.is_empty() && second.is_empty()) {
        return together(&first, &second, whole);
    }
    // It ends well where there was none of that name, and says so.
    let unmatched = lines.iter().any(|line| line.starts_with("warning: No matching test cases were run"));
    match (picked || unmatched) && all_none(&first, &second) || unmatched && first.is_empty() && second.is_empty() {
        true => none(whole),
        false if own && lines.iter().any(|line| line.starts_with("error:")) => only(Own::Failed),
        false => Said::default(),
    }
}

/// Its own line at the end, `** TEST SUCCEEDED **`, and how many by the
/// lines of the tests.
fn xcode(lines: &[String], whole: bool, tests: bool, picked: bool) -> Said {
    let own = lines.iter().rev().find(|line| line.starts_with("** ") && (line.ends_with(" SUCCEEDED **") || line.ends_with(" FAILED **")));
    // What `xcbeautify` and `xcpretty` make of it; how many ran, and that some
    // failed, they leave to the lines of the tests.
    let short = |says: &str| lines.iter().any(|line| line.trim_start_matches("▸ ") == says);
    let ran = |some: bool| lines.iter().filter_map(|line| line.strip_prefix("Executed ").or_else(|| line.strip_prefix("Test run with ")).and_then(number)).any(|(n, _)| (n > 0) == some);
    match own {
        None if tests && short("Test Succeeded") => if ran(false) && !ran(true) { only(Own::Unseen) } else { only(Own::Passed) },
        None if !tests && short("Build Succeeded") => only(Own::Passed),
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

/// Whether go says of a package that it has no tests, or none of the name.
fn no_tests(line: &str) -> bool {
    line.contains("[no tests to run]") || line.contains("[no test files]")
}

/// `ok`, the package and how long it took, in a line for each package, and
/// `FAIL` at the end where one failed. It counts packages, not tests. `own`
/// where go was called itself, and not by a script, in which any may say so.
fn go(lines: &[String], sight: Sight, own: bool) -> Said {
    if lines.iter().any(|line| line.starts_with("FAIL\t") || own && (line == "FAIL" || line.starts_with("--- FAIL: "))) {
        return only(Own::Failed);
    }
    if lines.iter().any(|line| line.starts_with("ok ") && line.contains('\t') && !no_tests(line)) {
        // Of the others some may have failed out of sight.
        if sight < Sight::Errors { Said::default() } else { only(Own::Passed) }
    } else if lines.iter().any(|line| no_tests(line)) {
        none(sight == Sight::Whole)
    } else {
        Said::default()
    }
}

/// `[INFO] BUILD SUCCESS` for all its modules. It says so, too, where there
/// was no test, and where some failed that it was told to pass over; Surefire
/// has a line for both.
fn maven(lines: &[String], whole: bool) -> Said {
    let is = |says: &str| lines.iter().any(|line| line == says);
    // Once for each class, with the time it took, and then for each module.
    let each: Vec<String> = lines.iter().filter_map(|line| Some(line[line.find("Tests run: ").filter(|at| *at < 12)?..].to_owned())).collect();
    let sum = of_lines(&each, Tool::Maven).fold(Count::default(), Count::and);
    if sum.failed > 0 {
        return sum.said(whole);
    }
    if is("[INFO] BUILD FAILURE") || is("[ERROR] There are test failures.") || lines.iter().any(|line| line.starts_with("[ERROR] Failed to execute goal ")) {
        return only(Own::Failed);
    }
    match sum.passed {
        _ if !is("[INFO] BUILD SUCCESS") => Said::default(),
        0 if is("[INFO] No tests to run.") || is("[INFO] Tests are skipped.") => none(whole),
        0 => only(Own::Passed),
        _ => sum.said(whole),
    }
}

/// `BUILD SUCCESSFUL in 3s` for all its tasks; which of them failed says a
/// line of its own, `> Task :app:testDebugUnitTest FAILED`, and that some of
/// the tests did, which it was told to pass over, another.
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
    // By a script it may have been asked for anything.
    let own = if tool == Tool::GradleTask { 1 } else { words.len() };
    let asks = words.is_empty() || words.iter().skip(1).take(own).map(|w| w.rsplit(':').next().unwrap_or(w)).any(|w| tests(w) || w == "check");
    if asks && lines.iter().any(|line| line.starts_with("There were failing tests.")) {
        return only(Own::Failed);
    }
    let mut ran = lines.iter().filter(|line| task(line).is_some_and(|name| tests(&name))).peekable();
    if asks && ran.peek().is_some() && ran.all(|line| line.ends_with(" NO-SOURCE") || line.ends_with(" SKIPPED")) { none(whole) } else { only(Own::Passed) }
}

/// The words of a line in which a tool counts all of its tests, each with its
/// number: those for how many there were, for what failed, for what was
/// skipped, for what else went wrong, and those that say nothing of it.
struct Words {
    tool: Tool,
    all: &'static [&'static str],
    failed: &'static [&'static str],
    skipped: &'static [&'static str],
    wrong: &'static [&'static str],
    besides: &'static [&'static str],
}

const WORDS: [Words; 5] = [
    // 42 examples, 1 failure, 2 pending, 1 error occurred outside of examples
    Words { tool: Tool::Rspec, all: &["example", "examples"], failed: &["failure", "failures"], skipped: &["pending"], wrong: &["error occurred outside of examples", "errors occurred outside of examples"], besides: &[] },
    // 12 runs, 24 assertions, 0 failures, 0 errors, 0 skips
    Words { tool: Tool::Minitest, all: &["runs"], failed: &["failures", "errors"], skipped: &["skips"], wrong: &[], besides: &["assertions"] },
    // 1 doctest, 12 tests, 1 failure, 2 excluded, 1 invalid, 1 skipped
    Words { tool: Tool::Mix, all: &["test", "tests", "doctest", "doctests", "property", "properties"], failed: &["failure", "failures"], skipped: &["skipped", "excluded"], wrong: &["invalid"], besides: &[] },
    // Tests: 42, Assertions: 84, Errors: 1, Failures: 2, Skipped: 2, Risky: 1.
    Words { tool: Tool::Phpunit, all: &["Tests"], failed: &["Errors", "Failures"], skipped: &["Skipped", "Incomplete"], wrong: &[], besides: &["Assertions", "Warnings", "Deprecations", "Notices", "Risky", "PHPUnit Errors", "PHPUnit Warnings", "PHPUnit Deprecations", "PHPUnit Notices"] },
    // [INFO] Tests run: 42, Failures: 0, Errors: 0, Skipped: 0
    Words { tool: Tool::Maven, all: &["Tests run"], failed: &["Failures", "Errors"], skipped: &["Skipped"], wrong: &[], besides: &["Flakes"] },
];

/// The numbers of such a line; none where it has another word, or does not
/// say how many there were. What it names in brackets it did not count: some
/// versions of Mix have `(2 excluded)` there.
fn counts(line: &str, words: &Words) -> Option<Count> {
    let (mut all, mut count) = (None, Count::default());
    for part in line.split(" (").next()?.trim_end_matches('.').split(", ") {
        let (n, word) = match part.rsplit_once(": ") {
            Some((word, n)) => (n.trim().parse().ok()?, word.trim()),
            None => number(part)?,
        };
        let is = |words: &[&str]| words.contains(&word);
        match word {
            _ if is(words.all) => all = Some(all.unwrap_or(0) + n),
            _ if is(words.failed) => count.failed += n,
            _ if is(words.skipped) => count.skipped += n,
            _ if is(words.wrong) => count.vague |= n > 0,
            _ if is(words.besides) => {}
            _ => return None,
        }
    }
    count.passed = all?.saturating_sub(count.failed + count.skipped);
    Some(count)
}

fn of_lines(lines: &[String], tool: Tool) -> impl Iterator<Item = Count> {
    let words = WORDS.iter().find(|words| words.tool == tool);
    lines.iter().filter_map(move |line| counts(line, words?))
}

/// One line of these at the end counts all of them. Mix's newest say `Result:
/// 447/455 passed (…), 1 skipped`.
fn counted(lines: &[String], tool: Tool, whole: bool) -> Said {
    if none_ran(lines, tool) {
        return only(Own::Empty);
    }
    let Some(rest) = lines.iter().rev().find_map(|line| line.strip_prefix("Result: ").filter(|_| tool == Tool::Mix)) else {
        return once(of_lines(lines, tool), whole);
    };
    match rest.split(" passed").next().map(|passed| passed.split_once('/')) {
        Some(Some((passed, all))) if number(passed).zip(number(all)).is_some_and(|((n, _), (all, _))| n < all) => only(Own::Failed),
        Some(None) if number(rest).is_some_and(|(n, word)| n > 0 && word.starts_with("passed")) => only(Own::Passed),
        Some(None) if rest == "0 tests" => only(Own::Empty),
        _ => Said::default(),
    }
}

/// `OK (42 tests, 84 assertions)`; where there is more to say the numbers
/// stand under `OK, but there were issues!`, and its exit status says whether
/// that is well.
fn phpunit(lines: &[String], whole: bool) -> Said {
    if none_ran(lines, Tool::Phpunit) {
        return only(Own::Empty);
    }
    if let Some((n, _)) = lines.iter().rev().find_map(|line| number(line.strip_prefix("OK (")?).filter(|(_, rest)| rest.starts_with("test") && rest.ends_with(')'))) {
        return Count { passed: n, ..Count::default() }.said(whole);
    }
    let said = once(of_lines(lines, Tool::Phpunit), whole);
    if said.how == Some(Own::Passed) && !lines.iter().any(|line| line == "OK, but some tests were skipped!") { Said::default() } else { said }
}

/// `Tests:    2 failed, 1 skipped, 10 passed (24 assertions)`.
fn pest(lines: &[String], whole: bool) -> Said {
    let read = |line: &String| {
        let (all, _) = line.strip_prefix("Tests:")?.split_once(" (").filter(|(_, rest)| rest.contains(" assertion"))?;
        let mut count = Count::default();
        for (n, word) in list(all, ',')? {
            match word {
                "failed" => count.failed = n,
                "passed" => count.passed += n,
                "skipped" | "incomplete" | "todo" | "todos" | "pending" => count.skipped += n,
                // Each of these ran, and had something to say besides.
                _ => count.passed += n,
            }
        }
        Some(count)
    };
    once(lines.iter().filter_map(read), whole)
}

/// `ℹ pass 41` and `ℹ fail 1`, a line for each number; with `#` before it
/// where that is no terminal.
fn node(lines: &[String], whole: bool) -> Said {
    let of = |word: &str| lines.iter().rev().find_map(|line| line.strip_prefix("ℹ ").or_else(|| line.strip_prefix("# "))?.strip_prefix(word)?.trim().parse::<u64>().ok());
    let (Some(passed), Some(failed)) = (of("pass "), of("fail ")) else {
        return if of("tests ") == Some(0) { none(whole) } else { Said::default() };
    };
    Count { passed, failed: failed + of("cancelled ").unwrap_or(0), skipped: of("skipped ").unwrap_or(0) + of("todo ").unwrap_or(0), vague: false }.said(whole)
}

/// `98% tests passed, 1 tests failed out of 42`. Those that are switched off
/// it counts, too, and lists as tests that did not run.
fn ctest(lines: &[String], whole: bool) -> Said {
    if none_ran(lines, Tool::Ctest) {
        return only(Own::Empty);
    }
    let read = |line: &String| {
        let (_, rest) = number(line)?;
        let (rest, all) = rest.strip_prefix("% tests passed")?.rsplit_once(" out of ")?;
        let failed = rest.strip_prefix(", ").and_then(number).map_or(0, |(n, _)| n);
        Some(Count { passed: all.trim().parse::<u64>().ok()?.saturating_sub(failed), failed, ..Count::default() })
    };
    once(lines.iter().filter_map(read), whole && !lines.iter().any(|line| line == "The following tests did not run:"))
}

/// Automake's `# TOTAL: 42`, `# PASS:  40`, `# XFAIL: 1`, `# ERROR: 0`, a line
/// for each number, once for each folder.
fn automake(lines: &[String], whole: bool) -> Said {
    let of = |name: &str| lines.iter().filter_map(|line| line.strip_prefix(name)?.trim().parse::<u64>().ok()).reduce(|all, n| all + n);
    let Some(_) = of("# TOTAL:") else { return Said::default() };
    let sum = |names: &[&str]| names.iter().filter_map(|name| of(name)).sum();
    // One that was to fail and did is as it should be; one that did not is not.
    Count { passed: sum(&["# PASS:", "# XFAIL:"]), failed: sum(&["# FAIL:", "# XPASS:", "# ERROR:"]), skipped: sum(&["# SKIP:"]), vague: false }.said(whole)
}

/// `Passed!  - Failed:     0, Passed:    12, Skipped:     0, Total:    12, …`,
/// a line for each project, with nothing at the end that says whether one
/// before it failed; its newer ways have one for all, `Test run summary:
/// Passed!` and `Test summary: total: 42, failed: 0, …`. It ends well where a
/// project has no tests, and, `own` where it was called itself, where nothing
/// is told of any.
fn dotnet(lines: &[String], sight: Sight, own: bool) -> Said {
    let whole = sight == Sight::Whole;
    let after = |text: &str, name: &str| number(text.split_once(name)?.1).map(|(n, _)| n);
    let read = |line: &String, passed: &str, failed: &str, skipped: &str| Some(Count { passed: after(line, passed)?, failed: after(line, failed)?, skipped: after(line, skipped)?, vague: false });
    if let Some(all) = lines.iter().rev().find(|line| line.starts_with("Test summary: ")) {
        return read(all, "succeeded:", "failed:", "skipped:").map_or_else(Said::default, |count| count.said(whole));
    }
    if let Some(at) = lines.iter().rposition(|line| line.starts_with("Test run summary: ")) {
        let of = |name: &str| lines[at..].iter().find_map(|line| line.strip_prefix(name)?.trim().parse::<u64>().ok());
        return match (of("succeeded:"), of("failed:")) {
            (Some(passed), Some(failed)) => Count { passed, failed, skipped: of("skipped:").unwrap_or(0), vague: lines[at].contains(": Failed!") || lines[at].contains(": Aborted") }.said(whole),
            _ if lines[at].contains(": Failed!") => only(Own::Failed),
            _ => Said::default(),
        };
    }
    let is = |says: &str| lines.iter().any(|line| line == says);
    let mut each = lines.iter().filter(|line| ["Passed!  - ", "Failed!  - ", "Skipped! - "].iter().any(|how| line.starts_with(how))).filter_map(|line| read(line, "Passed:", "Failed:", "Skipped:")).peekable();
    let some = each.peek().is_some();
    let sum = each.fold(Count::default(), Count::and);
    if sum.failed > 0 || some && whole {
        sum.said(whole)
    } else if is("Test Run Failed.") || is("Test Run Aborted.") {
        only(Own::Failed)
    } else if some || is("Test Run Successful.") {
        if whole { only(Own::Passed) } else { Said::default() }
    } else if none_ran(lines, Tool::Dotnet) {
        none(whole)
    } else if own && sight >= Sight::End {
        // Its last line is there, and is none of tests.
        only(Own::Unseen)
    } else {
        Said::default()
    }
}

/// How the tests ended by the words of each tool that tells of some.
fn told(lines: &[String], part: &Part, sight: Sight, sure: bool) -> Vec<Said> {
    let whole = sight == Sight::Whole;
    // Of these it is not known what else ran beside them.
    let beside = |said: Said| if said.how == Some(Own::Empty) { only(Own::Unseen) } else { said };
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
        swift(lines, sight, false, false),
        xcode(lines, whole, true, false),
        go(lines, sight, false),
        beside(counted(lines, Tool::Rspec, whole)),
        beside(counted(lines, Tool::Minitest, whole)),
        beside(counted(lines, Tool::Mix, whole)),
        beside(phpunit(lines, whole)),
        beside(pest(lines, whole)),
        beside(node(lines, whole)),
        beside(ctest(lines, whole)),
        beside(dotnet(lines, sight, false)),
        beside(automake(lines, whole)),
    ];
    all.into_iter().filter(|said| said.how.is_some()).collect()
}

/// Whether these lines tell of tests, though it be that there were none.
fn tells(lines: &[String]) -> bool {
    let part = super::line::own("", Kind::Tests, super::line::End::With(0), "", "");
    !told(lines, &part, Sight::Whole, true).is_empty()
}

/// Whether what a command printed that is no test itself tells of tests all
/// the same, as those that a hook of Git's runs.
pub fn of_tests(text: &str) -> bool {
    tells(&plain(text))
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
            || finished(line)
            || line.starts_with("** ") && line.ends_with(" SUCCEEDED **")
            // unittest's own stands under how many it ran.
            || matches!(of, Tool::Unittest | Tool::Any) && sight < Sight::Whole && (line == "OK" || line.starts_with("OK ("))
    })
}

/// Whether a script whose status nobody tells went well to its end, where a
/// tool of its says in its last lines in sight that its tests passed: one
/// before that may have failed, and one may be still to come.
fn to_its_end(lines: &[String], part: &Part, sight: Sight) -> bool {
    if part.limited {
        return false;
    }
    match fails(&part.words) {
        Fails::Says if !part.quiet => sight >= Sight::End,
        Fails::GoesOn => sight == Sight::Whole && at_its_end(lines).is_some(),
        _ => sight >= Sight::End && at_its_end(lines).is_some(),
    }
}

/// Whether a script that is named after a check ran tests, by what it printed;
/// not where it ended badly for another reason than these.
pub fn tested(part: &Part, lines: &[String]) -> bool {
    let sight = in_sight(lines, part.sight);
    let how = if part.among == Among::Own && sight > Sight::Nothing { any(lines, part, sight, part.end == End::With(0)).how } else { None };
    how == Some(Own::Failed) || how == Some(Own::Passed) && matches!(part.end, End::With(0) | End::Hidden(_))
}

/// A script of the project's: whichever tools it runs say how those went.
fn any(lines: &[String], part: &Part, sight: Sight, sure: bool) -> Said {
    let whole = sight == Sight::Whole;
    // `make` found a file that is called as its target is, and ran nothing.
    let nothing = |line: &String| line.trim_start_matches('g').starts_with("make: ") && (line.ends_with(" is up to date.") || line.contains(": Nothing to be done for "));
    // And what `npm init` writes for a project without tests runs none.
    if lines.iter().any(nothing) && lines.iter().all(|line| line.is_empty() || nothing(line)) || none_ran(lines, Tool::Any) {
        return only(Own::Empty);
    }
    let mut told = told(lines, part, sight, sure);
    told.extend([gradle(lines, Tool::Gradle, &[], whole), maven(lines, whole)].into_iter().filter(|said| said.how.is_some()));
    let is = |how: Own| told.iter().any(|one| one.how == Some(how));
    let said = match told.as_slice() {
        [] => Said::default(),
        _ if is(Own::Failed) && told.len() > 1 => only(Own::Failed),
        // Whoever ran it says that it did not end well, whatever they say.
        _ if !is(Own::Failed) && lines.iter().any(|line| gave_up(line)) => Said::default(),
        [one] => *one,
        _ if is(Own::Passed) => only(Own::Passed),
        _ => none(is(Own::Empty)),
    };
    match said.how {
        Some(Own::Failed) => said,
        // Another of its tools may have run some.
        Some(Own::Empty) if !whole => none(false),
        Some(Own::Passed) if !sure && !to_its_end(lines, part, sight) => Said::default(),
        _ => said,
    }
}
