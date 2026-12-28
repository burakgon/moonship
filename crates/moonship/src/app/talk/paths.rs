//! The files an answer names are links (0.48), in plain words and in code,
//! where they are there: the chat's program looks, on the computer it runs
//! on, also for one that is named only in part (0.51). It is asked once for
//! each answer that comes near the view, and again once its turn is over: a
//! file may be made meanwhile. Where several are called so, a press asks
//! which, and none is opened on a guess.

use super::feed::Body;
use super::markdown::{Block, CODE, Span};
use super::model::Item;
use super::pulls::numbers;
use super::text::Laid;
use super::view::{Hit, Talk, Want, linked};
use crate::app::connection::Connection;
use crate::chat::js::J;
use crate::chat::paths::{ANSWERS, begins_at, ends_at};
use std::collections::HashMap;
use std::fmt::Write;

/// The member of an answer that this window keeps them in. Its last has
/// `all` where the program looked at every name of it, also in code: what is
/// not told is no file then.
const NAMED: &str = "named";
/// What a link to one of several files begins with: the line comes next, how
/// many more there are, and their paths, each on a line.
const SEVERAL: &str = "several:";

#[derive(Debug, Default)]
pub struct Paths {
    /// The answers that were asked for, each by its change, and whether its
    /// turn was over then.
    asked: HashMap<String, (u64, bool)>,
}

impl Talk {
    /// Whether the turn of an answer is over.
    pub(super) fn told_out(&self, item: &Item) -> bool {
        item.turn.is_none() || self.conv.running().is_none_or(|turn| item.turn.as_ref() != Some(&turn.id))
    }

    /// Asks which files the answers near the view name, a screen either way;
    /// one question at a time.
    pub(super) fn ask_paths(&mut self, room: f64) {
        if !self.conv.ready || !self.conv.hello.flag("paths") || self.asked.iter().any(|(_, request)| request.str("do") == Some("paths")) {
            return;
        }
        let (from, to) = (self.top - room, self.top + 2. * room);
        let Some((_, built)) = &self.built else { return };
        let near = built.rows.iter().filter(|row| matches!(row.body, Body::Text { .. }) && row.y + row.height >= from && row.y <= to);
        let mut of = Vec::new();
        // What a sub-agent came back with names files as an answer does.
        for item in near.filter_map(|row| self.conv.get(&row.id).filter(|item| (item.kind == "text" || row.reports()) && !item.open())) {
            let now = (item.rev, self.told_out(item));
            if of.len() == ANSWERS || self.paths.asked.get(&item.id) == Some(&now) {
                continue;
            }
            self.paths.asked.insert(item.id.clone(), now);
            of.push(J::from(item.id.as_str()));
        }
        if !of.is_empty() {
            self.ask(J::obj().with("do", "paths").with("of", J::Arr(of)));
        }
    }

    /// The program's answer: those a press opens from here become links.
    /// What came near the view meanwhile is asked for as it is drawn next.
    pub(super) fn paths_told(&mut self, answer: &J) {
        let place = self.place();
        for (id, files) in answer.get("paths").map(J::members).unwrap_or_default() {
            let mut files: Vec<J> = files.as_arr().iter().filter_map(|file| opened(file, |path| place.opens(path))).collect();
            // It is said only where some code may have been taken for a file.
            if answer.flag("names") && self.conv.get(id).is_some_and(|item| super::feed::written(item).contains('`')) {
                files.push(J::obj().with("all", true));
            }
            let files = self.conv.keep(id, NAMED, J::Arr(files));
            if let Some(rev) = self.numbers_told(id, answer).or(files)
                && let Some(asked) = self.paths.asked.get_mut(id)
            {
                asked.0 = rev;
            }
        }
    }

    /// Asks which of several files is meant, where the pointer is.
    pub(super) fn ask_which(&mut self, link: &str) {
        let Some(several) = several(link) else { return };
        let mut lines: Vec<(String, bool, String)> = several.paths.iter().map(|path| (self.short(path), false, format!("named:{}:{path}", several.line))).collect();
        if several.more > 0 {
            lines.push((format!("{} more are called so", several.more), false, super::access::NOT.to_owned()));
        }
        self.wants.push(Want::Pick(self.terminal, lines, None));
    }

    /// The one chosen of them: its key as `ask_which` gave it.
    pub(super) fn which(&mut self, key: &str) {
        let Some((line, path)) = key.strip_prefix("named:").and_then(|rest| rest.split_once(':')) else { return };
        let line = line.parse().unwrap_or(1);
        self.press_file(path, line);
    }

