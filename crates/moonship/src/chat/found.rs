//! What a search found (0.52): in how many files and at how many places, which
//! its step tells by itself, and each of them with the words it stands in,
//! which a client asks for as it opens the step. It is read from what the
//! search printed, and only where every line of that is understood: else the
//! step has its output, as any other.

mod grep;
mod pattern;
mod seeks;

use super::drive::claude::shown_path;
use super::js::J;
use super::ran::into_folder;
use pattern::{Asked, Pattern, Written};
use seeks::{Seeks, seeks};
use std::collections::HashSet;

/// What a step tells of it, and what it has once it is asked for whole.
pub const FOUND: &str = "found";
pub const HITS: &str = "hits";

/// What a driver sets on a step of verb `search`, for this program alone: the
/// command `line` it is, or for a tool of the agent's own the `pattern`, the
/// place `in` which it looks, whether it names what it finds from there
/// (`under`), and `files` where it names files alone, `places` where it never
/// does. And on a command too the folder it began in (`here`), which is
/// written down nowhere else.
pub const SEEKS: &str = "seeks";

/// The most places that are told, and the letters each has around it. Longer
/// lines are not gone through for what they have.
const MOST: usize = 500;
const LETTERS: usize = 500;
const LONG: usize = 20_000;
/// How many marks a line has at most, and how much is done for all of them.
const MARKS: usize = 20;
const WORK: usize = 20_000_000;

/// A place in a file, or a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub path: String,
    pub line: Option<u64>,
    pub text: Option<String>,
}

/// What came of a search.
#[derive(Debug)]
struct Found {
    hits: Vec<Hit>,
    /// They are places in files, and not files alone.
    places: bool,
    /// There may be more than it printed.
    more: bool,
    pattern: Option<Pattern>,
    /// Whether capitals count is not known: the same pattern without that.
    either: Option<Pattern>,
}

/// How many files and places the step `step` found, which began in the folder
/// `here` of a chat in `folder`; none where it is no search, or its output is
/// not understood.
pub fn counted(step: &J, here: Option<&str>, folder: &str) -> Option<J> {
    let found = of(step, here, folder)?;
    let files: HashSet<&str> = found.hits.iter().map(|hit| hit.path.as_str()).collect();
    let mut told = J::obj().with("files", files.len());
    if found.places {
        told.set("hits", found.hits.len());
    }
    if found.more {
        told.set("more", true);
    }
    Some(told)
}

/// The places it found, with what is marked in each, and how many there are
/// besides.
pub fn all(step: &J, here: Option<&str>, folder: &str) -> Option<(Vec<J>, usize)> {
    let found = of(step, here, folder)?;
    let more = found.hits.len().saturating_sub(MOST);
    let hits = &found.hits[..found.hits.len() - more];
    let mut work = WORK;
    let mut marks = |pattern: &Pattern| hits.iter().map(|hit| hit.text.as_deref().map(|text| marked(text, Some(pattern), &mut work)).unwrap_or_default()).collect::<Vec<_>>();
    let mut texts = found.pattern.as_ref().map(&mut marks);
    // One that stands in no line as it is written is looked for without its
    // capitals, in all of them.
    if let Some(either) = &found.either
        && texts.as_ref().is_none_or(|texts| hits.iter().zip(texts).any(|(hit, (_, marks))| hit.text.is_some() && marks.is_empty()))
    {
        texts = Some(marks(either));
    }
    let mut texts = texts.map(Vec::into_iter);
    let told = hits.iter().map(|hit| {
        let mut told = J::obj().with("path", hit.path.as_str());
        if let Some(line) = hit.line {
            told.set("line", line);
        }
        let own = texts.as_mut().and_then(Iterator::next);
        if let Some(text) = &hit.text {
            let (text, marks) = own.unwrap_or_else(|| marked(text, None, &mut 0));
            told.set("text", text);
            if !marks.is_empty() {
                told.set("marks", J::Arr(marks.into_iter().map(|(from, to)| J::Arr(vec![J::from(from), J::from(to)])).collect()));
            }
        }
        told
    });
    Some((told.collect(), more))
}

