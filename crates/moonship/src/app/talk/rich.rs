//! What is copied of a conversation, for a mail or a document: the same words
//! as HTML, with what is bold, their lists, links and tables, beside the
//! Markdown they were written in. Whatever takes only text is given that.

use super::markdown::{self, Align, BOLD, Block, CODE, FORMULA, ITALIC, MARK, NOTE, SMALL, STRIKE, SUB, SUP, Span, UNDER};
use super::model::Item;
use super::{feed, visual};
use desktop::window::View;
use std::ops::Range;

/// The looks of what a mail or a document would show as any other words, in
/// colours that are read on white and on black, as the page they are pasted
/// into has none of the chat's.
const LETTERS: &str = "font-family:Menlo,Consolas,monospace";
const CODE_BOX: &str = "background-color:#f6f8fa;color:#1f2328;padding:8px 12px;white-space:pre-wrap";
const CELL: &str = "border:1px solid #d0d7de;padding:6px 12px;vertical-align:top";
const HEAD: &str = "background-color:#f6f8fa;color:#1f2328;font-weight:600";

/// What any of it begins with: the letters are UTF-8.
pub const BEGINS: &str = "<meta charset=\"utf-8\">";

/// What goes to the clipboard: words as they were written, and as HTML where
/// that says more than they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    pub html: Option<String>,
}

impl Copied {
    /// All that `item` says, `text` as it was written. A step's is what it
    /// ran, which has no look.
    pub fn of(item: &Item, text: String) -> Copied {
        Copied { html: if item.kind == "step" { None } else { html(&read(item)) }, text }
    }

    pub fn put(&self, view: View) -> Result<(), String> {
        match &self.html {
            Some(html) => view.set_pasteboard_words(&self.text, html),
            None => view.set_pasteboard_text(&self.text),
        }
    }
}

/// Words alone.
impl From<String> for Copied {
    fn from(text: String) -> Copied {
        Copied { text, html: None }
    }
}

/// The words of an item as they are read, a step's those a sub-agent came
/// back with: without the pages an answer shows, and nothing of one that is
/// no text.
pub fn read(item: &Item) -> Vec<Block> {
    let mut blocks = match item.kind.as_str() {
        "user" => markdown::typed(item.str("text"), 0),
        "text" | "step" => visual::blocks(feed::written(item), item.open()),
        "thought" => markdown::parse(item.str("text"), item.open()),
        _ => vec![],
    };
    blocks.retain(|block| !matches!(block, Block::Page(_)));
    blocks
}

/// Words that have no look of their own, as they stand between others that
/// do; or lines in letters that are all as wide.
pub fn plainly(text: &str, code: bool) -> Option<Block> {
    let span = || Span { text: text.to_owned(), ..Span::default() };
    let lines = || (0..=text.matches('\n').count()).collect();
    (!text.is_empty()).then(|| if code { Block::Code { lang: String::new(), text: text.to_owned(), lines: lines(), name: String::new(), open: false, closed: true } } else { Block::Paragraph(vec![span()]) })
}

/// Lines in letters that are all as wide.
pub fn code(text: &str) -> Option<String> {
    let mut out = format!("{BEGINS}<pre>");
    escaped(text, &mut out);
    out += "</pre>";
    Some(out)
}

/// `blocks` as HTML, where that says more than their words alone: nothing for
/// code by itself, nor for a paragraph that has no look.
pub fn html(blocks: &[Block]) -> Option<String> {
    let plain = match blocks {
        [] | [Block::Code { .. }] => true,
        [Block::Paragraph(spans)] => spans.iter().all(|span| !looks(span)) || matches!(&spans[..], [one] if one.style == CODE && one.link.is_none()),
        _ => false,
    };
    if plain {
        return None;
    }
    let mut out = BEGINS.to_owned();
    put(blocks, &mut out);
    Some(out)
}

/// Whether a span looks otherwise than the words around it, or leads
/// somewhere.
fn looks(span: &Span) -> bool {
    span.style & (BOLD | ITALIC | STRIKE | CODE | UNDER | SUB | SUP | MARK | SMALL | NOTE | FORMULA) != 0 || address(span).is_some()
}