    /// Where the file at `path` is, as short as that can be said here: from
    /// the chat's folder, else from the home.
    fn short(&self, path: &str) -> String {
        let folder = self.folder();
        if let Some(inside) = path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')).filter(|_| !folder.is_empty()) {
            return inside.to_owned();
        }
        let home = std::env::var("HOME").ok().filter(|home| home.len() > 1 && !self.route.remote());
        home.and_then(|home| path.strip_prefix(home.trim_end_matches('/')).filter(|rest| rest.starts_with('/')).map(|rest| format!("~{rest}"))).unwrap_or_else(|| path.to_owned())
    }

    /// What a rest on a link says that leads to no one file yet, or to an
    /// issue or a pull request.
    pub(super) fn tip_of_link(&self, link: &str) -> Option<String> {
        let which = several(link).map(|several| format!("{} files are called so: a press asks which", several.paths.len() + several.more));
        which.or_else(|| self.tip_of_number(link)).or_else(|| self.tip_of_address(link))
    }

    /// What a rest on a link to a file says: which it is, as its words may
    /// name it only in part.
    pub(super) fn tip_of_file(&self, path: &str, line: usize) -> String {
        let (whole, _) = self.file_named(path);
        let short = self.short(&whole);
        if line > 1 { format!("{short}:{line}") } else { short }
    }
}

impl super::Talks {
    /// The files that `link` in the chat of `terminal` is to one of, each as
    /// a menu names it with what a press on it is: none of any other link.
    pub fn several(&self, route: &Connection, terminal: u32, link: &str) -> Vec<(String, Hit)> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|talk| talk.terminal == terminal && talk.route.same(route));
        let all = talk.and_then(|talk| Some((talk, several(link)?)));
        all.map(|(talk, several)| several.paths.iter().map(|path| (talk.short(path), Hit::File((*path).to_owned(), several.line))).collect()).unwrap_or_default()
    }
}

/// What is left of `file` where only what `opens` can be reached: a choice of
/// those, or the one.
fn opened(file: &J, opens: impl Fn(&str) -> bool) -> Option<J> {
    let mut several: Vec<&str> = file.arr("several").iter().filter_map(J::as_str).filter(|path| opens(path)).collect();
    if several.is_empty() {
        several.extend(file.str("path").filter(|path| opens(path)));
    }
    let one = J::obj().with("words", file.str("words")?).with("line", file.num("line").unwrap_or(1.));
    match several[..] {
        [] => None,
        [path] => Some(one.with("path", path)),
        _ => Some(one.with("several", J::Arr(several.into_iter().map(J::from).collect())).with("more", file.num("more").unwrap_or(0.))),
    }
}

/// The files a link is to one of.
#[derive(Debug, PartialEq)]
pub struct Several<'l> {
    pub paths: Vec<&'l str>,
    pub line: usize,
    more: usize,
}

/// Those of `link`, where it is to one of several.
pub fn several(link: &str) -> Option<Several<'_>> {
    let mut parts = link.strip_prefix(SEVERAL)?.splitn(3, ':');
    let mut number = || parts.next()?.parse::<usize>().ok();
    let (line, more) = (number()?, number()?);
    Some(Several { paths: parts.next()?.lines().collect(), line, more })
}

/// Whether what `item` names was looked for in all of its words: code that
/// only reads as a path is no file then.
pub fn told(item: &Item) -> bool {
    item.j.arr(NAMED).last().is_some_and(|last| last.flag("all"))
}

/// Whether files that `item` names were told.
pub fn named(item: &Item) -> bool {
    !item.j.arr(NAMED).is_empty()
}

/// Makes links of the words in `blocks` that name the files of `item`.
pub fn link(blocks: &mut [Block], item: &Item) {
    let to = |file: &J| {
        let line = file.num("line").unwrap_or(1.);
        let link = match file.str("path") {
            Some(path) => format!("{path}#L{line}"),
            None => format!("{SEVERAL}{line}:{}:{}", file.num("more").unwrap_or(0.), file.arr("several").iter().filter_map(J::as_str).collect::<Vec<_>>().join("\n")),
        };
        Some((file.str("words")?.to_owned(), link))
    };
    let mut files: Vec<(String, String)> = item.j.arr(NAMED).iter().filter_map(to).collect();
    if !files.is_empty() {
        files.sort_by_key(|(words, _)| std::cmp::Reverse(words.len()));
        each_span(blocks, &|span| named_in(span, &files));
    }
}

