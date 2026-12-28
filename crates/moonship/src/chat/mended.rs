//! Which steps of a turn are wrong still. One that failed is no more, once the
//! same was done again: what came of that is the last word on it. It says how
//! it ended as before, but is no alarm, and is not counted as failed.

use super::js::J;
use std::collections::HashSet;

/// Commands that only look. One that found nothing or looked in the wrong
/// place is done with once the agent went on.
const LOOKS: [&str; 34] = [
    "[", "awk", "basename", "cat", "cmp", "cut", "df", "diff", "dirname", "du", "echo", "file", "find", "grep", "head", "jq", "ls", "lsof", "printf", "ps", "pwd", "readlink", "realpath", "rg", "sed", "sort", "stat", "strings", "tail", "test", "tree", "type", "wc", "which",
];
const GIT_LOOKS: [&str; 9] = ["blame", "branch", "diff", "grep", "log", "ls-files", "remote", "show", "status"];

/// Whether a step went wrong: it failed, or its command ended with another
/// code than 0.
pub fn bad(step: &J) -> bool {
    step.str("state") == Some("failed") || step.num("exit").is_some_and(|exit| exit != 0.)
}

/// What a step does, to be told from others: its verb, and words of its own
/// where another of its kind does not stand for it.
type Same<'a> = (&'a str, [&'a str; 3]);

/// The ids of those of `steps`, in their order, that are wrong still.
pub fn wrong<'a>(steps: &[&'a J]) -> HashSet<&'a str> {
    let mut still = HashSet::new();
    let Some(first) = steps.iter().position(|step| bad(step)) else { return still };
    let mut again: HashSet<Same> = HashSet::new();
    for step in steps[first..].iter().rev().filter(|step| !matches!(step.str("state"), Some("doing" | "refused" | "stopped"))) {
        let verb = step.str("verb").unwrap_or_default();
        let same = same(step);
        let own = step.str("about").map(str::trim).filter(|about| !about.is_empty()).map(|about| ("about", [about, "", ""]));
        if bad(step) {
            let any = (verb, [""; 3]);
            let known = again.contains(if verb == "run" && looks(same.1) { &any } else { &same }) || own.is_some_and(|own| again.contains(&own));
            if !known && step.get("mended").is_none() {
                still.extend(step.str("id"));
            }
        }
        again.extend([same, (verb, [""; 3])]);
        again.extend(own);
    }
    still
}

fn command(step: &J) -> &str {
    step.str("short").filter(|line| !line.is_empty()).or(step.str("what")).unwrap_or_default()
}

fn same(step: &J) -> Same<'_> {
    let verb = step.str("verb").unwrap_or_default();
    match verb {
        "run" => (verb, does(command(step))),
        // Another sub-agent, or another tool, did something else.
        "agent" => (verb, [step.str("what").unwrap_or_default(), "", ""]),
        "tool" => (verb, [step.str("title").unwrap_or_default(), "", ""]),
        _ => (verb, [""; 3]),
    }
}

fn looks([program, of, _]: [&str; 3]) -> bool {
    LOOKS.contains(&program) || program == "git" && GIT_LOOKS.contains(&of)
}

