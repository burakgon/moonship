//! What a step opens to beside what came of it (0.53): the lines it read,
//! with their numbers and in the colours of their file, what a tool was given,
//! name by name, and the pages a search of the web found. All of it is asked
//! for as the step is opened.

use super::feed::Act;
use super::model::Item;
use super::text::Laid;
use crate::app::pane::thousands;
use crate::chat::js::J;
use std::fmt::Write as _;

/// How many of the lines a step read stand there at first.
pub(super) const FIRST: usize = 24;

/// Whether the step has any of it, here or with its program.
pub(super) fn has(item: &Item) -> bool {
    item.kind == "step" && (item.j.get("lines").is_some() || item.j.get("input").is_some() || !item.j.arr("links").is_empty())
}

/// Whether its program has more of it than is here.
pub fn lacks(item: &Item) -> bool {
    let brief = item.j.get("lines").is_some() && item.str("diff").is_empty() || item.j.get("input") == Some(&J::Bool(true)) || item.j.arr("links").len() >= 10;
    item.kind == "step" && brief && !item.whole
}

/// The lines a step read as a change in which nothing came or went: they are
/// drawn, chosen and looked through as one.
pub(super) fn heard(item: &mut J) {
    if item.str("kind") != Some("step") {
        return;
    }
    let Some(read) = item.remove("read").and_then(|read| read.as_str().map(str::to_owned)) else { return };
    let from = item.get("lines").and_then(|lines| lines.num("from")).map_or(1, |from| from.max(1.) as u64);
    let count = read.lines().count();
    let mut lines = format!("@@ -{from},{count} +{from},{count} @@\n");
    for line in read.lines() {
        let _ = writeln!(lines, " {line}");
    }
    item.set("diff", lines);
}

/// Whether what stands in the place of a change is what the step read.
pub(super) fn read(item: &Item) -> bool {
    item.kind == "step" && item.j.get("lines").is_some()
}

/// What stands under the first of them, and what a press on it does.
pub(super) fn rest(item: &Item, laid: &Laid, of: usize) -> Option<(String, Act)> {
    let shown = laid.lines.iter().filter(|line| line.goes_on.is_none()).count();
    let left = of.saturating_sub(shown);
    (left > 0).then(|| (format!("{} more {}", thousands(left), if left == 1 { "line" } else { "lines" }), Act::Whole(item.id.clone())))
}

/// `words` as they are, among those that are Markdown.
fn code(words: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in words.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let air = if words.starts_with('`') || words.ends_with('`') { " " } else { "" };
    format!("{fence}{air}{words}{air}{fence}")
}

fn block(language: &str, words: &str) -> String {
    let mut fence = "```".to_owned();
    while words.contains(&fence) {
        fence.push('`');
    }
    format!("{fence}{language}\n{}\n{fence}\n", words.trim_end_matches('\n'))
}

/// What the tool was given, in Markdown: each value under its name, one of a
/// line beside it, and what holds others as JSON.
pub(super) fn input(item: &Item) -> String {
    let Some(input) = item.j.get("input").filter(|input| !matches!(input, J::Bool(_) | J::Null)) else { return String::new() };
    let J::Obj(members) = input else {
        return match input.as_str() {
            Some(words) => block("", words),
            None => block("json", &input.pretty()),
        };
    };
    let mut out = String::new();
    for (name, value) in members {
        let name = code(name);
        match value {
            J::Str(words) if words.trim().is_empty() => drop(write!(out, "{name}  –\n\n")),
            J::Str(words) if words.contains('\n') || words.len() > 200 => drop(write!(out, "{name}\n\n{}\n", block("", words))),
            J::Str(words) => drop(write!(out, "{name}  {}\n\n", plain(words))),
            J::Arr(all) if !all.is_empty() => drop(write!(out, "{name}\n\n{}\n", block("json", &value.pretty()))),
            J::Obj(all) if !all.is_empty() => drop(write!(out, "{name}\n\n{}\n", block("json", &value.pretty()))),
            other => drop(write!(out, "{name}  {}\n\n", other.text())),
        }
    }
    out
}

