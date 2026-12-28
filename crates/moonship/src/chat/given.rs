//! What a step was given, which lines it read, and the pages it found on the
//! web (0.53). A step says that there is such a thing, and a client asks for
//! all of it as it opens the step. What a tool was given is kept with its
//! step; the lines of a file are not, nor what an older part of a record
//! holds: they are taken from the agent's own record as they are asked for.

use super::js::J;
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// What a tool was given, on its step, for this program alone: `true` where
/// it stands in the agent's record only. A client is told `input`.
pub const GIVEN: &str = "given";
pub const INPUT: &str = "input";
/// Which lines of its file a step read, and these.
pub const LINES: &str = "lines";
pub const READ: &str = "read";
/// The pages a search of the web found.
pub const LINKS: &str = "links";

/// The most that is kept of what a tool was given.
const MOST: usize = 64 << 10;
/// How many pages are kept, and how many a step tells by itself.
const PAGES: usize = 100;
const TOLD: usize = 10;
/// The most of a line of a record that is read.
const LONG: u64 = 64 << 20;

/// Told where the agent's record has it no more.
const GONE: &str = "What it read is no longer in the agent’s record on this computer.";

/// Notes what the tool of `step` was given.
pub fn takes(step: &mut J, input: &J) {
    let empty = match input {
        J::Obj(members) => members.is_empty(),
        J::Arr(all) => all.is_empty(),
        J::Str(words) => words.is_empty(),
        _ => true,
    };
    if !empty && step.str("verb") == Some("tool") {
        step.set(GIVEN, fitting(input));
    }
}

/// `input` as far as there is room, its longest texts shorter where there is
/// not.
fn fitting(input: &J) -> J {
    if input.weight() <= MOST && input.text().len() <= MOST {
        return input.clone();
    }
    for most in [16 << 10, 4 << 10, 512, 64] {
        let cut = shorter(input, most);
        if cut.text().len() <= MOST {
            return cut;
        }
    }
    J::Str(begun(&input.text(), MOST / 2))
}

fn shorter(value: &J, most: usize) -> J {
    match value {
        J::Str(words) => J::Str(begun(words, most)),
        J::Arr(all) => J::Arr(all.iter().map(|one| shorter(one, most)).collect()),
        J::Obj(members) => J::Obj(members.iter().map(|(name, one)| (name.clone(), shorter(one, most))).collect()),
        other => other.clone(),
    }
}

fn begun(words: &str, most: usize) -> String {
    if words.len() <= most {
        return words.to_owned();
    }
    let end = (0..=most).rev().find(|&end| words.is_char_boundary(end)).unwrap_or(0);
    format!("{}…", &words[..end])
}

/// The lines a tool of Claude Code's read: from which one on, how many, how
/// many the file has where it says so, and the lines themselves.
struct Lines {
    from: u64,
    count: u64,
    of: Option<u64>,
    text: String,
}

/// They are read from the parts of its result, else from the numbers before
/// each line of what Claude was given.
fn lines_of(result: &J, content: &str) -> Option<Lines> {
    let whole = |of: &J, key: &str| of.num(key).filter(|n| *n >= 1.0).map(|n| n as u64);
    if let Some(file) = result.get("file").filter(|file| file.str("content").is_some() && file.get("startLine").is_some()) {
        let text = file.str("content")?.to_owned();
        let count = whole(file, "numLines").unwrap_or_else(|| text.lines().count() as u64);
        return (count > 0 && !text.is_empty()).then(|| Lines { from: whole(file, "startLine").unwrap_or(1), count, of: whole(file, "totalLines"), text });
    }
    let mut from = None;
    let mut text = Vec::new();
    for line in content.lines() {
        let digits = line.trim_start_matches(' ');
        let n = digits.bytes().take_while(u8::is_ascii_digit).count();
        let said = digits[n..].strip_prefix('→').or_else(|| digits[n..].strip_prefix('\t'));
        let Some((at, said)) = digits[..n].parse::<u64>().ok().zip(said) else { break };
        if at != *from.get_or_insert(at) + text.len() as u64 {
            break;
        }
        text.push(said);
    }
    Some(Lines { from: from?, count: text.len() as u64, of: None, text: text.join("\n") })
}

/// Notes on the step of a read which lines it read.
pub fn reads(step: &mut J, result: &J, content: &str) {
    if let Some(lines) = lines_of(result, content) {
        let told = J::obj().with("from", lines.from).with("count", lines.count);
        step.set(LINES, match lines.of {
            Some(of) => told.with("of", of),
            None => told,
        });
    }
}