/// Where a link of it leads from outside of the chat, too: not a file of the
/// agent's computer, nor another part of the answer.
fn address(span: &Span) -> Option<&str> {
    span.link.as_deref().filter(|link| ["https://", "http://", "mailto:"].iter().any(|begins| link.get(..begins.len()).is_some_and(|start| start.eq_ignore_ascii_case(begins))))
}

fn put(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Paragraph(spans) => tagged("p", spans, out),
            Block::Heading(level, spans) => tagged(["h1", "h2", "h3", "h4", "h5", "h6"][usize::from(level.clamp(&1, &6) - 1)], spans, out),
            Block::Code { text, .. } | Block::Formula { text, .. } => {
                *out += &format!("<pre style=\"{LETTERS};{CODE_BOX}\"><code>");
                escaped(text, out);
                *out += "</code></pre>";
            }
            Block::Quote(inner) => {
                *out += "<blockquote>";
                put(inner, out);
                *out += "</blockquote>";
            }
            Block::Callout { kind, blocks } => {
                *out += &format!("<blockquote><p><strong>{}</strong></p>", kind.word());
                put(blocks, out);
                *out += "</blockquote>";
            }
            Block::Folded { title, blocks, .. } => {
                if !title.is_empty() {
                    tagged("p", title, out);
                }
                put(blocks, out);
            }
            Block::List { ordered, start, items } => list(*ordered, *start, items, out),
            Block::Notes(notes) => {
                for note in notes {
                    *out += "<p><sup>";
                    worded(&note.name, true, out);
                    *out += "</sup> ";
                    inside(&note.blocks, out);
                }
            }
            Block::Rule => *out += "<hr>",
            // They are in no words that are copied: a picture is read there as
            // the words it was written in.
            Block::Page(_) | Block::Pictures(_) => {}
            Block::Table { align, head, rows } => table(align, head, rows, out),
        }
    }
}

fn list(ordered: bool, start: u32, items: &[markdown::Item], out: &mut String) {
    *out += &match (ordered, start) {
        (true, 1) => "<ol>".to_owned(),
        (true, start) => format!("<ol start=\"{start}\">"),
        (false, _) => "<ul>".to_owned(),
    };
    for item in items {
        // One's own numbers stay as they were typed.
        let number = item.mark.trim_end_matches(|c: char| !c.is_ascii_digit());
        *out += &if ordered && !number.is_empty() { format!("<li value=\"{number}\">") } else { "<li>".to_owned() };
        *out += match item.check {
            Some(true) => "☑ ",
            Some(false) => "☐ ",
            None => "",
        };
        // Its first words stand right behind its sign.
        match item.blocks.split_first() {
            Some((Block::Paragraph(spans), rest)) => {
                self::spans(spans, out);
                put(rest, out);
            }
            _ => put(&item.blocks, out),
        }
        *out += "</li>";
    }
    *out += if ordered { "</ol>" } else { "</ul>" };
}

/// What comes after words that a paragraph began with, which it ends.
fn inside(blocks: &[Block], out: &mut String) {
    match blocks.split_first() {
        Some((Block::Paragraph(spans), rest)) => {
            self::spans(spans, out);
            *out += "</p>";
            put(rest, out);
        }
        _ => {
            *out += "</p>";
            put(blocks, out);
        }
    }
}

/// A table of its own, with its lines and the ground of its head.
pub fn table(align: &[Align], head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], out: &mut String) {
    let row = |cells: &[Vec<Span>], tag: &str, looks: &str, out: &mut String| {
        *out += "<tr>";
        for (n, cell) in cells.iter().enumerate() {
            let side = match align.get(n) {
                Some(Align::Center) => ";text-align:center",
                Some(Align::Right) => ";text-align:right",
                _ => ";text-align:left",
            };
            *out += &format!("<{tag} style=\"{CELL}{looks}{side}\">");
            spans(cell, out);
            *out += &format!("</{tag}>");
        }
        *out += "</tr>";
    };
    *out += "<table style=\"border-collapse:collapse\">";
    if !head.is_empty() {
        *out += "<thead>";
        row(head, "th", &format!(";{HEAD}"), out);
        *out += "</thead>";
    }
    *out += "<tbody>";
    for cells in rows {
        row(cells, "td", "", out);
    }
    *out += "</tbody></table>";
}

