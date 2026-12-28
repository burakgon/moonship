//! The line of an answer that shows a page, `::moonship-visual{file="…"
//! title="…"}`, as every client reads it: `tests/markdown/pages.json` has the
//! cases. The answer's words stay as the agent wrote them; whoever draws,
//! copies or tells them reads the line here.
use std::borrow::Cow;
use std::ops::Range;

const MARK: &str = "::moonship-visual{";
/// The longest line looked at, the longest name and the longest title, in
/// characters.
const LINE: usize = 512;
const NAME: usize = 128;
const TITLE: usize = 120;
/// No more of one answer are shown: the lines after them stay words.
pub const MOST: usize = 8;

/// A page an answer shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Its file's name alone, in the folder of the conversation's pages.
    pub file: String,
    pub title: String,
}

/// The page the whole of `line` shows. None where it is any other line.
pub fn named(line: &str) -> Option<Page> {
    shown(line).map(|(page, _)| page)
}

/// The same, and where in `line` what the page is called begins: its title,
/// or the file's name where it has none.
fn shown(line: &str) -> Option<(Page, usize)> {
    let whole = line;
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let said = line.trim_start_matches(' ');
    if line.len() - said.len() > 3 || !said.starts_with(MARK) || line.chars().nth(LINE).is_some() {
        return None;
    }
    let mut rest = said[MARK.len()..].trim_end_matches([' ', '\t']).strip_suffix('}')?.trim_start_matches([' ', '\t']);
    let mut all: Vec<(&str, &str)> = vec![];
    while !rest.is_empty() {
        let (name, after) = rest.split_once("=\"")?;
        let (value, after) = after.split_once('"')?;
        let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase()) && !value.chars().any(|c| c == '\\' || c.is_control());
        rest = after.trim_start_matches([' ', '\t']);
        if !plain || all.iter().any(|(there, _)| *there == name) || (!rest.is_empty() && rest.len() == after.len()) {
            return None;
        }
        all.push((name, value));
    }
    let value = |of: &str| all.iter().find(|(name, _)| *name == of).map(|(_, value)| *value);
    let file = value("file").filter(|file| is_file(file))?;
    let title = value("title").unwrap_or_default().trim();
    if title.chars().nth(TITLE).is_some() {
        return None;
    }
    let called = if title.is_empty() { titled(file) } else { title };
    Some((Page { file: file.to_owned(), title: called.to_owned() }, called.as_ptr() as usize - whole.as_ptr() as usize))
}

/// The line that shows the page `file` under `title`, one that [`title`] made.
pub fn written(file: &str, title: &str) -> String {
    format!("{MARK}file=\"{file}\" title=\"{title}\"}}")
}

/// `words` as a page's title: on one line, no longer than one may be, and
/// without what may not stand in it.
pub fn title(words: &str) -> String {
    let plain = |c: char| match c {
        '"' => '\'',
        '\\' => '/',
        c if c.is_control() => ' ',
        c => c,
    };
    let words = words.chars().map(plain).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().nth(TITLE).is_none() { words } else { words.chars().take(TITLE - 1).chain(['…']).collect() }
}

/// Whether `name` is that of a page's file: letters, marks and digits of any
/// script, `.`, `_` and `-`, a letter or digit first; none that leads out of
/// its folder, and none a system keeps for something else.
pub fn is_file(name: &str) -> bool {
    let Some(base) = name.strip_suffix(".html") else { return false };
    let mut chars = base.chars();
    let begins = chars.next().is_some_and(char::is_alphanumeric);
    begins && chars.all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-') || is_mark(c)) && !name.contains("..") && name.chars().nth(NAME).is_none() && !kept_by_windows(base.split('.').next().unwrap_or(base))
}

/// A mark that is written on the letter before it, and nothing that only
/// joins letters or turns them.
fn is_mark(c: char) -> bool {
    let joins = matches!(c, '\u{200c}' | '\u{200d}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0000}'..='\u{e007f}');
    !c.is_ascii() && !joins && vt::graphemes(&format!("a{c}")).count() == 1
}

/// A name Windows gives to a device, whatever ends it: a page may be written
/// on a disk of its.
fn kept_by_windows(base: &str) -> bool {
    let base = base.to_lowercase();
    let numbered = |of: &str| base.strip_prefix(of).is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    matches!(base.as_str(), "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt")
}

