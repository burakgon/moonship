//! Two notices over the field that its agent has no hand in, or only a word
//! (0.53): how much memory it uses while the computer is short of that, with
//! what gives it back; and what it, or what works in it, says of itself for
//! now, as an extension of Pi's does: one quiet line, which a press shows
//! whole, one under another.

use super::notices::in_lines;
use super::view::Talk;
use crate::app::{
    glyphs::Style,
    page::{NoticeLaid, Part},
    sidebar::Rect,
    tasks_page::lines_of,
};

/// The most lines of all it says of itself.
const LINES: usize = 12;

impl Talk {
    /// That its agent weighs on the computer.
    pub(super) fn memory_words(&self) -> Option<&str> {
        self.conv.state.get("memory").and_then(|memory| memory.str("text")).filter(|_| self.sleeps().is_none())
    }

    /// The button beside it, where the agent can be put to sleep now.
    pub(super) fn sleep_button(&self) -> &'static [&'static str] {
        if self.can_sleep { &["Put to Sleep"] } else { &[] }
    }

    pub(super) fn said_memory(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        in_lines(self.memory_words().unwrap_or_default(), self.sleep_button(), r, scale)
    }

    fn says(&self) -> impl Iterator<Item = &str> {
        self.conv.state.arr("status").iter().filter_map(|said| said.str("text")).filter(|words| !words.is_empty())
    }

    /// Whether what it says of itself has a place: the line of what goes on
    /// is of more use, and so is a card.
    pub(super) fn says_shown(&self) -> bool {
        self.says().next().is_some() && !self.line_shown() && self.approval().is_none() && !self.question_shown()
    }

    /// All it says of itself, as one line: "Pi · indexing · 3 tests left".
    pub(super) fn says_itself(&self) -> String {
        std::iter::once(self.conv.agent_name()).chain(self.says()).collect::<Vec<_>>().join(" · ")
    }

    /// That laid out in `r`: cut to the one line, or each on lines of its
    /// own once it was pressed.
    pub(super) fn said_itself(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        let (laid, _) = in_lines(&self.says_itself(), &[], r, scale);
        if !self.says_all {
            let shown = laid.shown.clone();
            return (laid, vec![shown]);
        }
        let width = laid.spots.rect(Part::Words).unwrap_or_default().width;
        let lines = self.says().flat_map(|words| lines_of(words, Style::Entry, width, LINES, scale)).take(LINES).collect();
        (laid, lines)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::composer::Press;
    use super::super::view::Want;
    use super::*;

    #[test]
    fn what_an_extension_says_is_one_line_and_whole_once_pressed() {
        let mut talk = chat();
        hears(&mut talk, &[r#"{"state":{"phase":"quiet","status":[{"id":"status:a","text":"indexing"},{"id":"widget:b","text":"3 tests left"}]}}"#.into()]);
        assert!(talk.says_shown() && talk.says_itself().ends_with(" · indexing · 3 tests left"), "{}", talk.says_itself());
        let r = Rect { x: 0, y: 0, width: 600, height: 38 };
        assert_eq!(talk.said_itself(r, 1.).1.len(), 1);
        let one = talk.notices_height(600., 1.);
        talk.dock_press(Press::Says);
        assert_eq!(talk.said_itself(r, 1.).1, ["indexing", "3 tests left"]);
        assert!(talk.notices_height(600., 1.) > one);
        // Something of more use stands there alone.
        talk.composer.warning = Some("It is not there.".into());
        assert_eq!(talk.notices_height(600., 1.), one);
        talk.composer.warning = None;
        hears(&mut talk, &[r#"{"state":{"phase":"quiet"}}"#.into()]);
        assert_eq!(talk.notices_height(600., 1.), 0.);
    }

    #[test]
    fn a_chat_that_weighs_on_its_computer_says_so_and_puts_its_agent_to_sleep() {
        let mut talk = chat();
        hears(&mut talk, &[r#"{"state":{"phase":"quiet","memory":{"bytes":6200000000,"text":"Uses 6.2 GB; this Mac is short of memory."}}}"#.into()]);
        assert_eq!((talk.memory_words(), talk.sleep_button().len()), (Some("Uses 6.2 GB; this Mac is short of memory."), 0));
        talk.can_sleep = true;
        assert_eq!(talk.sleep_button(), ["Put to Sleep"]);
        talk.dock_press(Press::Sleep);
        assert!(matches!(talk.wants.pop(), Some(Want::Sleep(1))));
    }
}
