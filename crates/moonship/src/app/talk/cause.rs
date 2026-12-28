//! Which lines of what a failed command printed say why it failed. Of a long
//! output only the end stands in the chat at first, and what went wrong is
//! told long before that: the first error it tells with a place or a reason,
//! with the name of what failed over it and what was found there under it.

use std::ops::Range;

/// How many of its lines are shown at most.
const MOST: usize = 8;

/// How far over an error the name of what failed is looked for.
const OVER: usize = 4;

/// How many lines of an output are looked through, from its beginning.
const LOOKED: usize = 20_000;

/// What a line says of what went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Says {
    /// Nothing, or that something failed at all: `make: *** [all] Error 1`.
    Little,
    /// What it was: a test's name, a file's.
    Which,
    /// Why.
    Why,
}

/// The lines that say it; none where nothing does.
pub fn of(lines: &[String]) -> Option<Range<usize>> {
    let lines = &lines[..lines.len().min(LOOKED)];
    let says: Vec<Says> = lines.iter().map(|line| says(line)).collect();
    let most = says.iter().copied().max().filter(|most| *most > Says::Little)?;
    let at = says.iter().position(|says| *says == most)?;
    let from = if most == Says::Why { begins(lines, &says, at) } else { at };
    let mut to = at + 1;
    while to < lines.len() && to - from < MOST {
        // What goes on with the next one is no longer about this.
        if says[to] > Says::Little && !lines[to].starts_with("E  ") || aside(&lines[to]) {
            break;
        }
        to += 1;
    }
    while to > at + 1 && lines[to - 1].trim().is_empty() {
        to -= 1;
    }
    Some(from..to)
}

/// Where what belongs to the error in line `at` begins: at the name of what
/// failed, at the line of code it points at, at the last call of a trace.
fn begins(lines: &[String], says: &[Says], at: usize) -> usize {
    let near = at.saturating_sub(OVER)..at;
    if let Some(name) = near.clone().rfind(|k| says[*k] == Says::Which) {
        return name;
    }
    // Python names the calls first, and what went wrong last.
    let trace = lines[at.saturating_sub(40)..at].iter().any(|line| line.trim_start().starts_with("Traceback ("));
    let call = |line: &String| if trace { line.trim_start().starts_with("File \"") } else { line.starts_with(">  ") };
    if let Some(call) = near.clone().rfind(|k| call(&lines[*k])) {
        return call;
    }
    // Node writes the place and the line of code over the error, ESLint and
    // others the file over what they found in it.
    if lines[at].trim_start().starts_with(|c: char| c.is_ascii_digit()) {
        return near.clone().rfind(|k| lines[*k].starts_with(|c: char| !c.is_whitespace())).unwrap_or(at);
    }
    near.into_iter().find(|k| placed(lines[*k].trim_end()) && lines[*k + 1..at].iter().any(|line| line.trim() == "^" || line.trim().starts_with("^^"))).unwrap_or(at)
}

/// Whether a line is only a place: `/orbit/a.js:3`.
fn placed(line: &str) -> bool {
    line.rsplit_once(':').is_some_and(|(path, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) && path.contains(['/', '.']) && !path.contains(' '))
}

/// What says nothing of this error: how to have more told, the rest of the
/// calls it went through, a rule before what comes next.
fn aside(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("note: run with `RUST_BACKTRACE") || line.starts_with("stack backtrace:") || line.starts_with("at ") || ["⎯⎯⎯⎯", "====", "____", "=== ", "___ "].iter().any(|rule| line.starts_with(rule))
}

fn says(line: &str) -> Says {
    let line = line.trim_end();
    let t = line.trim_start();
    if t.is_empty() || little(t) {
        return Says::Little;
    }
    if why(line, t) {
        return Says::Why;
    }
    let which = ["FAIL ", "FAILED ", "--- FAIL:", "✕ ", "✖ ", "✗ ", "✘ ", "× ", "not ok ", "FAIL: ", "ERROR: ", "* What went wrong:"].iter().any(|word| t.starts_with(word))
        || t.starts_with("● ") && !t.starts_with("● Console")
        || t.starts_with("---- ") && t.ends_with(" ----")
        || t.ends_with("... FAILED");
    if which { Says::Which } else { Says::Little }
}