/// Notes on the step of a search of the web which pages it found: from the
/// parts of its result, else from the list among the words of it.
pub fn finds(step: &mut J, result: &J, content: &str) {
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    let mut page = |page: &J| {
        let url = page.str("url").unwrap_or_default().trim();
        let web = url.starts_with("https://") || url.starts_with("http://");
        if web && url.len() <= 2048 && !url.contains(|c: char| c.is_whitespace() || c.is_control()) && links.len() < PAGES && seen.insert(url.to_owned()) {
            let title = page.str("title").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
            links.push(J::obj().with("title", begun(&title, 300)).with("url", url));
        }
    };
    for part in result.arr("results") {
        part.arr("content").iter().for_each(&mut page);
    }
    if result.arr("results").is_empty() {
        for line in content.lines().filter_map(|line| line.strip_prefix("Links: ")) {
            J::parse(line.trim()).unwrap_or_default().as_arr().iter().for_each(&mut page);
        }
    }
    if !links.is_empty() {
        step.set(LINKS, J::Arr(links));
    }
}

/// A step as clients are told it by itself.
pub fn told(step: &mut J) {
    if step.remove(GIVEN).is_some() && step.str("verb") == Some("tool") {
        step.set(INPUT, true);
    }
    if step.arr(LINKS).len() > TOLD {
        step.set(LINKS, J::Arr(step.arr(LINKS)[..TOLD].to_vec()));
    }
}

/// The whole of it, as far as the chat holds that; whether the rest is in the
/// agent's record.
pub fn whole(step: &mut J) -> bool {
    match step.remove(GIVEN).filter(|_| step.str("verb") == Some("tool")) {
        Some(J::Bool(_)) => step.set(INPUT, true),
        Some(given) => step.set(INPUT, given),
        None => {}
    }
    step.get(LINES).is_some() || step.get(INPUT) == Some(&J::Bool(true))
}

/// Adds to the whole `step` what the agent's records have of it, looked for in
/// one after the other.
pub fn from_records<P: AsRef<Path>>(mut step: J, records: impl IntoIterator<Item = P>) -> J {
    let Some(id) = step.str("id").filter(|id| !id.is_empty()).map(str::to_owned) else { return step };
    let input = step.get(INPUT) == Some(&J::Bool(true));
    let found = records.into_iter().find_map(|record| {
        if input { looked(record.as_ref(), &id, &given_in) } else { looked(record.as_ref(), &id, &read_in) }
    });
    match found {
        Some(found) if input => step.set(INPUT, fitting(&found)),
        Some(found) => step.set(READ, found),
        None => step.set("error", GONE),
    }
    step
}

/// The first line of the record that names `id` and has what `of` looks for.
fn looked(record: &Path, id: &str, of: &dyn Fn(&J, &str) -> Option<J>) -> Option<J> {
    let mut lines = BufReader::with_capacity(1 << 20, std::fs::File::open(record).ok()?);
    let mut line = Vec::new();
    loop {
        line.clear();
        let mut part = std::io::Read::take(&mut lines, LONG);
        if part.read_until(b'\n', &mut line).ok()? == 0 {
            return None;
        }
        let said = std::str::from_utf8(&line).ok().filter(|line| line.contains(id));
        if let Some(found) = said.and_then(J::parse_agent).and_then(|record| of(&record, id)) {
            return Some(found);
        }
    }
}

/// The end of a record, at most `most` bytes of it, from a whole line on.
pub fn tail(record: &Path, most: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let read = || {
        let mut file = std::fs::File::open(record)?;
        let from = file.metadata()?.len().saturating_sub(most);
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.take(most).read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        std::io::Result::Ok(if from == 0 { text } else { text.split_once('\n').map(|(_, rest)| rest.to_owned()).unwrap_or_default() })
    };
    read().unwrap_or_default()
}

fn blocks(record: &J) -> &[J] {
    record.get("message").map(|message| message.arr("content")).unwrap_or_default()
}

fn given_in(record: &J, id: &str) -> Option<J> {
    blocks(record).iter().find(|block| block.str("type") == Some("tool_use") && block.str("id") == Some(id))?.get("input").cloned()
}