/// Every span of `blocks` as `parts` makes it of one or several.
pub(super) fn each_span(blocks: &mut [Block], parts: &dyn Fn(Span) -> Vec<Span>) {
    let all = |spans: &mut Vec<Span>| *spans = std::mem::take(spans).into_iter().flat_map(parts).collect();
    for block in blocks {
        match block {
            Block::Paragraph(spans) | Block::Heading(_, spans) => all(spans),
            Block::Quote(blocks) | Block::Callout { blocks, .. } => each_span(blocks, parts),
            Block::Folded { title, blocks, .. } => {
                all(title);
                each_span(blocks, parts);
            }
            Block::List { items, .. } => items.iter_mut().for_each(|item| each_span(&mut item.blocks, parts)),
            Block::Notes(notes) => notes.iter_mut().for_each(|note| each_span(&mut note.blocks, parts)),
            Block::Table { head, rows, .. } => head.iter_mut().chain(rows.iter_mut().flatten()).for_each(all),
            Block::Code { .. } | Block::Formula { .. } | Block::Rule | Block::Page(_) => {}
        }
    }
}

/// The parts of a span, those of its words that name a file as links to it.
fn named_in(mut span: Span, files: &[(String, String)]) -> Vec<Span> {
    let named = |words: &str| files.iter().find(|(one, _)| one == words).map(|(_, to)| to.clone());
    match &span.link {
        _ if span.drawn.is_some() => {}
        // Written as a link: to the file its target names.
        Some(target) => span.link = named(target).or(span.link),
        // Code is the name of one whole or not at all.
        None if span.style & CODE != 0 => span.link = named(span.text.trim()),
        None => return apart(span, files),
    }
    vec![span]
}

/// The span with each of the words in it that name a file as one of its own,
/// a link to that at its line.
fn apart(span: Span, files: &[(String, String)]) -> Vec<Span> {
    let text = &span.text;
    let (mut places, mut at) = (Vec::new(), 0);
    while let Some(first) = text[at..].chars().next() {
        let named = files.iter().find(|(words, _)| text[at..].starts_with(words) && begins_at(text, at) && ends_at(text, at + words.len()));
        at += named.map_or(first.len_utf8(), |(words, _)| words.len());
        places.extend(named.map(|(words, to)| (at - words.len()..at, to.clone())));
    }
    parted(&span, places)
}

/// `span` in parts, with a link at each of `links`, which follow each other.
pub(super) fn parted(span: &Span, links: Vec<(std::ops::Range<usize>, String)>) -> Vec<Span> {
    let text = &span.text;
    let part = |from: usize, to: usize, link: Option<String>| Span {
        text: text[from..to].to_owned(),
        style: span.style,
        link,
        src: span.src + from,
        end: if to == text.len() { span.end } else { span.src + to },
        drawn: None,
    };
    let (mut parts, mut from) = (Vec::new(), 0);
    for (words, to) in links {
        if from < words.start {
            parts.push(part(from, words.start, None));
        }
        from = words.end;
        parts.push(part(words.start, words.end, Some(to)));
    }
    if from < text.len() {
        parts.push(part(from, text.len(), None));
    }
    parts
}