/// What a page without a title goes by: its file's name, without the four
/// letters at its end that make it a new one.
fn titled(file: &str) -> &str {
    let name = file.strip_suffix(".html").unwrap_or(file);
    match name.rsplit_once(['-', '_', '.']) {
        Some((before, tail)) if !before.is_empty() && tail.len() == 4 && tail.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) => before,
        _ => name,
    }
}

/// `text` line by line, each with its line end, and the page it shows: in no
/// code, list or quote, and [`MOST`] in all.
struct Lines<'a> {
    rest: &'a str,
    /// The mark that opened the code the next line is in, and from which
    /// column on it is code of a list's item.
    code: Option<(&'a str, usize)>,
    /// Where the words of the list's item the next line may be in begin.
    item: usize,
    /// Whether the line before had nothing in it.
    gap: bool,
    shown: usize,
}

fn lines(text: &str) -> Lines<'_> {
    Lines { rest: text, code: None, item: 0, gap: true, shown: 0 }
}

impl<'a> Iterator for Lines<'a> {
    type Item = (&'a str, Option<Page>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let end = self.rest.find('\n').map_or(self.rest.len(), |at| at + 1);
        let (line, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some((line, self.page(line)))
    }
}

impl<'a> Lines<'a> {
    fn page(&mut self, line: &'a str) -> Option<Page> {
        let said = line.trim();
        let indent = line.len() - line.trim_start_matches(' ').len();
        let fence = said.trim_start_matches(['`', '~']);
        let mark = &said[..said.len() - fence.len()];
        let mark = (indent <= 3 && mark.len() >= 3 && mark.bytes().all(|b| b == mark.as_bytes()[0])).then_some(mark);
        if let Some((opened, from)) = self.code {
            if said.is_empty() || indent >= from {
                if mark.is_some_and(|mark| fence.is_empty() && mark.as_bytes()[0] == opened.as_bytes()[0] && mark.len() >= opened.len()) {
                    self.code = None;
                }
                return None;
            }
            // Out of the item it was in.
            (self.code, self.item) = (None, 0);
        }
        let gap = std::mem::replace(&mut self.gap, said.is_empty());
        if said.is_empty() {
            return None;
        }
        let within = self.item > 0 && indent >= self.item;
        if let Some(mark) = mark.filter(|mark| mark.starts_with('~') || !fence.contains('`')) {
            if !within {
                self.item = 0;
            }
            self.code = Some((mark, self.item));
            return None;
        }
        if within {
            return None;
        }
        if let Some(words) = item(line) {
            self.item = words;
            return None;
        }
        let page = if self.shown < MOST { named(line) } else { None };
        // A line right under an item's words goes on with them.
        if page.is_some() || gap || said.starts_with(['>', '#']) || rule(said) {
            self.item = 0;
        }
        self.shown += usize::from(page.is_some());
        page
    }
}

/// Whether `said` is a line across the page.
fn rule(said: &str) -> bool {
    let first = said.chars().next().unwrap_or(' ');
    matches!(first, '-' | '*' | '_') && said.chars().all(|c| c == first || matches!(c, ' ' | '\t')) && said.matches(first).count() >= 3
}

/// Where the words of a list's item begin that `line` begins with.
fn item(line: &str) -> Option<usize> {
    let line = line.trim_end();
    let said = line.trim_start_matches(' ');
    let first = said.chars().next()?;
    let digits = said.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match digits {
        0 => usize::from(matches!(first, '-' | '*' | '+')),
        1..=9 => digits + usize::from(said[digits..].starts_with(['.', ')'])),
        _ => 0,
    };
    let words = said[mark..].trim_start_matches([' ', '\t']);
    let blanks = said.len() - mark - words.len();
    if rule(said) || mark == digits || (blanks == 0 && !words.is_empty()) {
        return None;
    }
    Some(line.len() - said.len() + mark + if (1..=4).contains(&blanks) { blanks } else { 1 })
}

/// Whether `line`, the last of words that still come, may yet become one that
/// shows a page.
fn begun(line: &str) -> bool {
    let said = line.trim_start_matches(' ');
    let line_ends = line.contains(['\n', '\r']);
    !said.is_empty() && line.len() - said.len() <= 3 && !line_ends && line.chars().nth(LINE).is_none() && (MARK.starts_with(said) || said.starts_with(MARK))
}

/// `text` without its last line where that may yet become one that shows a
/// page: what is shown of words that still come.
pub fn coming(text: &str) -> &str {
    let from = text.rfind('\n').map_or(0, |at| at + 1);
    if !begun(&text[from..]) {
        return text;
    }
    // In code it is as it stands there.
    let mut before = lines(&text[..from]);
    while before.next().is_some() {}
    if before.code.is_some() { text } else { &text[..from] }
}

/// The pages `text` shows, in their order.
pub fn pages(text: &str) -> Vec<Page> {
    placed(text).into_iter().map(|placed| placed.page).collect()
}

/// A page where an answer shows it.
#[derive(Clone, Debug)]
pub struct Placed {
    /// Its line, with the line's end.
    pub line: Range<usize>,
    /// Where what it is called is written.
    pub called: usize,
    pub page: Page,
}

/// The pages `text` shows, each with where it does.
pub fn placed(text: &str) -> Vec<Placed> {
    if !text.contains(MARK) {
        return vec![];
    }
    let mut at = 0;
    let mut all = vec![];
    for (line, page) in lines(text) {
        let from = at;
        at += line.len();
        if let Some(page) = page {
            all.push(Placed { line: from..at, called: from + shown(line).map_or(0, |(_, called)| called), page });
        }
    }
    all
}

/// `text` without the lines that show a page, each with a blank line beside
/// it: how an answer is copied, quoted, and told in a list or a notification.
pub fn without(text: &str) -> Cow<'_, str> {
    left(text, 0..text.len())
}

