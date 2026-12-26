//! What stands under a message of the person's: how far it is, in the
//! chat's own quiet words, and what can be done about it, against the right
//! as the message.

use super::feed::{Act, against_right, line_text};
use super::model::{Conversation, Item};
use super::text::{self, Ink, Laid};
use crate::app::glyphs::Style;
use std::rc::Rc;

/// How the words look.
const QUIETLY: text::Look = text::Look { style: Style::Message, line: 17., ink: Ink::Secondary };
/// How high its line of buttons is.
pub const BUTTON: f64 = 18.;
/// From the message to the words, and from the words to the buttons.
const OVER: f64 = 6.;
/// Between two buttons.
const APART: f64 = 18.;

/// Under a message that waits to be read, and under one that never was.
pub const UNREAD: &str = "Waiting to be read";
const STOPPED: &str = "Not read before you stopped it.";

#[derive(Debug, Clone)]
pub struct Below {
    /// What it is of, as the seam calls it: `held`, `unsent` or `unread`.
    pub of: &'static str,
    /// Why, in lines of their own over the rest.
    pub why: Option<Rc<Laid>>,
    /// How far it is, on the line of the buttons; red where it was not sent.
    pub says: Option<(&'static str, bool)>,
    /// Each by what it does and its name, from the right on.
    pub buttons: Vec<(Act, &'static str)>,
}

impl Below {
    /// What stands under message `item` of `c`, its lines at most `most`
    /// wide.
    pub fn of(c: &Conversation, item: &Item, most: f64) -> Option<Below> {
        let laid = |words: &str| Some(Rc::new(against_right(words, QUIETLY, most)));
        let why = item.j.str("why").filter(|why| !why.trim().is_empty());
        let again = || vec![(Act::SendAgain(item.id.clone()), "Send Again")];
        match item.str("state") {
            // Why it was not sent, where the chat says more than that (0.29).
            "failed" => Some(Below { of: "unsent", why: why.and_then(crate::chat::refusal).and_then(|why| laid(&why)), says: Some(("Not sent.", true)), buttons: again() }),
            "unsure" => Some(Below { of: "unsent", why: None, says: Some(("It may have arrived.", false)), buttons: again() }),
            // One the agent has and holds says why, where the chat says.
            "sending" if why.is_some() => {
                let terminal = c.state.flag("follows").then(|| (Act::Note(item.id.clone(), super::view::TERMINAL.into()), "Show Terminal"));
                Some(Below { of: "held", why: why.and_then(laid), says: None, buttons: terminal.into_iter().chain([(Act::DontSend(item.id.clone()), "Don't Send")]).collect() })
            }
            // As its turn was stopped the agent let go of it, else it goes
            // on to it once the turn is over.
            _ if item.j.flag("unread") => {
                let stopped = item.turn.as_deref().and_then(|turn| c.get(turn)).is_some_and(|turn| turn.str("end") == "stopped");
                Some(Below { of: "unread", why: laid(if stopped { STOPPED } else { UNREAD }), says: None, buttons: Vec::new() })
            }
            _ => None,
        }
    }

    /// How high its lines of words are, with the room to the buttons.
    fn words_high(&self) -> f64 {
        self.why.as_ref().map_or(0., |why| why.height + if self.lined() { OVER } else { 0. })
    }

    /// Whether it has a line of buttons.
    fn lined(&self) -> bool {
        self.says.is_some() || !self.buttons.is_empty()
    }

    pub fn high(&self) -> f64 {
        OVER + self.words_high() + if self.lined() { BUTTON } else { 0. }
    }

    pub fn wide(&self) -> f64 {
        let says = self.says.map_or(0., |(says, _)| text::wide(Style::Message, says) + 2.);
        let buttons: f64 = self.buttons.iter().map(|(_, name)| text::wide(Style::Section, name)).sum::<f64>() + APART * self.buttons.len().saturating_sub(1) as f64;
        let line = says + buttons + if says > 0. && buttons > 0. { APART / 2. } else { 0. };
        self.why.as_ref().map_or(0., |why| why.widest).max(line)
    }

    /// Each button's act and name, and its left, top and width, in points
    /// from the corner of a row that is `width` wide.
    pub fn places(&self, width: f64) -> Vec<(&Act, &'static str, f64, f64, f64)> {
        let mut right = width;
        self.buttons
            .iter()
            .map(|(act, name)| {
                let wide = text::wide(Style::Section, name);
                right -= wide;
                let at = right;
                right -= APART;
                (act, *name, at, OVER + self.words_high(), wide)
            })
            .collect()
    }

    /// Where the words stand that are on the line of the buttons: their
    /// left and top.
    pub fn says_at(&self, width: f64) -> (f64, f64) {
        let wide = self.says.map_or(0., |(says, _)| text::wide(Style::Message, says) + 2.);
        let right = self.places(width).last().map_or(width, |(_, _, left, ..)| left - APART / 2.);
        (right - wide, OVER + self.words_high())
    }

    /// Where its lines of words begin.
    pub const TOP: f64 = OVER;

    /// All it says, as one line.
    pub fn words(&self) -> String {
        let why = self.why.iter().flat_map(|why| why.lines.iter().map(line_text));
        why.chain(self.says.map(|(says, _)| says.to_owned())).collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    /// What the agent has and has not read says so, until it is read; where
    /// its turn was stopped it was let go of.
    #[test]
    fn a_message_that_waits_to_be_read_says_so_and_so_does_one_that_never_was() {
        let says = |end: &str, unread: &str| {
            let mut c = Conversation::default();
            c.apply(&J::parse(&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1{end}}},{{"id":"u","kind":"user","turn":"t","at":2,"text":"And the reader","state":"sent"{unread}}}]}}"#)).unwrap());
            Below::of(&c, c.get("u").unwrap(), 400.).map(|below| (below.words(), below.buttons.len()))
        };
        assert_eq!(says("", r#","unread":true"#), Some((UNREAD.to_owned(), 0)));
        assert_eq!(says(r#","end":"stopped""#, r#","unread":true"#), Some((STOPPED.to_owned(), 0)));
        assert_eq!(says(r#","end":"stopped""#, ""), None);
    }
}