/// The links in a row's words, for the control channel's `describe`.
pub fn describe(laid: &Laid, id: &str, x: i32, y: i32, scale: f64, out: &mut String) {
    let px = |v: f64| (v * scale).round() as i32;
    for line in &laid.lines {
        for run in &line.runs {
            let place = format!("{} {} {} {}", x + px(line.x + run.x), y + px(line.y), px(run.width), px(line.height));
            let Some(link) = &run.link else { continue };
            if let Some(several) = several(link) {
                let _ = writeln!(out, "talk-which {id} {place} {} {}", several.paths.len() + several.more, run.text);
            } else if let Some(url) = numbers::of(link) {
                let _ = writeln!(out, "talk-number {id}/{url} {place} {}", run.text);
            } else if let Some((path, at)) = linked(link) {
                let _ = writeln!(out, "talk-file {id} {place} {path} {at}");
            } else {
                let _ = writeln!(out, "talk-link {id}/{link} {place} {}", run.text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::talk::markdown;

    /// The links `text` shows, once the program told of these `files`.
    fn links(text: &str, files: &[J]) -> Vec<String> {
        let item = Item::of(J::obj().with("id", "i1").with("kind", "text").with("text", text).with(NAMED, J::Arr(files.to_vec())), 1).unwrap();
        let mut blocks = markdown::parse(text, false);
        link(&mut blocks, &item);
        fn all(blocks: &[Block], out: &mut Vec<Span>) {
            for block in blocks {
                match block {
                    Block::Paragraph(spans) | Block::Heading(_, spans) => out.extend(spans.iter().cloned()),
                    Block::List { items, .. } => items.iter().for_each(|item| all(&item.blocks, out)),
                    Block::Table { rows, .. } => out.extend(rows.iter().flatten().flatten().cloned()),
                    _ => {}
                }
            }
        }
        let mut spans = Vec::new();
        all(&blocks, &mut spans);
        for span in &spans {
            assert!(text[span.src..].trim_start_matches('`').starts_with(&span.text), "{span:?}");
        }
        spans.iter().filter_map(|span| Some(format!("{} > {}", span.text, span.link.as_ref()?))).collect()
    }

    fn file(words: &str) -> J {
        J::obj().with("words", words).with("path", format!("/w/{}", words.split([':', '#']).next().unwrap())).with("line", 7u64)
    }

    #[test]
    fn what_names_a_file_is_a_link_in_words_and_in_code_and_parts_of_words_stay() {
        assert_eq!(links("Look at src/a.rs, src/a.rs:7 and **src/a.rs**.", &[file("src/a.rs"), file("src/a.rs:7")]), ["src/a.rs > /w/src/a.rs#L7", "src/a.rs:7 > /w/src/a.rs#L7", "src/a.rs > /w/src/a.rs#L7"]);
        assert_eq!(links("- `src/a.rs` and [src/a.rs](b.rs)\n- x/src/a.rs or src/a.rs2, `cat src/a.rs`", &[file("src/a.rs")]), ["src/a.rs > /w/src/a.rs#L7", "src/a.rs > b.rs"]);
        assert_eq!(links("| File |\n|---|\n| src/a.rs |", &[file("src/a.rs")]), ["src/a.rs > /w/src/a.rs#L7"]);
        // By its name alone, and by the target of a link.
        assert_eq!(links("In a.rs, not in ba.rs or a.rst: [here](src/a.rs#L7)", &[file("a.rs"), file("src/a.rs#L7")]), ["a.rs > /w/a.rs#L7", "here > /w/src/a.rs#L7"]);
        assert!(links("Look at src/a.rs and `src/a.rs`", &[]).is_empty());
        let to = "/w/my notes/a.md#L7";
        assert_eq!(linked(to), Some(("/w/my notes/a.md".into(), 7)));
    }

    #[test]
    fn a_name_of_several_files_leads_to_a_choice_of_those_that_open_from_here() {
        let told = J::obj().with("words", "mod.rs:7").with("line", 7u64).with("several", J::Arr(["/w/a/mod.rs", "/x/mod.rs", "/w/b c/mod.rs"].map(J::from).to_vec())).with("more", 4u64);
        let kept = |opens: &[&str]| opened(&told, |path| opens.iter().any(|folder| path.starts_with(folder)));
        let all = links("In `mod.rs:7`", &[kept(&["/w", "/x"]).unwrap()]);
        let link = all[0].strip_prefix("mod.rs:7 > ").unwrap();
        assert_eq!(several(link), Some(Several { paths: vec!["/w/a/mod.rs", "/x/mod.rs", "/w/b c/mod.rs"], line: 7, more: 4 }));
        assert_eq!(linked(link), None);
        // Of those only one is reached: no choice is left.
        assert_eq!(links("mod.rs:7", &[kept(&["/x"]).unwrap()]), ["mod.rs:7 > /x/mod.rs#L7"]);
        assert_eq!(kept(&["/none"]), None);
        // The one it names as it is written, where its turn worked on another.
        assert_eq!(opened(&told.clone().with("path", "/w/mod.rs"), |_| true).unwrap().arr("several").len(), 3);
        assert!(several("https://example.com").is_none() && several("several:x").is_none());
    }

    #[test]
    fn code_is_taken_for_a_file_until_it_was_looked_for() {
        let item = |named: Vec<J>| Item::of(J::obj().with("id", "i1").with("kind", "text").with("text", "`a.b`").with(NAMED, J::Arr(named)), 1).unwrap();
        assert!(!told(&item(vec![])) && !told(&item(vec![file("a.rs")])));
        assert!(told(&item(vec![file("a.rs"), J::obj().with("all", true)])));
    }
}