/// What is copied of `text` where only `of` of it was chosen: the same, but
/// for a part of one such line alone, which is what was meant.
pub fn chosen(text: &str, of: Range<usize>) -> Cow<'_, str> {
    let within = |placed: &Placed| {
        let line = &text[placed.line.clone()];
        let whole = placed.line.start..placed.line.start + line.trim_end().len();
        placed.line.start <= of.start && of.end <= whole.end && of != whole
    };
    if placed(text).iter().any(within) { Cow::Borrowed(&text[of]) } else { left(text, of) }
}

fn left(text: &str, of: Range<usize>) -> Cow<'_, str> {
    if !placed(text).iter().any(|placed| placed.line.start < of.end && of.start < placed.line.end) {
        return Cow::Borrowed(&text[of]);
    }
    let mut kept = String::with_capacity(of.len());
    // Whether what stands before the next line is nothing, or ends in a blank
    // one; and whether a page stood there.
    let (mut blank, mut gone) = (true, false);
    let mut at = 0;
    for (line, page) in lines(text) {
        let part = at.max(of.start)..(at + line.len()).min(of.end);
        at += line.len();
        if part.is_empty() {
            continue;
        }
        let line = &text[part];
        let nothing = line.trim().is_empty();
        if page.is_some() {
            gone = blank;
        } else if !(nothing && std::mem::take(&mut gone)) {
            kept.push_str(line);
            (blank, gone) = (nothing, false);
        }
    }
    let begins = kept.len() - kept.trim_start().len();
    let begins = kept[..begins].rfind('\n').map_or(0, |at| at + 1);
    let ends = kept.trim_end().len().max(begins);
    Cow::Owned(kept[begins..ends].to_owned())
}