/// That something failed, and no more: what stands at the end.
fn little(t: &str) -> bool {
    const END: [&str; 21] = [
        "error: could not compile", "error: aborting due to", "error: test failed", "error: build failed", "error: process didn't exit", "error: recipe `", "error: Recipe `", "error: script \"", "error: no test specified",
        "error Command failed", "error: Command failed", "Error: Command failed", "Error: Process completed", "error: Process completed", "Error: no test specified", "npm ERR!", "npm error Lifecycle", "npm error code", "npm error path", "npm error command", "FAIL\t",
    ];
    END.iter().any(|end| t.starts_with(end)) || t.contains(": *** ") || t.starts_with("error: ") && t.contains(" target") && t.contains("failed")
}

fn why(line: &str, t: &str) -> bool {
    // What a program says before it ends, in its own words or the shell's.
    const FIRST: [&str; 14] = ["error[", "error: ", "Error: ", "ERROR: ", "fatal: ", "fatal error: ", "panic: ", "e: ", "Uncaught ", "Unhandled ", "CONFLICT (", "ld: ", "Undefined symbols", "→ "];
    if FIRST.iter().any(|first| t.starts_with(first)) && !t.starts_with("Error: \t") {
        return true;
    }
    if t.contains(": command not found") || t.contains("command not found: ") || t.ends_with(": No such file or directory") || t.ends_with(": Permission denied") {
        return true;
    }
    // Rust and pytest.
    if t.starts_with("thread '") && t.contains("panicked at") || line.starts_with("E   ") {
        return true;
    }
    if named(t) {
        return true;
    }
    // `src/a.ts(3,5): error TS2322: …`, `main.c:3:5: error: …`, ESLint's
    // `3:5  error  …`, and Go, which says no more than the place.
    let place = |place: &str| {
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit());
        place.strip_suffix(')').and_then(|place| place.rsplit_once('(')).map_or_else(|| place.rsplit(':').next().is_some_and(digits), |(_, at)| at.split(',').all(digits))
    };
    if [": error", ": fatal error", " - error"].iter().any(|word| t.split_once(word).is_some_and(|(before, after)| after.starts_with([':', ' ']) && place(before))) {
        return true;
    }
    if t.split_once(char::is_whitespace).is_some_and(|(before, after)| place(before) && before.starts_with(|c: char| c.is_ascii_digit()) && after.trim_start().starts_with("error ")) {
        return true;
    }
    t.split_once(".go:").is_some_and(|(path, after)| !path.contains(' ') && after.split_once(": ").is_some_and(|(at, says)| at.split(':').all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit())) && !says.is_empty()))
}