/// A line without the blanks around it and, where it is long, the part of it
/// that the first mark stands in; and the marks in that, in units of UTF-16.
fn marked(line: &str, pattern: Option<&Pattern>, work: &mut usize) -> (String, Vec<(usize, usize)>) {
    let line: Vec<char> = line.chars().take(LONG).collect();
    let marks = pattern.map(|pattern| pattern.marks(&line, MARKS, work)).unwrap_or_default();
    let first = line.iter().position(|c| !c.is_whitespace()).unwrap_or(line.len());
    let last = line.iter().rposition(|c| !c.is_whitespace()).map_or(first, |at| at + 1);
    let from = if last - first > LETTERS { marks.first().map_or(first, |(at, _)| crate::between(at.saturating_sub(LETTERS / 5), first, last - LETTERS)) } else { first };
    let to = last.min(from + LETTERS);
    let mut text = String::new();
    let mut units = Vec::with_capacity(to - from + 1);
    let mut unit = 0;
    if from > first {
        text.push('…');
        unit += 1;
    }
    for c in &line[from..to] {
        units.push(unit);
        unit += c.len_utf16();
        text.push(*c);
    }
    units.push(unit);
    if to < last {
        text.push('…');
    }
    let within = |(begins, ends): (usize, usize)| {
        let (begins, ends) = (crate::between(begins, from, to), crate::between(ends, from, to));
        (ends > begins).then(|| (units[begins - from], units[ends - from]))
    };
    (text, marks.into_iter().filter_map(within).collect())
}

fn of(step: &J, here: Option<&str>, folder: &str) -> Option<Found> {
    if (step.str("kind"), step.str("state")) != (Some("step"), Some("done")) {
        return None;
    }
    let own = step.get(SEEKS);
    let here = here.or_else(|| own?.str("here")).unwrap_or(folder);
    let line = match step.str("verb")? {
        "run" => Some(step.str("what")?),
        "search" => own?.str("line"),
        _ => return None,
    };
    // Of an output that was cut the line at the cut is half of one.
    let out = step.str("out").unwrap_or_default();
    let mut lines: Vec<&str> = out.lines().map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let cut = step.num("cut").is_some_and(|cut| cut > 0.0);
    if cut && !lines.is_empty() {
        lines.remove(0);
    }
    if step.get("log").is_some() {
        lines.pop();
    }
    let mut found = match line {
        Some(line) => by_line(line, &lines, here, folder)?,
        None => by_tool(own?, &lines.join("\n"), here, folder)?,
    };
    found.more |= cut || step.get("log").is_some();
    Some(found)
}

/// What the command `line` found, by the lines it printed.
fn by_line(line: &str, printed: &[&str], here: &str, folder: &str) -> Option<Found> {
    // Most lines name no search at all.
    if !["grep", "rg", "ag", "ack", "find", "fd", "ls-files"].iter().any(|name| line.contains(name)) {
        return None;
    }
    let seeks = seeks(line)?;
    let base = seeks.folder.as_deref().map_or_else(|| here.to_owned(), |to| into_folder(here, to));
    if base.starts_with('?') {
        return None;
    }
    let printed: Vec<&str> = printed.iter().copied().filter(|line| !line.is_empty() && !seeks.aside(line)).collect();
    let more = seeks.most.is_some_and(|most| printed.len() >= most);
    let hits = if seeks.heading && !seeks.files { grep::read(&printed.join("\n"), ".", false).map(|read| read.hits).or_else(|| printed.is_empty().then(Vec::new))? } else { read(&seeks, &printed)? };
    if hits.iter().any(|hit| seeks.beside.iter().any(|commit| hit.path.starts_with(commit.as_str()))) {
        return None;
    }
    let hits = hits.into_iter().map(|hit| Hit { path: placed(&base, &hit.path, folder), ..hit }).collect();
    Some(Found { hits, places: !seeks.files, more, pattern: seeks.pattern, either: None })
}

/// The path of what was found from the folder `base`, as the chat in `folder`
/// says it.
fn placed(base: &str, path: &str, folder: &str) -> String {
    let path = path.strip_prefix("./").unwrap_or(path);
    let whole = if path.starts_with('/') { path.to_owned() } else { format!("{base}/{path}") };
    let mut parts: Vec<&str> = Vec::new();
    for part in whole.split('/').skip(1) {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    shown_path(&format!("/{}", parts.join("/")), folder)
}

/// A number with `ends` right behind it, and what follows.
fn number(text: &str, ends: char) -> Option<(u64, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).filter(|end| *end > 0)?;
    Some((text[..end].parse().ok()?, text[end..].strip_prefix(ends)?))
}

