//! Reads what an agent's own search printed, which every agent does in its
//! own way: a line for each place, or the file as a heading over its places.
//!
//! Ported in part from T3 Code (MIT): `packages/shared/src/grepOutput.ts`,
//! with its tests.

use super::Hit;

/// What came of a search: its places, and what stands beside them, as that
/// there are more.
#[derive(Debug, Default, PartialEq)]
pub struct Read {
    pub hits: Vec<Hit>,
    pub notes: Vec<String>,
}

/// The digits a text begins with, and the rest.
fn digits(text: &str) -> Option<(&str, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

/// "Found 3 matches", "No files found", with what may be said behind it. The
/// word ends the sentence, so that a file `Found 2 files.txt` is none.
fn sums_up(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    let rest = if let Some(rest) = line.strip_prefix("found ") {
        digits(rest).and_then(|(_, rest)| rest.strip_prefix(' ')).and_then(|rest| ["matches", "match", "files", "file"].iter().find_map(|word| rest.strip_prefix(word)))
    } else {
        ["no files found", "no matches found"].iter().find_map(|words| line.strip_prefix(words))
    };
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == ':' || c == '(') || rest.chars().all(|c| matches!(c, '.' | '!')))
}

/// A note in brackets of its own: "(Results are truncated.)", "[100 matches
/// limit reached]".
fn notes(line: &str) -> bool {
    line.len() > 1 && (line.starts_with('(') && line.ends_with(')') || line.starts_with('[') && line.ends_with(']'))
}

/// `Line 12: text`, `L12: text` or `12:text`, whatever stands before it: the
/// number and the text.
fn numbered(line: &str) -> Option<(u64, &str)> {
    let line = line.trim_start();
    let named = line.strip_prefix("Line ").or_else(|| line.strip_prefix('L')).and_then(digits).and_then(|(number, rest)| Some((number, rest.strip_prefix(':')?)));
    let (number, text) = match named {
        Some((number, text)) => (number, text.strip_prefix(' ').unwrap_or(text)),
        None => digits(line).and_then(|(number, rest)| Some((number, rest.strip_prefix(':')?)))?,
    };
    Some((number.parse().ok()?, text))
}

/// `12:` at the very beginning; `12-`, after blanks too, is a line beside one
/// that was found.
fn begins_numbered(line: &str) -> bool {
    digits(line).is_some_and(|(_, rest)| rest.starts_with(':'))
}

fn beside(line: &str) -> bool {
    digits(line.trim_start()).is_some_and(|(_, rest)| rest.starts_with('-'))
}

/// `path:12:text`, by the first number between two colons; `positive` passes
/// a number of 0 by.
fn placed(line: &str, positive: bool) -> Option<(&str, u64, &str)> {
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let first = line.chars().next()?.len_utf8();
    line[first..].match_indices(':').find_map(|(at, _)| {
        let at = at + first;
        let (number, rest) = digits(&line[at + 1..])?;
        let number = number.parse::<u64>().ok().filter(|n| !positive || *n > 0)?;
        Some((&line[..at], number, rest.strip_prefix(':')?))
    })
}

/// The same, where the file that was searched is known: its name may hold a
/// number between colons itself.
fn inline<'a>(line: &'a str, searched: Option<&str>) -> Option<(&'a str, u64, &'a str)> {
    if let Some(searched) = searched
        && let Some(rest) = line.strip_prefix(searched).and_then(|rest| rest.strip_prefix(':'))
        && let Some((number, text)) = digits(rest)
        && let (Ok(number), Some(text)) = (number.parse(), text.strip_prefix(':'))
    {
        return Some((&line[..searched.len()], number, text));
    }
    let found = placed(line, false)?;
    Some(if found.1 == 0 { placed(line, true).unwrap_or(found) } else { found })
}