fn tagged(tag: &str, words: &[Span], out: &mut String) {
    *out += &format!("<{tag}>");
    spans(words, out);
    *out += &format!("</{tag}>");
}

/// Words with their looks; what one link is of stands in one.
fn spans(spans: &[Span], out: &mut String) {
    // Whether the next words begin a line, whose blanks HTML leaves out.
    let mut begins = true;
    for words in spans.chunk_by(|a, b| a.link == b.link) {
        let link = address(&words[0]);
        if let Some(link) = link {
            *out += "<a href=\"";
            escaped(link, out);
            *out += "\">";
        }
        for span in words {
            let has = |flags| span.style & flags != 0;
            let tags: Vec<(&str, String)> = [
                (has(BOLD), "strong", ""),
                (has(ITALIC), "em", ""),
                (has(STRIKE), "s", ""),
                (has(UNDER), "u", ""),
                (has(MARK), "mark", ""),
                (has(SMALL), "small", ""),
                (has(SUB), "sub", ""),
                (has(SUP | NOTE), "sup", ""),
                (has(CODE | FORMULA), "code", LETTERS),
            ]
            .into_iter()
            .filter(|(is, ..)| *is)
            .map(|(_, tag, style)| (tag, if style.is_empty() { String::new() } else { format!(" style=\"{style}\"") }))
            .collect();
            for (tag, style) in &tags {
                *out += &format!("<{tag}{style}>");
            }
            worded(&span.text, begins, out);
            for (tag, _) in tags.iter().rev() {
                *out += &format!("</{tag}>");
            }
            begins = span.text.ends_with('\n') || begins && span.text.is_empty();
        }
        if link.is_some() {
            *out += "</a>";
        }
    }
}

/// Words as HTML shows them, with their line ends and their blanks: `begins`
/// where they stand first in a line, whose blanks HTML leaves out.
fn worded(text: &str, mut begins: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '\n' => *out += "<br>",
            '\t' => *out += "&nbsp;&nbsp;&nbsp;&nbsp;",
            ' ' if begins => *out += "&nbsp;",
            c => letter(c, out),
        }
        begins = matches!(c, ' ' | '\n' | '\t');
    }
}

/// Text that is taken as it stands: that of a block of code, and an address.
fn escaped(text: &str, out: &mut String) {
    text.chars().for_each(|c| letter(c, out));
}

fn letter(c: char, out: &mut String) {
    match c {
        '&' => *out += "&amp;",
        '<' => *out += "&lt;",
        '>' => *out += "&gt;",
        '"' => *out += "&quot;",
        // What no text of HTML may have.
        '\0'..='\u{8}' | '\u{b}'..='\u{1f}' | '\u{7f}' => {}
        c => out.push(c),
    }
}

