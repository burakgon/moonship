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

/// Whether message `item`, which the agent has and has not read, comes back
/// from it to be changed (0.55).
pub fn comes_back(c: &Conversation, item: &Item) -> bool {
    waits_there(c, item) && crate::chat::sender(&item.j).is_none() && c.state.arr("can").iter().any(|can| can.as_str() == Some("unsend"))
}

/// As its turn was stopped the agent let go of it.
fn waits_there(c: &Conversation, item: &Item) -> bool {
    item.kind == "user" && item.j.flag("unread") && item.turn.as_deref().and_then(|turn| c.get(turn)).is_none_or(|turn| turn.str("end") != "stopped")
}

/// Leads to the scheduled task that sent a message.
pub const TASK: &str = "open-task";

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
    /// Whether that line is too short for both: the words go over it.
    apart: bool,
}

impl Below {
    /// What stands under message `item` of `c`, its lines of words at most
    /// `most` wide, in a column `room` wide.
    pub fn of(c: &Conversation, item: &Item, most: f64, room: f64) -> Option<Below> {
        let laid = |words: &str| Some(Rc::new(against_right(words, QUIETLY, most)));
        let why = item.j.str("why").filter(|why| !why.trim().is_empty());
        let (id, plain) = (|| item.id.clone(), Below { of: "unsent", why: None, says: None, buttons: Vec::new(), apart: false });
        // An older program only sends it again, and leaves this one there.
        let away = |of: Vec<(Act, &'static str)>| if c.state.arr("can").iter().any(|can| can.as_str() == Some("instead")) { of } else { Vec::new() };
        let again = || away(vec![(Act::Dismiss(id()), "Dismiss"), (Act::DontSend(id()), "Edit")]).into_iter().chain([(Act::SendAgain(id()), "Send Again")]).collect();
        let mut below = match item.str("state") {
            // Why it was not sent, where the chat says more than that (0.29).
            "failed" => Below { why: why.and_then(crate::chat::refusal).and_then(|why| laid(&why)), says: Some(("Not sent.", true)), buttons: again(), ..plain },
            "unsure" => Below { says: Some(("It may have arrived.", false)), buttons: again(), ..plain },
            // One the agent has and holds says why, where the chat says.
            "sending" if why.is_some() => {
                let terminal = c.state.flag("follows").then(|| (Act::Note(id(), super::view::TERMINAL.into()), "Show Terminal"));
                Below { of: "held", why: why.and_then(laid), buttons: terminal.into_iter().chain([(Act::DontSend(id()), "Don’t Send")]).collect(), ..plain }
            }
            _ if comes_back(c, item) => Below { of: "unread", says: Some((UNREAD, false)), buttons: vec![(Act::DontSend(id()), "Edit")], ..plain },
            _ if item.j.flag("unread") => Below { of: "unread", why: laid(if waits_there(c, item) { UNREAD } else { STOPPED }), ..plain },
            // One a scheduled task sent leads to it (0.53).
            "sent" if item.j.get("task").and_then(|task| task.str("id")).is_some() => Below { of: "task", buttons: vec![(Act::Note(id(), TASK.into()), "Open Task")], ..plain },
            _ => return None,
        };
        below.apart = below.wide() > room;
        Some(below)
    }

    /// From the message to the line of the buttons: its lines of words, and
    /// the room under each.
    fn to_buttons(&self) -> f64 {
        let lined = self.says.is_some() || !self.buttons.is_empty();
        OVER + self.why.as_ref().map_or(0., |why| why.height + if lined { OVER } else { 0. }) + if self.apart { BUTTON + OVER } else { 0. }
    }

    pub fn high(&self) -> f64 {
        self.to_buttons() + if self.says.is_some() || !self.buttons.is_empty() { BUTTON } else { 0. }
    }

    pub fn wide(&self) -> f64 {
        let says = self.says.map_or(0., |(says, _)| text::wide(Style::Message, says) + 2.);
        let buttons: f64 = self.buttons.iter().map(|(_, name)| text::wide(Style::Section, name)).sum::<f64>() + APART * self.buttons.len().saturating_sub(1) as f64;
        let line = if self.apart { says.max(buttons) } else { says + buttons + if says > 0. && buttons > 0. { APART / 2. } else { 0. } };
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
                (act, *name, at, self.to_buttons(), wide)
            })
            .collect()
    }

    /// Where the words stand that are on the line of the buttons, or over
    /// it: their left and top.
    pub fn says_at(&self, width: f64) -> (f64, f64) {
        let wide = self.says.map_or(0., |(says, _)| text::wide(Style::Message, says) + 2.);
        if self.apart {
            return (width - wide + 2., self.to_buttons() - BUTTON - OVER);
        }
        let right = self.places(width).last().map_or(width, |(_, _, left, ..)| left - APART / 2.);
        (right - wide, self.to_buttons())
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
        let says = |can: &str, end: &str, unread: &str| {
            let mut c = Conversation::default();
            c.apply(&J::parse(&format!(r#"{{"n":1,"state":{{"can":[{can}]}},"set":[{{"id":"t","kind":"turn","at":1{end}}},{{"id":"u","kind":"user","turn":"t","at":2,"text":"And the reader","state":"sent"{unread}}}]}}"#)).unwrap());
            Below::of(&c, c.get("u").unwrap(), 400., 600.).map(|below| (below.words(), below.buttons.len()))
        };
        assert_eq!(says("", "", r#","unread":true"#), Some((UNREAD.to_owned(), 0)));
        assert_eq!(says("", r#","end":"stopped""#, r#","unread":true"#), Some((STOPPED.to_owned(), 0)));
        assert_eq!(says("", r#","end":"stopped""#, ""), None);
        // An agent that gives it back has it changed; not what another agent
        // said to it.
        let unsend = r#""unsend""#;
        assert_eq!(says(unsend, "", r#","unread":true"#), Some((UNREAD.to_owned(), 1)));
        assert_eq!(says(unsend, r#","end":"stopped""#, r#","unread":true"#), Some((STOPPED.to_owned(), 0)));
        assert_eq!(says(unsend, "", r#","unread":true,"by":"Codex""#).map(|(_, buttons)| buttons), Some(0));
    }
}