fn read_in(record: &J, id: &str) -> Option<J> {
    let block = blocks(record).iter().find(|block| block.str("tool_use_id") == Some(id))?;
    let content = match block.get("content") {
        Some(J::Str(text)) => text.clone(),
        Some(J::Arr(parts)) => parts.iter().filter_map(|part| part.str("text")).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    };
    Some(J::Str(lines_of(record.get("toolUseResult").unwrap_or(&J::Null), &content)?.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(verb: &str) -> J {
        J::obj().with("id", "toolu_1").with("kind", "step").with("verb", verb).with("state", "done")
    }

    #[test]
    fn a_tool_keeps_what_it_was_given_and_tells_only_that_it_was() {
        let input = J::parse(r#"{"path":"src/ring.rs","deep":{"n":2},"empty":""}"#).unwrap();
        let mut kept = step("tool");
        takes(&mut kept, &input);
        let mut shown = kept.clone();
        told(&mut shown);
        assert_eq!((shown.get(INPUT), shown.get(GIVEN)), (Some(&J::Bool(true)), None));
        assert!(!whole(&mut kept));
        assert_eq!((kept.get(INPUT), kept.get(GIVEN)), (Some(&input), None));
        // Nothing given is nothing to open, nor is a command's own line.
        for (verb, input) in [("tool", J::obj()), ("tool", J::Null), ("run", input)] {
            let mut other = step(verb);
            takes(&mut other, &input);
            assert_eq!(other.get(GIVEN), None);
        }
    }

    #[test]
    fn what_is_long_keeps_its_names_and_loses_the_ends_of_its_texts() {
        let mut kept = step("tool");
        takes(&mut kept, &J::obj().with("name", "notes.md").with("text", "ş".repeat(80_000)));
        let given = kept.get(GIVEN).unwrap();
        assert!(given.text().len() <= MOST && given.str("name") == Some("notes.md") && given.str("text").unwrap().ends_with("ş…"));
        let many = J::Arr((0..40_000).map(|n| J::from(f64::from(n))).collect());
        assert!(fitting(&many).as_str().is_some_and(|words| words.starts_with("[0,1,2") && words.len() < MOST));
    }

    #[test]
    fn a_read_says_which_lines_and_its_record_has_them() {
        let result = r#"{"type":"text","file":{"filePath":"/w/a.rs","content":"let a = 1;\nlet b = 2;","numLines":2,"startLine":38,"totalLines":90}}"#;
        let mut one = step("read");
        reads(&mut one, &J::parse(result).unwrap(), "");
        assert_eq!(one.get(LINES).unwrap().text(), r#"{"from":38,"count":2,"of":90}"#);
        // A sub-agent's comes without its parts: the numbers say it.
        let mut two = step("read");
        reads(&mut two, &J::Null, "    38→let a = 1;\n    39→\n\n<system-reminder>\nMind it.\n</system-reminder>");
        assert_eq!(two.get(LINES).unwrap().text(), r#"{"from":38,"count":2}"#);
        // A picture, and a file that did not change since, have no lines.
        for (result, content) in [(r#"{"type":"image","file":{"base64":"","type":"image/png"}}"#, ""), (r#"{"type":"file_unchanged","file":{"filePath":"/w/a.rs"}}"#, "File unchanged since last read.")] {
            let mut none = step("read");
            reads(&mut none, &J::parse(result).unwrap(), content);
            assert_eq!(none.get(LINES), None);
        }
        let folder = std::env::temp_dir().join(format!("moonship-given-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let record = folder.join("record.jsonl");
        let lines = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Read","input":{"file_path":"/w/a.rs"}}]}}"#.to_owned(),
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"toolu_1"}]}}"#.to_owned(),
            format!(r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"toolu_1","content":"x"}}]}},"toolUseResult":{result}}}"#),
        ];
        std::fs::write(&record, lines.join("\n")).unwrap();
        assert!(whole(&mut one));
        let read = from_records(one, [folder.join("gone.jsonl"), record.clone()]);
        assert_eq!((read.str(READ), read.str("error")), (Some("let a = 1;\nlet b = 2;"), None));
        let mut old = step("tool").with(GIVEN, true);
        assert!(whole(&mut old));
        assert_eq!(from_records(old, [&record]).get(INPUT).unwrap().text(), r#"{"file_path":"/w/a.rs"}"#);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(from_records(two, [&record]).str("error"), Some(GONE));
    }

    #[test]
    fn a_search_of_the_web_has_its_pages_once_each() {
        let mut one = step("fetch");
        let pages: Vec<String> = (0..12).map(|n| format!(r#"{{"title":" Page\n{n}","url":"https://e.com/{n}"}}"#)).collect();
        let result = format!(r#"{{"query":"q","results":[{{"tool_use_id":"s","content":[{},{{"title":"Again","url":"https://e.com/0"}},{{"title":"Bad","url":"javascript:alert(1)"}}]}},"Words of it."]}}"#, pages.join(","));
        finds(&mut one, &J::parse(&result).unwrap(), "");
        assert_eq!((one.arr(LINKS).len(), one.arr(LINKS)[1].text().as_str()), (12, r#"{"title":"Page 1","url":"https://e.com/1"}"#));
        told(&mut one);
        assert_eq!(one.arr(LINKS).len(), 10);
        let mut two = step("fetch");
        finds(&mut two, &J::Null, "Web search results for query: \"q\"\n\nLinks: [{\"title\":\"A\",\"url\":\"http://a.org\"}]\n\nWords.");
        assert_eq!(two.arr(LINKS).len(), 1);
        let mut none = step("fetch");
        finds(&mut none, &J::Null, "Nothing.");
        assert_eq!(none.get(LINKS), None);
    }
}