/// `TypeError: x is not a function`, `java.lang.IllegalStateException: …`.
fn named(t: &str) -> bool {
    let name = t.find(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '_' | '$')).map_or(t, |end| &t[..end]);
    let rest = &t[name.len()..];
    let rest = rest.strip_prefix(" [").and_then(|rest| rest.split_once(']')).map_or(rest, |(_, rest)| rest);
    let ends = |word: &str| name.len() > word.len() && name.ends_with(word);
    (ends("Error") || ends("Exception") || matches!(name, "KeyboardInterrupt" | "SystemExit")) && (rest.is_empty() || rest.starts_with(": "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(out: &str) -> Vec<&str> {
        let lines: Vec<String> = out.lines().map(str::to_owned).collect();
        out.lines().collect::<Vec<_>>()[of(&lines).unwrap_or(0..0)].to_vec()
    }

    #[test]
    fn a_failed_test_is_told_with_its_name_and_what_was_found() {
        // Vitest.
        let out = " RUN  v3.2.4 /orbit\n\n ✓ src/list.test.ts (12 tests) 31ms\n\n⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯\n\n FAIL  src/search.test.ts > finds a city by its second name\nAssertionError: expected 'Van' to be 'Muş' // Object.is equality\n\n- Expected\n+ Received\n\n- Muş\n+ Van\n\n ❯ src/search.test.ts:18:24\n\n Test Files  1 failed | 1 passed (2)\n      Tests  1 failed | 47 passed (48)\n";
        assert_eq!(shown(out), [" FAIL  src/search.test.ts > finds a city by its second name", "AssertionError: expected 'Van' to be 'Muş' // Object.is equality", "", "- Expected", "+ Received", "", "- Muş", "+ Van"]);
        // Cargo.
        let out = "running 2 tests\ntest list::sorts ... ok\ntest search::finds ... FAILED\n\nfailures:\n\n---- search::finds stdout ----\n\nthread 'search::finds' (41) panicked at src/search.rs:41:9:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n\n\nfailures:\n    search::finds\n\ntest result: FAILED. 1 passed; 1 failed\n\nerror: test failed, to rerun pass `--lib`\n";
        assert_eq!(shown(out), ["---- search::finds stdout ----", "", "thread 'search::finds' (41) panicked at src/search.rs:41:9:", "assertion `left == right` failed", "  left: 1", " right: 2"]);
        // Pytest.
        let out = "=== FAILURES ===\n___ test_parse ___\n\n    def test_parse():\n        text = read()\n>       assert parse(text) == 1\nE       assert 2 == 1\nE        +  where 2 = parse('a')\n\ntests/test_parse.py:5: AssertionError\n=== short test summary info ===\n";
        assert_eq!(shown(out), [">       assert parse(text) == 1", "E       assert 2 == 1", "E        +  where 2 = parse('a')", "", "tests/test_parse.py:5: AssertionError"]);
        // Go, Jest.
        assert_eq!(shown("=== RUN   TestRetry\n    retry_test.go:12: got 3, want 2\n--- FAIL: TestRetry (0.00s)\nFAIL\n"), ["    retry_test.go:12: got 3, want 2"]);
        assert_eq!(shown("  ● Console\n\n    console.log\n      hi\n\n  ● search › finds\n\n    expect(received).toBe(expected)\n\n    Expected: 2\n    Received: 1\n")[0], "  ● search › finds");
    }

    #[test]
    fn a_build_or_a_script_that_failed_tells_its_first_error() {
        let out = "   Compiling orbit v0.1.0\nwarning: unused variable: `a`\n\nerror[E0425]: cannot find value `cty` in this scope\n  --> src/search.rs:12:9\n   |\n12 |         cty\n   |         ^^^ help: a local variable with a similar name exists: `city`\n\nerror[E0308]: mismatched types\n  --> src/list.rs:3:5\n\nerror: could not compile `orbit` (lib) due to 2 previous errors\n";
        assert_eq!(shown(out), ["error[E0425]: cannot find value `cty` in this scope", "  --> src/search.rs:12:9", "   |", "12 |         cty", "   |         ^^^ help: a local variable with a similar name exists: `city`"]);
        let out = "> orbit@1.0.0 build\n> tsc\n\nsrc/a.ts(3,5): error TS2322: Type 'string' is not assignable to type 'number'.\nsrc/b.ts(9,1): error TS1005: ';' expected.\nnpm error code 2\n";
        assert_eq!(shown(out), ["src/a.ts(3,5): error TS2322: Type 'string' is not assignable to type 'number'."]);
        let out = "/orbit/run.js:3\n    throw new Error(\"no city\");\n    ^\n\nError: no city\n    at Object.<anonymous> (/orbit/run.js:3:9)\n    at Module._compile (node:internal/modules/cjs/loader:1554:14)\n\nNode.js v24.1.0\n";
        assert_eq!(shown(out), ["/orbit/run.js:3", "    throw new Error(\"no city\");", "    ^", "", "Error: no city"]);
        let out = "Traceback (most recent call last):\n  File \"/orbit/run.py\", line 10, in <module>\n    main()\n  File \"/orbit/run.py\", line 5, in main\n    return 1 / 0\n           ~~^~~\nZeroDivisionError: division by zero\n";
        assert_eq!(shown(out), ["  File \"/orbit/run.py\", line 5, in main", "    return 1 / 0", "           ~~^~~", "ZeroDivisionError: division by zero"]);
        let out = "\n/orbit/src/a.js\n  3:5  warning  Unexpected console statement  no-console\n  9:7  error    'city' is not defined         no-undef\n\n✖ 2 problems (1 error, 1 warning)\n";
        assert_eq!(shown(out), ["/orbit/src/a.js", "  3:5  warning  Unexpected console statement  no-console", "  9:7  error    'city' is not defined         no-undef"]);
        assert_eq!(shown("src/main.c:3:5: error: expected ';' before '}' token\n    3 | }\nmake: *** [main.o] Error 1\n"), ["src/main.c:3:5: error: expected ';' before '}' token", "    3 | }", "make: *** [main.o] Error 1"]);
        assert_eq!(shown("fetching\nfatal: couldn't find remote ref orbit\n"), ["fatal: couldn't find remote ref orbit"]);
        assert_eq!(shown("bash: line 1: jqq: command not found\n"), ["bash: line 1: jqq: command not found"]);
    }

    #[test]
    fn what_tells_nothing_of_it_is_not_taken_for_the_reason() {
        for out in ["", "0 errors, 3 warnings\n", "test a_parse_error_is_told ... ok\ntest result: ok. 1 passed\n", "error: test failed, to rerun pass `--lib`\n", "make: *** [all] Error 1\n", "npm ERR! code 1\n", "checking errors: none\n", "a: b\n10:20 done\n"] {
            assert_eq!(shown(out), [] as [&str; 0], "{out:?}");
        }
    }
}
