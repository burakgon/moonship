//! From a quote back to what it is of (0.53): a file's lines open over the
//! chat, and an answer's words are shown where they stand in it. Of what is
//! nowhere here any more nothing is offered.

use super::chips::{self, Quote};
use super::model::Item;
use super::view::Talk;
use super::visual;

/// How many lines of a quote are looked for: its first are enough.
const LINES: usize = 8;

/// Where a quote is from.
#[derive(Debug, Clone, PartialEq)]
enum From {
    /// This file, from this line on.
    File(String, usize),
    /// This item of the chat.
    Said(String),
}

impl From {
    fn title(&self) -> &'static str {
        match self {
            From::File(..) => "Open File",
            From::Said(_) => "Show in Chat",
        }
    }
}

/// The file a quote of lines names, and its first line: "src/render.rs:12-30".
fn file(quote: &Quote) -> Option<(String, usize)> {
    if quote.code.as_deref().is_none_or(|code| code == "diff") {
        return None;
    }
    let (path, lines) = quote.from.rsplit_once(':')?;
    let line = lines.split('-').next()?.parse().ok()?;
    (!path.trim().is_empty()).then(|| (path.to_owned(), line))
}

/// Letters and digits alone: a selection has none of the marks its answer is
/// written with, and breaks its lines elsewhere.
fn bare(words: &str) -> String {
    words.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The last of `items` that has the words of `quote`.
fn said<'a>(quote: &Quote, items: impl DoubleEndedIterator<Item = &'a Item>) -> Option<String> {
    if quote.code.is_some() {
        return None;
    }
    let lines: Vec<String> = quote.text.lines().map(bare).filter(|line| !line.is_empty()).take(LINES).collect();
    // A word or two is in many of them: it would lead anywhere.
    if lines.iter().map(|line| line.chars().count()).sum::<usize>() < 4 {
        return None;
    }
    let has = |item: &&Item| {
        let words = bare(&visual::said(item));
        lines.iter().all(|line| words.contains(line.as_str()))
    };
    items.rev().filter(|item| matches!(item.kind.as_str(), "user" | "text")).find(has).map(|item| item.id.clone())
}

impl Talk {
    /// Where `quote` is from, of what was there before the message `before`.
    fn from(&self, quote: &Quote, before: Option<&str>) -> Option<From> {
        if let Some((path, line)) = file(quote) {
            return self.opens_in_files(&path).then_some(From::File(path, line));
        }
        let end = before.and_then(|id| self.conv.items.iter().position(|item| item.id == id)).unwrap_or(self.conv.items.len());
        said(quote, self.conv.items[..end].iter()).map(From::Said)
    }

    /// The menu of the field's quote `n`: what it is of comes first.
    pub(super) fn quote_menu(&self, n: usize) -> Vec<(String, bool, String)> {
        let mut rows = chips::quote_menu(n);
        if let Some(from) = self.composer.quotes.get(n).and_then(|quote| self.from(quote, None)) {
            rows.insert(0, (from.title().to_owned(), false, format!("quote-from:{n}")));
        }
        rows
    }

    /// What the menu of the message `id` offers of the quote it begins with.
    pub(super) fn quote_of(&self, id: &str) -> Option<(&'static str, String)> {
        Some((self.quoted_in(id)?.title(), format!("quoted-in:{id}")))
    }

    fn quoted_in(&self, id: &str) -> Option<From> {
        let item = self.conv.get(id).filter(|item| item.kind == "user")?;
        let (quotes, _) = chips::quoted(item.str("text"))?;
        quotes.iter().find_map(|quote| self.from(quote, Some(id)))
    }

    /// One of those was chosen.
    pub(super) fn leads_back(&mut self, key: &str) {
        let from = match key.split_once(':') {
            Some(("quote-from", n)) => n.parse().ok().and_then(|n: usize| self.composer.quotes.get(n)).and_then(|quote| self.from(quote, None)),
            Some(("quoted-in", id)) => self.quoted_in(id),
            _ => None,
        };
        match from {
            Some(From::File(path, line)) => self.press_file(&path, line),
            Some(From::Said(id)) => self.reading.bring = Some(id),
            None => {}
        }
    }

    /// Esc takes the words one answers to off the field, the last first;
    /// Undo brings them back. Whether there were any.
    pub(super) fn answers_no_more(&mut self) -> bool {
        let Some(n) = self.composer.quotes.iter().rposition(|quote| quote.mark.is_none() && quote.code.is_none()) else { return false };
        let went = self.composer.unquote(n).is_some();
        if went {
            self.say_draft(false);
        }
        went
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    fn quote(from: &str, text: &str, code: Option<&str>) -> Quote {
        Quote { from: from.into(), text: text.into(), code: code.map(str::to_owned), mark: None }
    }

    #[test]
    fn a_quote_leads_to_its_lines_or_to_the_last_answer_that_has_its_words() {
        assert_eq!(file(&quote("src/render.rs:12-30", "a", Some("rust"))), Some(("src/render.rs".into(), 12)));
        assert_eq!(file(&quote("notes.md:7", "a", Some(""))), Some(("notes.md".into(), 7)));
        for none in [quote("Terminal 3", "a", Some("")), quote("src/a.rs:4", "a", Some("diff")), quote("orbit.example:80", "a", None)] {
            assert_eq!(file(&none), None, "{none:?}");
        }
        let item = |id: &str, kind: &str, text: &str| Item::of(J::obj().with("id", id).with("kind", kind).with("text", text), 1).unwrap();
        let items = [item("a", "text", "The **parser** skips\na `tab` here.\n\n- And a space"), item("b", "text", "Something else"), item("c", "thought", "The parser skips a tab here.")];
        let found = |text: &str| said(&quote("Claude Code’s answer", text, None), items.iter());
        assert_eq!(found("The parser skips a tab here.\nAnd a space").as_deref(), Some("a"));
        assert_eq!((found("Nothing of it"), found("a")), (None, None));
    }
}