/// `path:12:text`, or with `-` where a line stands beside one: where the first
/// number between two such signs begins, that number, and the text.
fn between(line: &str, sign: char) -> Option<(usize, u64, &str)> {
    line.match_indices(sign).filter(|(at, _)| *at > 0).find_map(|(at, _)| number(&line[at + 1..], sign).map(|(number, text)| (at, number, text)))
}

/// What a search says in the lines it `printed`.
fn read(seeks: &Seeks, printed: &[&str]) -> Option<Vec<Hit>> {
    if seeks.files {
        let file = |line: &&str| Hit { path: (*line).to_owned(), line: None, text: None };
        return Some(printed.iter().filter(|line| **line != ".").map(file).collect());
    }
    let printed: Vec<&str> = printed.iter().copied().filter(|line| *line != "--").collect();
    if printed.is_empty() {
        return Some(Vec::new());
    }
    // Lines beside one that was found are told from it by its number alone.
    if seeks.around && !seeks.numbers {
        return None;
    }
    let under = |only: &str| printed.iter().all(|line| line.strip_prefix(only).is_some_and(|rest| only.ends_with('/') || rest.starts_with([':', '/', '-'])));
    let named = seeks.named.or_else(|| seeks.only.as_deref().map(under));
    let hit = |path: &str, line: Option<u64>, text: &str| {
        let text = if seeks.column { number(text, ':')?.1 } else { text };
        Some(Hit { path: path.to_owned(), line, text: Some(text.to_owned()) })
    };
    let mut hits = Vec::new();
    for line in &printed {
        let one = match named {
            // The one file it looked in has its name nowhere.
            Some(false) => {
                let path = seeks.only.as_deref()?;
                match (seeks.numbers, number(line, ':')) {
                    (false, _) => hit(path, None, line)?,
                    (true, Some((at, text))) => hit(path, Some(at), text)?,
                    (true, None) if seeks.around && number(line, '-').is_some() => continue,
                    (true, None) => return None,
                }
            }
            _ if seeks.numbers => {
                let found = between(line, ':');
                let beside = between(line, '-').filter(|_| seeks.around);
                match (found, beside) {
                    (Some((at, _, _)), Some((other, _, _))) if other < at => continue,
                    (None, Some(_)) => continue,
                    (Some((at, number, text)), _) => hit(&line[..at], Some(number), text)?,
                    (None, None) => return None,
                }
            }
            named => {
                let (path, text) = line.split_once(':').filter(|(path, _)| !path.is_empty())?;
                // Nothing says whether these are names, or one file's lines.
                if named.is_none() && (path.contains(char::is_whitespace) || !path.contains(['.', '/'])) {
                    return None;
                }
                hit(path, None, text)?
            }
        };
        hits.push(one);
    }
    Some(hits)
}

