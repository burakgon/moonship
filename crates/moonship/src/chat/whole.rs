//! All of a conversation, for what is made of it at once (0.52): a brief for
//! another agent, a file for a person, or its words for whoever reads it in a
//! Terminal. It is read apart from its program's loop, from what that kept
//! until then.

use super::drive::asleep::whole as there;
use super::journal;
use super::js::J;
use super::pictures::{self, Shelf};
use std::io::Read;
use std::path::Path;

#[derive(Debug, Default)]
pub struct Whole {
    /// Its head as it is now.
    pub head: J,
    pub items: Vec<J>,
    /// Where their pictures are.
    pub pictures: Shelf,
}

/// Why nothing can be made of it.
fn unread(why: impl std::fmt::Display) -> String {
    format!("This conversation could not be read ({why}).")
}

impl Whole {
    /// As its program has it `kept` so far, with its `pictures`. That of a
    /// conversation which goes on in a Terminal read only the end of a long
    /// one, which is read there once more then, from its beginning.
    pub fn of(kept: impl Read, pictures: Shelf) -> Result<Whole, String> {
        let (head, items) = journal::read(kept).map_err(unread)?;
        let whole = Whole { head, items, pictures };
        if whole.begins() {
            return Ok(whole);
        }
        let Some(all) = whole.head.str("chat").and_then(journal::terminal_of).and_then(read_there) else { return Ok(whole) };
        Ok(Whole::said(whole.head, all))
    }

    /// As the journal at `path` has it.
    pub fn at(path: &Path) -> Result<Whole, String> {
        Whole::of(std::fs::File::open(path).map_err(unread)?, Shelf::keeps(Some(path.with_extension(""))))
    }

    /// `items` as what reads an agent's own record tells them, each with where
    /// its pictures are.
    pub fn said(head: J, mut items: Vec<J>) -> Whole {
        let mut pictures = Shelf::loose(crate::runtime::Runtime::locate().dir.join(format!("pictures-{}", journal::new_id().unwrap_or_default())));
        for item in &mut items {
            if let Some(from) = item.remove(pictures::FROM)
                && let Some(id) = item.str("id")
            {
                pictures.take(id, &from);
            }
        }
        Whole { head, items, pictures }
    }

    /// Whether nothing that was said before the first of it is left out.
    pub fn begins(&self) -> bool {
        !self.items.iter().any(|item| matches!(item.str("id"), Some(there::EARLIER | there::LEFT_OUT)))
    }

    pub fn says(&self, key: &str) -> &str {
        self.head.str(key).unwrap_or_default()
    }

    /// Where it goes on by itself, as a copy of another: behind the item that
    /// says so.
    pub fn own(&self) -> Option<usize> {
        self.items.iter().rposition(|item| item.str("id").is_some_and(super::kin::began_at)).map(|at| at + 1)
    }

    /// What it is called: as it is named, else by the first that was said in it.
    pub fn called(&self) -> Option<String> {
        let named = self.head.str("title").filter(|title| !title.is_empty()).map(str::to_owned);
        named.or_else(|| self.items[self.own().unwrap_or(0)..].iter().filter(|item| item.str("kind") == Some("user")).find_map(|item| crate::conversations::titled(item.str("text")?)))
    }
}

/// All of the conversation that goes on in Terminal `terminal`, written for this
/// into a file that is gone after it.
pub(super) fn read_there(terminal: u32) -> Option<Vec<J>> {
    // No unit test reads a Terminal.
    if cfg!(test) {
        return None;
    }
    let path = crate::runtime::Runtime::locate().dir.join(format!("whole-{}", journal::new_id().ok()?));
    let kept = super::keep_whole(terminal, &path);
    let read = there::read(&path);
    let _ = std::fs::remove_file(&path);
    kept.ok()?;
    let mut items = read?.1;
    // It does not sleep: what is said of one that does is not said here.
    for item in items.iter_mut().filter(|item| item.str("id") == Some(there::LEFT_OUT)) {
        *item = there::left_out("What was said before this is left out.");
    }
    Some(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = r#"{"chat":"0000000000000000000000000000000a","agent":"claude","name":"Claude Code","folder":"/dev/orbit","session":"s1"}"#;

    fn whole(lines: &[&str]) -> Whole {
        let text: String = std::iter::once(&HEAD).chain(lines).map(|line| format!("{line}\n")).collect();
        Whole::of(text.as_bytes(), Shelf::default()).unwrap()
    }

    #[test]
    fn it_is_what_stands_in_its_journal_now_in_order_and_with_its_name_of_today() {
        let read = whole(&[
            r#"{"id":"i1","kind":"user","at":1,"text":"The parser drops the last line."}"#,
            r#"{"id":"i3","kind":"text","at":3,"text":"It","open":true}"#,
            r#"{"id":"i2","kind":"turn","at":2}"#,
            r#"{"id":"i4","kind":"step","at":4,"title":"Read"}"#,
            r#"{"id":"i3","kind":"text","at":3,"text":"It keeps it now."}"#,
            r#"{"id":"i4","kind":"gone","at":4}"#,
            r#"{"title":"The last line","model":"opus"}"#,
            // Not written to its end.
            r#"{"id":"i5","kind":"user","at":5,"te"#,
        ]);
        let ids: Vec<_> = read.items.iter().filter_map(|item| item.str("id")).collect();
        assert_eq!(ids, ["i1", "i2", "i3"]);
        assert_eq!((read.items[2].str("text"), read.called().as_deref(), read.says("model"), read.own(), read.begins()), (Some("It keeps it now."), Some("The last line"), "opus", None, true));
        // With no name it goes by the first that was said, in a copy since it
        // is one.
        let copy = whole(&[
            r#"{"id":"i1","kind":"user","at":1,"text":"The parser drops the last line."}"#,
            r#"{"id":"from-i9","kind":"note","at":9,"text":"Forked"}"#,
            r#"{"id":"i10","kind":"user","at":10,"text":"And   the lexer?\nIt too."}"#,
        ]);
        assert_eq!((copy.called().as_deref(), copy.own()), (Some("And the lexer?"), Some(2)));
        assert!(Whole::of("no head\n".as_bytes(), Shelf::default()).is_err());
    }

    #[test]
    fn one_whose_beginning_was_not_read_says_so() {
        // Of no Terminal here, it is what was kept.
        let read = whole(&[r#"{"id":"note-earlier","kind":"note","at":1,"text":"What was said before this is in the Terminal."}"#, r#"{"id":"u-9","kind":"user","at":9,"text":"Go on"}"#]);
        assert!(!read.begins() && read.items.len() == 2);
    }
}