/// What a command does by its first words, without what it is given:
/// `cargo test` of `RUST_LOG=off cargo test --lib render | tail -5`.
fn does(command: &str) -> [&str; 3] {
    let mut words = command.split_whitespace().peekable();
    let last = |word: &str| -> bool { matches!(word.rsplit('/').next(), Some("env" | "sudo" | "time" | "nice" | "nohup" | "exec" | "command" | "npx" | "timeout")) };
    let mut within = false;
    while let Some(&word) = words.peek() {
        if word == "cd" {
            // Where it runs, before what it runs.
            if !words.any(|word| word == "&&" || word.ends_with(';')) {
                return ["cd", "", ""];
            }
            continue;
        }
        let value = word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        let given = within && word.starts_with(|c: char| c == '-' || c.is_ascii_digit());
        if !value && !given && !last(word) {
            break;
        }
        within |= last(word);
        words.next();
        if given && word == "-u" {
            words.next();
        }
    }
    let program = words.next().unwrap_or_default();
    let mut does = [program.rsplit('/').next().unwrap_or(program), "", ""];
    let mut most = 2;
    let mut at = 1;
    while at < most
        && let Some(word) = words.next()
    {
        // `python3 -m pytest` runs that.
        if word == "-m" {
            continue;
        }
        if !word.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '.' | '/' | '_' | ':')) || word.starts_with("2>") {
            break;
        }
        does[at] = word.trim_end_matches(';');
        if matches!(does[at], "run" | "exec" | "compose") {
            most = 3;
        }
        at += 1;
    }
    does
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(steps: &[&str]) -> Vec<String> {
        let steps: Vec<J> = steps.iter().enumerate().map(|(n, step)| J::parse(&format!(r#"{{"id":"{n}","kind":"step",{step}}}"#)).unwrap()).collect();
        let mut left: Vec<String> = wrong(&steps.iter().collect::<Vec<_>>()).into_iter().map(str::to_owned).collect();
        left.sort();
        left
    }

    #[test]
    fn a_step_that_failed_is_no_alarm_once_the_same_was_done_again() {
        const FAILED: &str = r#""verb":"run","state":"done","exit":1,"what":"./test.sh""#;
        const PASSED: &str = r#""verb":"run","state":"done","exit":0,"what":"./test.sh""#;
        const LISTED: &str = r#""verb":"run","state":"done","what":"ls -la""#;
        assert_eq!(left(&[FAILED, PASSED]), [""; 0]);
        // Not by one before it, nor by another command.
        assert_eq!(left(&[PASSED, FAILED]), ["1"]);
        assert_eq!(left(&[FAILED, LISTED]), ["0"]);
        // What failed twice is wrong once.
        assert_eq!(left(&[FAILED, PASSED, FAILED, FAILED]), ["3"]);
        // While it is done again nothing is known of it yet.
        assert_eq!(left(&[FAILED, r#""verb":"run","state":"doing","what":"./test.sh""#]), ["0"]);
        // One that only looked is done with once the agent went on.
        assert_eq!(left(&[r#""verb":"run","state":"done","exit":1,"what":"grep -n izmir src/cache.ts""#, LISTED]), [""; 0]);
        assert_eq!(left(&[r#""verb":"run","state":"done","exit":1,"what":"grep -n izmir src/cache.ts""#]), ["0"]);
        // By its agent's words, where the command is another.
        let told = |command: &str, exit: u8| format!(r#""verb":"run","state":"done","exit":{exit},"about":"Build it","what":"{command}""#);
        assert_eq!(left(&[&told("make app", 2), &told("cargo build", 0)]), [""; 0]);
        // The chat's program says by which step, also where that is not held
        // here.
        assert_eq!(left(&[&format!(r#"{FAILED},"mended":"i57""#)]), [""; 0]);
    }

    #[test]
    fn a_sub_agent_that_failed_is_wrong_still_whatever_came_of_another() {
        let agent = |what: &str, state: &str| format!(r#""verb":"agent","state":"{state}","what":"{what}""#);
        assert_eq!(left(&[&agent("Look at the cache", "failed"), &agent("Look at the list", "done")]), ["0"]);
        assert_eq!(left(&[&agent("Look at the cache", "failed"), &agent("Look at the cache", "done")]), [""; 0]);
        // An edit that did not fit is, by the next that did.
        let edit = |state: &str| format!(r#""verb":"edit","state":"{state}","what":"src/cache.ts""#);
        assert_eq!((left(&[&edit("failed"), &edit("done")]), left(&[&edit("failed"), &edit("refused")])), (vec![], vec!["0".into()]));
        // What was refused or stopped did not fail.
        assert_eq!(left(&[&edit("refused"), &edit("stopped")]), [""; 0]);
    }

    #[test]
    fn a_command_goes_by_its_first_words() {
        for (command, words) in [
            ("cargo test --lib render 2>&1 | tail -5", ["cargo", "test", ""]),
            ("RUST_LOG=off cargo test", ["cargo", "test", ""]),
            ("cd ../api && npm run build", ["npm", "run", "build"]),
            ("timeout 60 python3 -m pytest -q", ["python3", "pytest", ""]),
            ("python3 - <<'E'\nprint(1)\nE", ["python3", "", ""]),
            ("/usr/bin/env -u HOME node a.js", ["node", "a.js", ""]),
            ("./gradlew :app:test", ["gradlew", ":app:test", ""]),
            ("cd ..", ["cd", "", ""]),
            ("", ["", "", ""]),
        ] {
            assert_eq!(does(command), words, "{command}");
        }
    }
}