/// What a tool of the agent's own found, which was asked as `own` says.
fn by_tool(own: &J, out: &str, here: &str, folder: &str) -> Option<Found> {
    if here.starts_with('?') {
        return None;
    }
    let place = own.str("in").filter(|place| !place.is_empty());
    let files = own.flag("files");
    let within = place.filter(|_| own.flag("under"));
    let from = |path: &str| match within {
        // The one file it looked in goes by its name alone.
        Some(place) if place.rsplit('/').next() == Some(path) => placed(here, place, folder),
        Some(place) if !path.starts_with('/') => placed(here, &format!("{place}/{path}"), folder),
        _ => placed(here, path, folder),
    };
    let base = |hits: Vec<Hit>| hits.into_iter().map(|hit| Hit { path: from(&hit.path), ..hit }).collect::<Vec<_>>();
    let read = if files { None } else { grep::read(out, place.unwrap_or("."), false).or_else(|| grep::read(out, place?, true)) };
    let (hits, notes) = match read {
        Some(read) => (base(read.hits), read.notes),
        None => {
            let (hits, notes) = grep::listed(out)?;
            // Places in another form are no files, though they look like some.
            if !files && hits.iter().any(|hit| own.flag("places") || hit.path.contains(|c: char| c == ':' || c.is_whitespace())) {
                return None;
            }
            // A list of files, where places were asked for: these are all it
            // tells, unless there is nothing.
            return Some(Found { places: !files && hits.is_empty(), hits: base(hits), more: !notes.is_empty(), pattern: None, either: None });
        }
    };
    let pattern = |fold: bool| own.str("pattern").and_then(|pattern| Pattern::new(&[pattern.to_owned()], Written::Perl, Asked { fold, ..Asked::default() }));
    Some(Found { hits, places: true, more: !notes.is_empty(), pattern: pattern(false), either: pattern(true) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(verb: &str, what: &str, out: &str) -> J {
        J::obj().with("id", "s1").with("kind", "step").with("verb", verb).with("what", what).with("state", "done").with("out", out)
    }

    const HOME: &str = "/w/orbit";

    /// The counts, and each place as a client gets it.
    fn told(step: &J, here: Option<&str>) -> (String, Vec<String>) {
        let counts = counted(step, here, HOME).map_or("none".to_owned(), |counts| counts.text());
        (counts, all(step, here, HOME).map(|(hits, _)| hits.iter().map(J::text).collect()).unwrap_or_default())
    }

    fn ran(line: &str, out: &str) -> (String, Vec<String>) {
        told(&step("run", line, out), None)
    }

    #[test]
    fn a_command_that_searches_says_how_much_it_found_and_where() {
        let (counts, hits) = ran("grep -rn 'fn main' src | head -20", "src/a.rs:3:pub fn main() {\nsrc/a.rs:19:\t// fn main, fn main\nsrc/b/c.rs:1:fn main() {}\n");
        assert_eq!(counts, r#"{"files":2,"hits":3}"#);
        assert_eq!(
            hits,
            [
                r#"{"path":"src/a.rs","line":3,"text":"pub fn main() {","marks":[[4,11]]}"#,
                r#"{"path":"src/a.rs","line":19,"text":"// fn main, fn main","marks":[[3,10],[12,19]]}"#,
                r#"{"path":"src/b/c.rs","line":1,"text":"fn main() {}","marks":[[0,7]]}"#,
            ]
        );
        // It went into another folder first, and what it was told to look in
        // is the folder it stands in.
        let (counts, hits) = ran("cd web && rg -n App .", "./src/App.tsx:1:App\n./index.html:2:<App/>\n");
        assert_eq!((counts.as_str(), hits[0].as_str()), (r#"{"files":2,"hits":2}"#, r#"{"path":"web/src/App.tsx","line":1,"text":"App","marks":[[0,3]]}"#));
        let (_, hits) = told(&step("run", "rg -n App ../notes /tmp/x.rs", "../notes/a.md:1:App\n/tmp/x.rs:2:App\n"), Some("/w/orbit/web"));
        assert_eq!(hits.iter().map(|hit| hit[..24].to_owned()).collect::<Vec<_>>(), [r#"{"path":"notes/a.md","lin"#[..24].to_owned(), r#"{"path":"/tmp/x.rs","line"#[..24].to_owned()]);
        // Nothing is said of where it began: it may be anywhere.
        assert_eq!(told(&step("run", "rg -n App", "a.rs:1:App"), Some("?elsewhere")).0, "none");
    }

    #[test]
    fn one_file_that_was_searched_is_named_though_its_lines_are_not() {
        assert_eq!(ran("grep -n main src/a.rs", "3:fn main() {\n9:main();\n"), (r#"{"files":1,"hits":2}"#.into(), vec![r#"{"path":"src/a.rs","line":3,"text":"fn main() {","marks":[[3,7]]}"#.into(), r#"{"path":"src/a.rs","line":9,"text":"main();","marks":[[0,4]]}"#.into()]));
        assert_eq!(ran("grep main src/a.rs", "fn main() {\n").1, [r#"{"path":"src/a.rs","text":"fn main() {","marks":[[3,7]]}"#]);
        // The same words of a folder.
        assert_eq!(ran("grep -r main src", "src/a.rs:fn main() {\n").1, [r#"{"path":"src/a.rs","text":"fn main() {","marks":[[3,7]]}"#]);
        assert_eq!(ran("rg main src", "src/a.rs:fn main() {\nsrc/b.rs:a: main\n").1[1], r#"{"path":"src/b.rs","text":"a: main","marks":[[3,7]]}"#);
        // A pattern of the shell's may be one file or many.
        assert_eq!(ran("grep -n main src/*.rs", "3:fn main() {\n").0, "none");
        assert_eq!(ran("grep -n main src/*.rs", "src/a.rs:3:fn main() {\n").0, r#"{"files":1,"hits":1}"#);
        assert_eq!(ran("grep main src/*.rs", "let main: u8 = 1;\n").0, "none");
        assert_eq!(ran("grep main src/*.rs", "src/a.rs:let main: u8 = 1;\n").1, [r#"{"path":"src/a.rs","text":"let main: u8 = 1;","marks":[[4,8]]}"#]);
    }

    #[test]
    fn lines_beside_what_was_found_and_what_went_wrong_are_no_places() {
        let out = "src/a.rs-2-// 10:30:00\nsrc/a.rs:3:fn main() {\nsrc/a.rs-4-}\n--\nsrc/b.rs:7:main\ngrep: src/secret: Permission denied\n";
        assert_eq!(ran("grep -rn -C1 main src", out).0, r#"{"files":2,"hits":2}"#);
        assert_eq!(ran("grep -n -A1 main src/a.rs", "3:fn main() {\n4-}\n").0, r#"{"files":1,"hits":1}"#);
        assert_eq!(ran("grep -r -A1 main src", "src/a.rs:fn main() {\nsrc/a.rs-}\n").0, "none");
        assert_eq!(ran("rg --vimgrep main src", "src/a.rs:3:4:fn main() {\n").1, [r#"{"path":"src/a.rs","line":3,"text":"fn main() {","marks":[[3,7]]}"#]);
        assert_eq!(ran("rg -n --heading main", "src/a.rs\n3:fn main() {\n\nsrc/b.rs\n7:main\n").0, r#"{"files":2,"hits":2}"#);
        // What another program said among them, nobody takes for a place.
        assert_eq!(ran("rg -n main src", "src/a.rs:3:main\nsomething else happened\n").0, "none");
        assert_eq!(ran("git grep -n main HEAD", "HEAD:src/a.rs:3:main\n").0, "none");
    }

    #[test]
    fn a_search_that_finds_nothing_or_files_says_so_and_one_that_was_cut_may_have_more() {
        assert_eq!(ran("grep -rn main src", "").0, r#"{"files":0,"hits":0}"#);
        assert_eq!(ran("find . -name '*.rs' | head -3", "./src/a.rs\n./src/b.rs\n./build.rs\n"), (r#"{"files":3,"more":true}"#.into(), vec![r#"{"path":"src/a.rs"}"#.into(), r#"{"path":"src/b.rs"}"#.into(), r#"{"path":"build.rs"}"#.into()]));
        assert_eq!(ran("rg -l main", "src/$types.ts\nsrc/~x.ts\n"), (r#"{"files":2}"#.into(), vec![r#"{"path":"src/$types.ts"}"#.into(), r#"{"path":"src/~x.ts"}"#.into()]));
        assert_eq!(ran("rg -n main src | head -2", "src/a.rs:1:main\nsrc/a.rs:2:main\n").0, r#"{"files":1,"hits":2,"more":true}"#);
        // The line at the cut is half of one.
        let long = step("run", "rg -n main src", "rc/a.rs:1:main\nsrc/a.rs:2:main\nsrc/a.r").with("cut", 40.0).with("log", "/tmp/out.txt");
        assert_eq!(told(&long, None).0, r#"{"files":1,"hits":1,"more":true}"#);
        // One that failed, or goes on, has found nothing yet.
        for state in ["failed", "doing", "stopped"] {
            assert_eq!(told(&step("run", "rg -n main", "a.rs:1:main").with("state", state), None).0, "none");
        }
        assert_eq!(ran("cargo test", "a.rs:1:main").0, "none");
    }

    #[test]
    fn a_tool_of_the_agents_own_says_it_too() {
        let asked = |own: J, out: &str| told(&step("search", "main", out).with(SEEKS, own), None);
        let main = || J::obj().with("pattern", "main");
        // Written small, found large: then so in all lines.
        assert_eq!(asked(main(), "src/a.rs:3: fn Main() {\nsrc/a.rs:4: main\n"), (r#"{"files":1,"hits":2}"#.into(), vec![r#"{"path":"src/a.rs","line":3,"text":"fn Main() {","marks":[[3,7]]}"#.into(), r#"{"path":"src/a.rs","line":4,"text":"main","marks":[[0,4]]}"#.into()]));
        assert_eq!(asked(main(), "Found 2 matches\n/w/orbit/src/a.rs:\n  Line 3: main()\n  Line 9: main\n\n(Results are truncated.)").0, r#"{"files":1,"hits":2,"more":true}"#);
        assert_eq!(asked(main().with("in", "src/a.rs"), "3:main\n").1, [r#"{"path":"src/a.rs","line":3,"text":"main","marks":[[0,4]]}"#]);
        assert_eq!(asked(main(), "Found 2 files\nsrc/a.rs\n/w/orbit/src/b.rs"), (r#"{"files":2}"#.into(), vec![r#"{"path":"src/a.rs"}"#.into(), r#"{"path":"src/b.rs"}"#.into()]));
        assert_eq!(asked(main(), "No matches found").0, r#"{"files":0,"hits":0}"#);
        assert_eq!(asked(J::obj().with("files", true), "No files found").0, r#"{"files":0}"#);
        assert_eq!(asked(main(), "The folder is not there, look at /w instead").0, "none");
        // One that tells places never names files alone.
        assert_eq!(asked(main().with("places", true), "src/a.rs-2-main").0, "none");
        assert_eq!(asked(main(), "src/a.rs:main").0, "none");
        // Pi says what it found from where it looked.
        let under = |place: &str| main().with("in", place).with("under", true);
        assert!(asked(under("src"), "b/a.rs:3: main\n").1[0].starts_with(r#"{"path":"src/b/a.rs","line":3"#));
        assert!(asked(under("/w/orbit/src/a.rs"), "a.rs:3: main\n").1[0].starts_with(r#"{"path":"src/a.rs","line":3"#));
        // Where it began is known by the step alone, later.
        assert_eq!(told(&step("run", "rg -n main", "a.rs:3:main").with(SEEKS, J::obj().with("here", "/w/orbit/web")), None).1, [r#"{"path":"web/a.rs","line":3,"text":"main","marks":[[0,4]]}"#]);
        // A command the agent tells as a search is read as one.
        assert_eq!(asked(J::obj().with("line", "rg -n main src"), "src/a.rs:3:main\n").0, r#"{"files":1,"hits":1}"#);
        // Without a word of what it is, its output stays what it is.
        assert_eq!(told(&step("search", "main", "src/a.rs:3:main"), None).0, "none");
    }

    #[test]
    fn a_long_line_is_shown_where_it_was_found_and_marks_count_as_clients_do() {
        let long = format!("{}needle{}", "x".repeat(3_000), "y".repeat(3_000));
        let (_, hits) = ran("grep -n needle dist/app.js", &format!("1:{long}\n"));
        let hit = J::parse(&hits[0]).unwrap();
        let text = hit.str("text").unwrap();
        assert!(text.starts_with("…xxx") && text.ends_with("yyy…") && text.chars().count() == LETTERS + 2, "{text}");
        assert_eq!(hit.get("marks").unwrap().text(), "[[101,107]]");
        // A letter of two units before it, and blanks that are taken away.
        let (_, hits) = ran("grep -n güneş notes.md", "4:   🌞 güneş doğdu  \n");
        assert_eq!(hits, [r#"{"path":"notes.md","line":4,"text":"🌞 güneş doğdu","marks":[[3,8]]}"#]);
        // Of very many the first are told.
        let many = (1..=700).map(|n| format!("a.rs:{n}:x\n")).collect::<String>();
        let step = step("run", "grep -Hn x a.rs", &many);
        assert_eq!(counted(&step, None, HOME).unwrap().text(), r#"{"files":1,"hits":700}"#);
        let (hits, more) = all(&step, None, HOME).unwrap();
        assert_eq!((hits.len(), more), (MOST, 200));
    }
}