/// The places of a search in `root` by what it printed: `path:line:text`, or a
/// heading of the file with `line:text`, `Line 3: text` or `L3: text` under
/// it. `file`: `root` is one file, whose name nothing says. None unless every
/// line fits: a list of files, an error and plain words stay what they are.
pub fn read(output: &str, root: &str, file: bool) -> Option<Read> {
    #[derive(PartialEq, Clone, Copy)]
    enum Form {
        Heading,
        Inline,
    }
    let mut read = Read::default();
    let mut heading: Option<&str> = None;
    let mut form: Option<Form> = None;
    let lines: Vec<&str> = output.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let under = |line: &str| line.strip_prefix(root).and_then(|rest| rest.strip_prefix(':')).map(str::to_owned);
    if file && lines.iter().all(|line| line.trim().is_empty() || (begins_numbered(line) || beside(line) || *line == "--") && *line != root && under(line).is_none()) {
        heading = Some(root);
    }
    let mut hit = |path: &str, line: u64, text: &str| read.hits.push(Hit { path: path.to_owned(), line: Some(line), text: Some(text.to_owned()) });
    for (at, &line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            // Between two files with a heading each.
            if form == Some(Form::Heading) {
                heading = None;
            }
            continue;
        }
        if trimmed == "--" || trimmed == "---" || sums_up(trimmed) {
            continue;
        }
        let names_it = file && (line == root || under(line).is_some_and(|rest| begins_numbered(&rest)));
        if let Some(path) = trimmed.strip_prefix("File: ").filter(|path| !path.is_empty() && !names_it) {
            (heading, form) = (Some(path), None);
            continue;
        }
        let next = lines.get(at + 1).copied().unwrap_or_default();
        let found = inline(line, file.then_some(root));
        // `path-11-text`: a line beside one that was found, before a file
        // called by a number is read as one.
        if let Some((path, number, _)) = found {
            let is = |line: &str, number: u64| line.strip_prefix(path).and_then(|rest| rest.strip_prefix('-')).and_then(|rest| rest.strip_prefix(number.to_string().as_str())).is_some_and(|rest| rest.starts_with('-'));
            if number > 1 && at > 0 && is(lines[at - 1], number - 1) || is(next, number + 1) {
                return None;
            }
        }
        if let Some(path) = heading {
            if let Some((number, text)) = numbered(line) {
                hit(path, number, text);
                continue;
            }
            if beside(line) {
                return None;
            }
        }
        // `dir/a:12:b.txt:` is a place and a heading: what comes next tells.
        let over = line.trim_end().strip_suffix(':').filter(|path| !path.is_empty() && !path.starts_with(char::is_whitespace));
        if form != Some(Form::Inline) && begins_numbered(next) {
            // Two places may look like a bare heading and one under it, too.
            if form.is_none() && !(file && line == root) && placed(next, false).is_some() && placed(trimmed, false).is_some() {
                return None;
            }
            (heading, form) = (Some(line), Some(Form::Heading));
            continue;
        }
        let spelled = next.starts_with(char::is_whitespace) && next.trim_start().starts_with("Line ") && numbered(next).is_some();
        if let Some((path, number, text)) = found.filter(|_| over.is_none() || !spelled) {
            form = Some(Form::Inline);
            hit(path, number, text);
            continue;
        }
        if let Some(path) = over {
            (heading, form) = (Some(path), None);
            continue;
        }
        if notes(trimmed) {
            read.notes.push(trimmed.to_owned());
            continue;
        }
        // With no number under it only a path without a blank is a heading.
        if !line.trim_end().contains(char::is_whitespace) {
            (heading, form) = (Some(line), None);
            continue;
        }
        return None;
    }
    let whole = |hit: &Hit| hit.line.is_some_and(|line| line > 0) && !hit.path.trim().is_empty();
    (!read.hits.is_empty() && read.hits.iter().all(whole)).then_some(read)
}