/// Words of one line in which nothing is Markdown.
fn plain(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The pages a search found, each a link with its host after it.
pub(super) fn links(item: &Item) -> String {
    let mut out = String::new();
    for page in item.j.arr("links") {
        let Some(url) = page.str("url") else { continue };
        let host = url.split_once("://").map_or(url, |(_, rest)| rest).split(['/', '?', '#']).next().unwrap_or_default();
        let host = host.strip_prefix("www.").unwrap_or(host);
        let title = page.str("title").filter(|title| !title.trim().is_empty()).unwrap_or(host);
        let _ = writeln!(out, "- [{}](<{}>) · {}", plain(title), url.replace('>', "%3E").replace('<', "%3C"), plain(host));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::feed::{self, Body, Built, Cache, Opened};
    use super::super::model::Conversation;
    use super::*;

    fn step(rest: &str) -> Conversation {
        let mut conv = Conversation::default();
        conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{{"id":"s","kind":"step","at":1,"title":"Read","state":"done",{rest}}}]}}"#)).unwrap());
        conv
    }

    fn opened(conv: &Conversation, whole: bool) -> Built {
        let mut opened = Opened::default();
        opened.toggle(&Act::Step("s".into()));
        if whole {
            opened.whole.insert("s".into());
        }
        feed::build(conv, &mut Cache::default(), &opened, 700., 0.)
    }

    fn says(built: &Built) -> Vec<String> {
        built.rows.iter().filter_map(|row| match &row.body {
            Body::Change { laid, more } => Some(std::iter::once(super::super::change::words(laid)).chain(more.clone()).collect::<Vec<_>>().join("\n")),
            Body::Thought { laid } => Some(laid.lines.iter().map(feed::line_text).collect::<Vec<_>>().join("\n")),
            _ => None,
        }).collect()
    }

    #[test]
    fn a_step_that_read_opens_to_the_lines_with_their_numbers_as_they_come() {
        let mut conv = step(r#""verb":"read","what":"src/orbit.rs","lines":{"from":118,"count":40,"of":612}"#);
        assert!(has(conv.get("s").unwrap()) && lacks(conv.get("s").unwrap()));
        assert!(says(&opened(&conv, false)).is_empty());
        let read: String = (118..158).map(|n| format!("let a{n} = 1;\\n")).collect();
        conv.whole(&J::parse(&format!(r#"{{"item":{{"id":"s","kind":"step","at":1,"title":"Read","state":"done","verb":"read","what":"src/orbit.rs","lines":{{"from":118,"count":40,"of":612}},"read":"{read}"}}}}"#)).unwrap());
        assert!(!lacks(conv.get("s").unwrap()));
        let first = says(&opened(&conv, false)).remove(0);
        assert!(first.starts_with("118   let a118 = 1;") && first.ends_with("141   let a141 = 1;\n16 more lines"), "{first}");
        let all = says(&opened(&conv, true)).remove(0);
        assert!(all.ends_with("157   let a157 = 1;"), "{all}");
    }

    #[test]
    fn what_a_tool_was_given_stands_name_by_name_and_is_no_markdown() {
        let mut conv = step(r#""verb":"tool","input":true"#);
        assert!(lacks(conv.get("s").unwrap()));
        conv.whole(&J::parse(r#"{"item":{"id":"s","kind":"step","at":1,"title":"Create","state":"done","verb":"tool","input":{"title":"*Mend* the [list]","draft":false,"body":"One\nTwo","labels":["bug",{"a":1}]}}}"#).unwrap());
        let said = says(&opened(&conv, false)).join("\n");
        assert!(said.contains("title") && said.contains("*Mend* the [list]") && said.contains("draft  false") && said.contains("\"bug\","), "{said}");
    }

    #[test]
    fn the_pages_a_search_found_are_links_by_their_titles() {
        let conv = step(r#""verb":"search","links":[{"title":"The [Orbit] guide","url":"https://www.example.org/a(b)"},{"title":"","url":"https://example.com/x"}]"#);
        let said = says(&opened(&conv, false)).join("\n");
        assert!(said.contains("The [Orbit] guide · example.org") && said.contains("example.com"), "{said}");
    }
}