/// What of `blocks` was written in `range` of their text, in as much of what
/// it stood in.
pub fn within(blocks: Vec<Block>, range: &Range<usize>) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    for block in blocks {
        let kept = match block {
            Block::Paragraph(spans) => some(cut(spans, range)).map(Block::Paragraph),
            Block::Heading(level, spans) => some(cut(spans, range)).map(|spans| Block::Heading(level, spans)),
            Block::Code { lang, text, lines, name, open, closed } => {
                let mut kept = vec![];
                for (line, at) in text.split('\n').zip(&lines) {
                    if *at < range.end && at + line.len() >= range.start && (at + line.len() > range.start || line.is_empty()) {
                        kept.push((part(line, *at, range), (*at).max(range.start)));
                    }
                }
                let (text, lines): (Vec<_>, Vec<_>) = kept.into_iter().unzip();
                (!lines.is_empty()).then(|| Block::Code { lang, text: text.join("\n"), lines, name, open, closed })
            }
            Block::Formula { text, written } => written.iter().any(|span| span.src < range.end && span.end > range.start).then_some(Block::Formula { text, written }),
            Block::Quote(inner) => some(within(inner, range)).map(Block::Quote),
            Block::Callout { kind, blocks } => some(within(blocks, range)).map(|blocks| Block::Callout { kind, blocks }),
            Block::Folded { at, title, blocks, open } => {
                let (title, blocks) = (cut(title, range), within(blocks, range));
                (!title.is_empty() || !blocks.is_empty()).then_some(Block::Folded { at, title, blocks, open })
            }
            Block::List { ordered, start, items } => {
                let (mut kept, mut first) = (vec![], start);
                for (n, item) in items.into_iter().enumerate() {
                    let blocks = within(item.blocks, range);
                    if !blocks.is_empty() {
                        if kept.is_empty() {
                            first = start.saturating_add(n as u32);
                        }
                        kept.push(markdown::Item { blocks, ..item });
                    }
                }
                some(kept).map(|items| Block::List { ordered, start: first, items })
            }
            Block::Notes(notes) => some(notes.into_iter().filter_map(|note| some(within(note.blocks.clone(), range)).map(|blocks| super::footnotes::Note { blocks, ..note })).collect()).map(Block::Notes),
            // A line across is there between two that are.
            Block::Rule => (!out.is_empty()).then_some(Block::Rule),
            Block::Page(_) | Block::Pictures(_) => None,
            Block::Table { align, head, rows } => {
                let row = |cells: Vec<Vec<Span>>| {
                    let cells: Vec<Vec<Span>> = cells.into_iter().map(|cell| cut(cell, range)).collect();
                    cells.iter().any(|cell| !cell.is_empty()).then_some(cells)
                };
                let (head, rows) = (row(head), rows.into_iter().filter_map(row).collect::<Vec<_>>());
                match (head, rows) {
                    (None, rows) if rows.is_empty() => None,
                    // One cell alone is its words.
                    (head, rows) if head.iter().chain(&rows).flatten().filter(|cell| !cell.is_empty()).count() == 1 => head.into_iter().chain(rows).flatten().find(|cell| !cell.is_empty()).map(Block::Paragraph),
                    (head, rows) => Some(Block::Table { align, head: head.unwrap_or_default(), rows }),
                }
            }
        };
        out.extend(kept);
    }
    while matches!(out.last(), Some(Block::Rule)) {
        out.pop();
    }
    out
}

fn some<T>(list: Vec<T>) -> Option<Vec<T>> {
    (!list.is_empty()).then_some(list)
}

/// The spans that lie in `range`, a part of one where it is written as it is
/// shown.
fn cut(spans: Vec<Span>, range: &Range<usize>) -> Vec<Span> {
    let inside = spans.into_iter().filter(|span| span.src < range.end && span.end > range.start);
    inside
        .map(|span| {
            if span.end - span.src != span.text.len() || (range.start <= span.src && span.end <= range.end) {
                return span;
            }
            let text = part(&span.text, span.src, range);
            Span { text, src: span.src.max(range.start), end: span.end.min(range.end), ..span }
        })
        .filter(|span| !span.text.is_empty())
        .collect()
}