/// A list of files, and what stands beside it; none where a line is none.
pub fn listed(output: &str) -> Option<(Vec<Hit>, Vec<String>)> {
    let (mut files, mut beside) = (Vec::new(), Vec::new());
    for line in output.lines().map(str::trim_end).filter(|line| !line.is_empty() && !sums_up(line)) {
        if notes(line) {
            beside.push(line.to_owned());
        } else if !line.starts_with(char::is_whitespace) && (line.contains('/') && !line.contains(": ") && !line.contains(", ") || !line.contains(char::is_whitespace)) {
            files.push(Hit { path: line.to_owned(), line: None, text: None });
        } else {
            return None;
        }
    }
    Some((files, beside))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is read of `output`, a line each: "path | line | text".
    fn told(output: &str, root: &str, file: bool) -> Vec<String> {
        let Some(read) = read(output, root, file) else { return vec!["none".into()] };
        let hits = read.hits.iter().map(|hit| format!("{} | {} | {}", hit.path, hit.line.unwrap(), hit.text.as_deref().unwrap()));
        hits.chain(read.notes.iter().cloned()).collect()
    }

    fn of(output: &str) -> Vec<String> {
        told(output, ".", false)
    }

    #[test]
    fn the_output_with_a_heading_and_line_words_is_read() {
        let output = ["Found 3 matches", "/repo/src/one.ts:", "  Line 1: export const heading = \"intro\";", "", "  Line 3: export const footer = \"outro\";", "", "", "/repo/src/two.ts:", "  Line 1: export const second = 2;", "", "(Results are truncated. Consider using a more specific path or pattern.)"].join("\n");
        assert_eq!(
            told(&output, "/repo/src", false),
            [
                "/repo/src/one.ts | 1 | export const heading = \"intro\";",
                "/repo/src/one.ts | 3 | export const footer = \"outro\";",
                "/repo/src/two.ts | 1 | export const second = 2;",
                "(Results are truncated. Consider using a more specific path or pattern.)",
            ]
        );
        assert_eq!(told("Found 1 matches\n/tmp/a:12:b.txt:\n  Line 2: needle second\n", "/tmp", false), ["/tmp/a:12:b.txt | 2 | needle second"]);
    }

    #[test]
    fn places_in_a_line_and_under_a_heading_are_read() {
        assert_eq!(of("a:0:b.txt:3:needle\n"), ["a:0:b.txt | 3 | needle"]);
        assert_eq!(of("src/a.ts:4:const a = 1;\nC:\\w\\b.ts:9:b: 2"), ["src/a.ts | 4 | const a = 1;", "C:\\w\\b.ts | 9 | b: 2"]);
        assert_eq!(told("/tmp/a:12:b.txt:", "/tmp", false), ["/tmp/a | 12 | b.txt:"]);
        assert_eq!(of("a.ts:1:needle:\nLine 2:3:needle"), ["a.ts | 1 | needle:", "Line 2 | 3 | needle"]);
        assert_eq!(of("src/a.ts\n4:  const a = 1;\n7:a();"), ["src/a.ts | 4 |   const a = 1;", "src/a.ts | 7 | a();"]);
        assert_eq!(of("docs/Release notes.md \n2:match\n\ndocs/Release notes.md\n6:another match"), ["docs/Release notes.md  | 2 | match", "docs/Release notes.md | 6 | another match"]);
        assert_eq!(of("README.md\n1:needle first\n\ndocs/Release notes:12:draft.md\n2:needle second\n"), ["README.md | 1 | needle first", "docs/Release notes:12:draft.md | 2 | needle second"]);
        assert_eq!(of("README.md\n1:needle first\n\n2026:12:draft.md\n2:at 10:30:00 needle"), ["README.md | 1 | needle first", "2026:12:draft.md | 2 | at 10:30:00 needle"]);
        assert_eq!(of("(notes:12:draft.md)\n2:needle"), ["(notes:12:draft.md) | 2 | needle"]);
        assert_eq!(of(" notes.md\n2:needle"), [" notes.md | 2 | needle"]);
        assert_eq!(of("a.ts:1:first\na.ts:2:second\n2026:notes.md:3:third"), ["a.ts | 1 | first", "a.ts | 2 | second", "2026:notes.md | 3 | third"]);
        assert_eq!(of("2026:3:needle"), ["2026 | 3 | needle"]);
        // A line beside one that was found is none.
        assert_eq!(of("2026-2-before\n2026:3:needle"), ["none"]);
        assert_eq!(of("app.log-1-12:34:56 start\napp.log:2:needle"), ["none"]);
        assert_eq!(of("app.log:2:needle\napp.log-3-done"), ["none"]);
    }

    #[test]
    fn places_in_the_one_file_that_was_searched_are_read() {
        assert_eq!(told("12:const foo = 1;\n13:foo();\n", "src/a.ts", true), ["src/a.ts | 12 | const foo = 1;", "src/a.ts | 13 | foo();"]);
        assert_eq!(told("1-before\n2:needle", "src/a.ts", true), ["none"]);
        assert_eq!(told("30-notes.md\n2:needle", "30-notes.md", true), ["30-notes.md | 2 | needle"]);
        assert_eq!(told("2026:notes.md\n3:needle", "2026:notes.md", true), ["2026:notes.md | 3 | needle"]);
        let log = "build-2026-12-13T10:30:00.log";
        assert_eq!(told(&format!("{log}:7:failed\n"), log, true), [format!("{log} | 7 | failed")]);
        let grouped = format!("{log}\n2:12:34:56 failed\n3:12:35:00 failed again\n");
        assert_eq!(told(&grouped, log, false), ["none"]);
        assert_eq!(told(&grouped, log, true), [format!("{log} | 2 | 12:34:56 failed"), format!("{log} | 3 | 12:35:00 failed again")]);
        assert_eq!(told("File: notes.md:4:needle", "File: notes.md", true), ["File: notes.md | 4 | needle"]);
        assert_eq!(told("File: notes.md\n4:needle", "File: notes.md", true), ["File: notes.md | 4 | needle"]);
    }

    #[test]
    fn places_under_a_file_s_own_line_are_read() {
        let output = ["Found 2 matches for pattern \"needle\" in path \"src\":", "---", "File: one.ts", "L2: const needle = 1;", "---", "File: two.ts", "L7: needle();", "---"].join("\n");
        assert_eq!(told(&output, "src", false), ["one.ts | 2 | const needle = 1;", "two.ts | 7 | needle();"]);
    }

    #[test]
    fn a_file_called_like_a_sum_stays_one_and_a_list_or_words_are_no_places() {
        assert_eq!(of("Found 2 files.txt:3:needle"), ["Found 2 files.txt | 3 | needle"]);
        assert_eq!(of("Found 2 files.txt\n3:needle"), ["Found 2 files.txt | 3 | needle"]);
        assert_eq!(of("Found 2 matches.\n123:4:hello"), ["123 | 4 | hello"]);
        for none in ["/repo/a.ts\n/repo/b.ts", "No files found", "", "The path does not exist"] {
            assert_eq!(told(none, "/repo", false), ["none"], "{none}");
        }
        // Notes of others stand in brackets of another shape.
        assert_eq!(of("src/a.rs:3: let a = 1;\n\n[100 matches limit reached]"), ["src/a.rs | 3 |  let a = 1;", "[100 matches limit reached]"]);
    }
}