/// `text` as an export has it: words in the place of each page.
pub fn told(text: &str) -> Cow<'_, str> {
    if pages(text).is_empty() {
        return Cow::Borrowed(text);
    }
    let mut all = String::with_capacity(text.len());
    for (line, page) in lines(text) {
        let Some(page) = page else {
            all.push_str(line);
            continue;
        };
        let end = line.trim_end_matches(['\r', '\n']).len();
        all.push_str(&format!("[Page: {}]{}", page.title, &line[end..]));
    }
    Cow::Owned(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    fn cases() -> J {
        J::parse(include_str!("../../../tests/markdown/pages.json")).expect("pages.json is JSON")
    }

    #[test]
    fn a_line_shows_a_page_only_when_the_whole_of_it_says_so() {
        for case in cases().arr("lines") {
            let line = case.str("line").unwrap();
            let page = case.get("page").map(|page| Page { file: page.str("file").unwrap().to_owned(), title: page.str("title").unwrap().to_owned() });
            assert_eq!(page.is_none(), case.str("why").is_some(), "{line:?}");
            assert_eq!(named(line), page, "{line:?}: {:?}", case.str("why"));
        }
        for case in cases().arr("long") {
            let n = |name: &str| case.num(name).map(|n| n as usize);
            let file = format!("{}.html", "ö".repeat(n("name").unwrap() - 5));
            let mut line = format!("::moonship-visual{{file=\"{file}\" title=\"{}\"", "ğ".repeat(n("title").unwrap_or(1)));
            if let Some(whole) = n("line") {
                line.push_str(&" ".repeat(whole - 1 - line.chars().count()));
            }
            line.push('}');
            assert_eq!(named(&line).is_some(), case.flag("page"), "{}", case.str("about").unwrap());
        }
    }

    #[test]
    fn a_title_is_written_so_that_the_line_shows_its_page() {
        for (words, is) in [("Latency", "Latency"), (" The \"north\"\n\tis\u{7} slow ", "The 'north' is slow"), ("C:\\new }", "C:/new }"), ("süre 🚀", "süre 🚀")] {
            assert_eq!(title(words), is);
            assert_eq!(named(&written("map-1a2b.html", is)), Some(Page { file: "map-1a2b.html".into(), title: is.into() }), "{words}");
        }
        let long = title(&"ğ".repeat(200));
        assert!(long.chars().count() == TITLE && long.ends_with("ğ…") && named(&written(&format!("{}.html", "a".repeat(NAME - 5)), &long)).is_some());
        assert_eq!(title(&"ğ".repeat(TITLE)), "ğ".repeat(TITLE));
    }

    #[test]
    fn the_last_line_waits_while_it_may_become_one() {
        for case in cases().arr("coming") {
            assert_eq!(coming(case.str("md").unwrap()), case.str("shown").unwrap());
        }
    }

    #[test]
    fn what_was_chosen_is_copied_without_the_lines_of_its_pages() {
        let text = "Here it is:\n\n::moonship-visual{file=\"map-1a2b.html\" title=\"The way there\"}\n\nThe north is slowest.\n";
        let of = |from: &str, to: &str| chosen(text, text.find(from).unwrap()..text.find(to).unwrap() + to.len());
        assert_eq!(of("Here", "slowest."), "Here it is:\n\nThe north is slowest.");
        assert_eq!(of("it is", "The way"), "it is:");
        assert_eq!(of("way there", "north"), "The north");
        // The title alone is what was meant.
        assert_eq!(of("The way", "there"), "The way there");
        assert_eq!(of("Here", "is:"), "Here it is:");
        assert_eq!(of("::moonship", "\"}"), "");
        assert_eq!(chosen("a\r\nb", 0..4), "a\r\nb");
    }

    #[test]
    fn a_page_says_where_its_title_is_written() {
        let text = "ğ\n\n  ::moonship-visual{title=\" The way \" file=\"map.html\"}\r\n::moonship-visual{subtitle=\"x\" file=\"flow-1a2b.html\"}";
        let placed = placed(text);
        assert_eq!(placed.iter().map(|one| &text[one.called..one.called + one.page.title.len()]).collect::<Vec<_>>(), ["The way", "flow"]);
        assert!(text[placed[0].line.clone()].ends_with("\r\n") && placed[1].line.end == text.len());
    }

    #[test]
    fn an_answer_shows_its_pages_and_is_copied_and_told_without_their_lines() {
        for case in cases().arr("answers") {
            let (name, md) = (case.str("name").unwrap(), case.str("md").unwrap());
            let titles: Vec<&str> = case.arr("pages").iter().filter_map(J::as_str).collect();
            assert_eq!(pages(md).iter().map(|page| page.title.as_str()).collect::<Vec<_>>(), titles, "{name}");
            assert_eq!(without(md), case.str("plain").unwrap(), "{name}");
            assert_eq!(told(md), case.str("told").unwrap(), "{name}");
        }
    }
}