/// What of `text`, which was written from `at` on, lies in `range`.
fn part(text: &str, at: usize, range: &Range<usize>) -> String {
    let place = |byte: usize| (0..=byte.saturating_sub(at).min(text.len())).rev().find(|n| text.is_char_boundary(*n)).unwrap_or(0);
    text[place(range.start)..place(range.end).max(place(range.start))].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    fn of(md: &str) -> String {
        html(&markdown::parse(md, false)).map(|html| html.strip_prefix(BEGINS).expect("it says its letters").to_owned()).unwrap_or_default()
    }

    /// What is chosen between two places of a text, each at the first that has
    /// the words.
    fn chosen(md: &str, from: &str, to: &str) -> String {
        let (start, end) = (md.find(from).unwrap(), md.find(to).unwrap() + to.len());
        html(&within(markdown::parse(md, false), &(start..end))).map(|html| html[BEGINS.len()..].to_owned()).unwrap_or_default()
    }

    #[test]
    fn words_go_to_a_mail_with_their_looks_lists_and_links() {
        assert_eq!(of("It is **ready**, see [the notes](https://orbit.example/a?b=1&c=\"2\")."), "<p>It is <strong>ready</strong>, see <a href=\"https://orbit.example/a?b=1&amp;c=&quot;2&quot;\">the notes</a>.</p>");
        assert_eq!(of("# Plan\n\n1. first\n2. second\n   - inner *one*\n\n- [x] done\n- [ ] open"), "<h1>Plan</h1><ol><li>first</li><li>second<ul><li>inner <em>one</em></li></ul></li></ol><ul><li>☑ done</li><li>☐ open</li></ul>");
        assert_eq!(of("3. third\n4. fourth"), "<ol start=\"3\"><li>third</li><li>fourth</li></ol>");
        assert_eq!(of("> said\n\n---\n\nand ~~gone~~"), "<blockquote><p>said</p></blockquote><hr><p>and <s>gone</s></p>");
        assert!(of("Run `cargo test`:\n\n```rust\nlet a = b < c && d;\n```").contains("&lt; c &amp;&amp; d;</code></pre>"));
        assert_eq!(of("**one**  \ntwo\nthree"), "<p><strong>one</strong><br>two<br>three</p>");
    }

    /// Into what a person writes to others goes no address of this computer,
    /// nothing that runs, and no sign that HTML would read.
    #[test]
    fn nothing_but_words_and_addresses_of_the_web_goes_along() {
        let html = of("**a** <script>alert(1)</script> [run](javascript:alert(1)) [file](src/render.rs:42) [mail](mailto:a@orbit.example) \u{1b}[31mred");
        assert!(!html.contains("<script") && !html.contains("javascript:") && !html.contains("src/render.rs") && !html.contains('\u{1b}'), "{html}");
        assert!(html.contains("&lt;script&gt;") && html.contains("run") && html.contains("<a href=\"mailto:a@orbit.example\">mail</a>"), "{html}");
    }

    /// The line of an answer that shows a page is not among its words.
    #[test]
    fn an_answer_is_copied_without_the_lines_that_show_a_page() {
        let text = "**Before** it.\n\n::moonship-visual{file=\"plan.html\" title=\"Plan\"}\n\nAfter it.";
        let item = |kind: &str| Item::of(J::obj().with("id", "a").with("kind", kind).with("at", 1.).with("text", text), 1).unwrap();
        let copied = |item: &Item| Copied::of(item, feed::copied(item).into_owned());
        assert_eq!(copied(&item("text")), Copied { text: "**Before** it.\n\nAfter it.".into(), html: Some(format!("{BEGINS}<p><strong>Before</strong> it.</p><p>After it.</p>")) });
        assert_eq!(copied(&item("user")).text, text);
    }

    /// What a step ran is copied as it stands there; what a sub-agent came
    /// back with, which opens under its step, has its looks as an answer has.
    #[test]
    fn a_step_is_copied_as_text_and_what_a_sub_agent_said_with_its_looks() {
        let item = Item::of(J::obj().with("id", "s").with("kind", "step").with("at", 1.).with("verb", "agent").with("title", "Agent").with("what", "**Look** at it").with("out", "It is **done**."), 1).unwrap();
        assert_eq!(Copied::of(&item, feed::copied(&item).into_owned()), Copied { text: "**Look** at it".into(), html: None });
        assert_eq!(html(&read(&item)).as_deref(), Some("<meta charset=\"utf-8\"><p>It is <strong>done</strong>.</p>"));
    }

    /// Words without a look are put there alone, as is a block of code, which
    /// goes into a terminal or an editor.
    #[test]
    fn what_has_no_look_is_copied_as_text_alone() {
        for md in ["Just words.", "```sh\ncargo test\n```", "`cargo test`", ""] {
            assert_eq!(html(&markdown::parse(md, false)), None, "{md}");
        }
        assert!(html(&markdown::parse("Two\n\nparagraphs", false)).is_some());
    }

    #[test]
    fn a_part_that_was_chosen_has_the_looks_of_what_it_is_of() {
        let md = "A **bold word** here.\n\n1. first item\n2. second *item*\n3. third\n\n| a | b |\n|---|---|\n| x | **y** |\n\n```\none\ntwo\nthree\n```";
        assert_eq!(chosen(md, "ld word", "here"), "<p><strong>ld word</strong> here</p>");
        assert_eq!(chosen(md, "second", "third"), "<ol start=\"2\"><li>second <em>item</em></li><li>third</li></ol>");
        assert_eq!(chosen(md, "here", "first"), "<p>here.</p><ol><li>first</li></ol>");
        // One cell alone is its words, with their look or without one.
        assert_eq!((chosen(md, "y", "y"), chosen(md, "x", "x")), ("<p><strong>y</strong></p>".to_owned(), String::new()));
        let table = chosen(md, "third", "x");
        assert!(table.starts_with("<ol start=\"3\"><li>third</li></ol><table ") && table.contains(">a</th>") && table.contains(">x</td>") && !table.contains(">y<"), "{table}");
        let code = chosen(md, "**y**", "two");
        assert!(code.contains("one\ntwo</code>") && !code.contains("three"), "{code}");
    }

    /// Whether there is a word in it, or a line across.
    fn says(block: &Block) -> bool {
        match block {
            Block::Paragraph(spans) | Block::Heading(_, spans) => !spans.is_empty(),
            Block::Code { lines, .. } => !lines.is_empty(),
            Block::Quote(inner) | Block::Callout { blocks: inner, .. } => inner.iter().any(says),
            Block::Folded { title, blocks, .. } => !title.is_empty() || blocks.iter().any(says),
            Block::List { items, .. } => items.iter().any(|item| item.blocks.iter().any(says)),
            Block::Notes(notes) => notes.iter().any(|note| note.blocks.iter().any(says)),
            Block::Table { head, rows, .. } => head.iter().chain(rows.iter().flatten()).any(|cell| !cell.is_empty()),
            Block::Formula { .. } | Block::Rule => true,
            Block::Page(_) | Block::Pictures(_) => false,
        }
    }

    /// Of every text the phones' and this reader share: each tag that begins
    /// ends, and the words are those that are read.
    #[test]
    fn every_shared_case_is_whole_as_html() {
        let cases = J::parse(include_str!("../../../tests/markdown/cases.json")).unwrap();
        let mut n = 0;
        for (list, case) in ["cases", "drawn", "more", "typed"].into_iter().flat_map(|list| cases.arr(list).iter().map(move |case| (list, case))) {
            let (name, md) = (case.str("name").unwrap(), case.str("md").unwrap());
            let blocks = if list == "typed" { markdown::typed(md, 0) } else { markdown::parse(md, case.flag("open")) };
            let mut html = String::new();
            put(&blocks, &mut html);
            let (mut open, mut words) = (vec![], String::new());
            let mut rest = html.as_str();
            while let Some(at) = rest.find('<') {
                words.push_str(&rest[..at]);
                let end = at + rest[at..].find('>').unwrap_or_else(|| panic!("{name}: {html}"));
                let tag = rest[at + 1..end].split(' ').next().unwrap();
                match tag.strip_prefix('/') {
                    Some(tag) => assert_eq!(open.pop(), Some(tag), "{name}: {html}"),
                    None if matches!(tag, "br" | "hr") => {}
                    None => open.push(tag),
                }
                rest = &rest[end + 1..];
            }
            assert!(open.is_empty() && !rest.contains('>'), "{name}: {html}");
            // All that says anything is within its own text, too, but for a
            // line across with nothing over it or under it.
            let mut all: Vec<&Block> = blocks.iter().filter(|block| says(block)).skip_while(|block| **block == Block::Rule).collect();
            while all.last() == Some(&&Block::Rule) {
                all.pop();
            }
            assert_eq!(within(blocks.clone(), &(0..md.len() + 1)).len(), all.len(), "{name}");
            n += 1;
        }
        assert!(n > 170, "{n}");
    }
}
