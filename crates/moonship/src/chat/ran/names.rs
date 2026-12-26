//! The tests that a run names one by one, as failed or as passed. One that
//! failed counts no more once each test it names has passed since, however
//! else the later command was put.

use std::collections::BTreeSet;

/// The test a line tells of, and whether that passed. Only what names a test
/// by its whole place is read: a test of the same short name elsewhere is
/// another one.
fn told(line: &str) -> Option<(String, bool)> {
    let line = line.trim();
    let how = |word: &str| match word.trim_end_matches([',', '.']) {
        "ok" | "PASSED" | "PASS" | "passed" => Some(true),
        "FAILED" | "ERROR" | "FAIL" | "failed" => Some(false),
        _ => None,
    };
    // `test chat::reads ... ok`
    if let Some((name, end)) = line.strip_prefix("test ").and_then(|rest| rest.split_once(" ... ")) {
        return Some((name.to_owned(), how(end.split_whitespace().next()?)?));
    }
    // `---- chat::reads stdout ----`, of one that failed.
    if let Some(name) = line.strip_prefix("---- ").and_then(|rest| rest.strip_suffix(" stdout ----")) {
        return Some((name.to_owned(), false));
    }
    // `Test Case '-[Orbit.Reads testReads]' passed (0.001 seconds).`
    if let Some((name, end)) = line.strip_prefix("Test Case '").and_then(|rest| rest.split_once("' ")) {
        return Some((name.to_owned(), how(end.split_whitespace().next()?)?));
    }
    let (first, rest) = line.split_once(' ')?;
    if let Some(well) = how(first) {
        // `PASS [   0.005s] (1/2) orbit chat::reads`
        if let Some((_, name)) = rest.trim_start().strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            let name = name.trim();
            let name = name.strip_prefix('(').and_then(|name| name.split_once(')')).map_or(name, |(_, name)| name.trim());
            return name.contains(' ').then(|| (name.split_whitespace().collect::<Vec<_>>().join(" "), well));
        }
        // `FAILED tests/test_chat.py::test_reads - assert 1 == 2`
        let name = rest.split(" - ").next().unwrap_or(rest).trim();
        return name.contains(".py::").then(|| (name.to_owned(), well));
    }
    // `tests/test_chat.py::test_reads PASSED   [ 50%]`
    let (name, end) = (first, rest.split_whitespace().next()?);
    if name.contains(".py::") { Some((name.to_owned(), how(end)?)) } else { None }
}

/// How many failed as cargo sums them up, one line for each program:
/// `test result: FAILED. 4 passed; 2 failed; 0 ignored; …`.
fn summed(lines: &[String]) -> Option<u64> {
    let ends = lines.iter().filter_map(|line| line.trim().strip_prefix("test result: ")?.split("; ").find_map(|part| part.strip_suffix(" failed")?.parse::<u64>().ok()));
    ends.reduce(|all, one| all + one)
}

/// The tests these lines name as failed, where that is all of them: `failed`,
/// where that is known.
pub fn failed(lines: &[String], failed: Option<u64>) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = lines.iter().filter_map(|line| told(line)).filter(|(_, well)| !well).map(|(name, _)| name).collect();
    // cargo lists them once more: `failures:`, and each on a line of its own.
    let mut listed = false;
    for line in lines {
        match line.strip_prefix("    ").filter(|name| listed && !name.contains(' ')) {
            Some(name) => drop(names.insert(name.to_owned())),
            None => listed = line == "failures:" || listed && line.is_empty() && names.is_empty(),
        }
    }
    if failed.or_else(|| summed(lines)) == Some(names.len() as u64) { names } else { BTreeSet::new() }
}

/// The packages and folders a command names.
pub fn packages(command: &str) -> BTreeSet<String> {
    let words: Vec<&str> = command.split(|c: char| c.is_whitespace() || c == '=').collect();
    words.windows(2).filter(|pair| matches!(pair[0], "-p" | "--package" | "--manifest-path" | "cd")).map(|pair| pair[1].to_owned()).collect()
}

/// Takes from `names`, tests that failed `among` some packages, those that the
/// `lines` of the later command `by` name as passed.
pub fn heal(names: &mut BTreeSet<String>, among: &BTreeSet<String>, by: &str, lines: &[String]) {
    let mut same = None;
    for (name, _) in lines.iter().filter_map(|line| told(line)).filter(|(_, well)| *well) {
        // One with a short name is known only among those of the same packages.
        let whole = name.contains([' ', '/']) || name.matches("::").count() > 1;
        if names.contains(&name) && (whole || *same.get_or_insert_with(|| packages(by) == *among)) {
            names.remove(&name);
        }
    }
}
