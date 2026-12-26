//! What stands in the prompt of a chat's Terminal and is taken over here
//! (0.49): words that were begun there and not sent, which stand over the
//! field until they go on in it, and what Claude Code proposes to say next,
//! which the empty field shows as its own prompt does.

use super::notices::offered;
use super::view::{Talk, Want};
use crate::chat::{js::J, open::Offer};

/// The most of the words that the line over the field says.
const SAYS: usize = 200;

impl Talk {
    /// The words that stand unsent there, and whether they can be taken out:
    /// where only its screen tells of them they cannot.
    fn unsent_there(&self) -> Option<(&str, bool)> {
        let unsent = self.conv.state.get("unsent").filter(|_| self.composer.editing.is_none())?;
        Some((unsent.str("text").filter(|words| !words.trim().is_empty())?, unsent.flag("take")))
    }

    /// The line over the field that says so, and its button.
    pub(super) fn unsent_line(&self) -> Option<(String, &'static str)> {
        let (words, takes) = self.unsent_there()?;
        let mut line = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some((end, _)) = line.char_indices().nth(SAYS) {
            line.truncate(end);
            line.push('…');
        }
        Some((format!("Unsent in the Terminal: “{line}”"), if takes { "Move Here" } else { offered(Offer::Terminal) }))
    }

    /// A press on it: the words go on in this field, under what stands there,
    /// and out of the Terminal's prompt; or the Terminal is shown.
    pub(super) fn move_here(&mut self) {
        let Some((words, takes)) = self.unsent_there() else { return };
        if !takes {
            return self.wants.push(Want::Terminal(self.terminal));
        }
        let (words, there) = (words.to_owned(), self.composer.text().trim_end());
        let whole = if there.is_empty() { words.clone() } else { format!("{there}\n{words}") };
        self.composer.set(&whole);
        self.composer.warning = None;
        self.after_edit();
        self.ask(J::obj().with("do", "take").with("text", words));
    }

    /// What Claude Code proposes to say next, while the field is empty.
    pub(super) fn proposed(&self) -> Option<&str> {
        self.conv.state.str("proposes").filter(|_| self.composer.empty() && self.composer.editing.is_none())
    }

    /// Tab, or the arrow to the right: it stands in the field, to be sent or
    /// written on. Whether there was any.
    pub(super) fn takes_proposed(&mut self) -> bool {
        let Some(words) = self.proposed().map(str::to_owned) else { return false };
        self.composer.set(&words);
        self.after_edit();
        true
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::hears;
    use super::super::composer::Press;
    use super::*;

    /// The chat of a Terminal whose state has `more`.
    fn chat(more: &str) -> Talk {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("old"), true);
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c"}"#.into(), format!(r#"{{"n":1,"ready":true,"state":{{"follows":true,"phase":"quiet",{more}}}}}"#)]);
        talk
    }

    #[test]
    fn words_left_in_the_terminal_go_on_under_those_in_the_field() {
        let mut talk = chat(r#""unsent":{"text":"and then\nthe tests","take":true}"#);
        assert_eq!(talk.unsent_line(), Some(("Unsent in the Terminal: “and then the tests”".into(), "Move Here")));
        talk.composer.set("Mend it\n");
        talk.dock_press(Press::Unsent);
        assert_eq!(talk.composer.text(), "Mend it\nand then\nthe tests");
        let asked = talk.asked.iter().find(|(_, asked)| asked.str("do") == Some("take")).map(|(_, asked)| asked.str("text").unwrap_or_default().to_owned());
        assert_eq!(asked.as_deref(), Some("and then\nthe tests"));
        // Known from its screen alone, they are there: it is shown.
        let mut talk = chat(r#""unsent":{"text":"and then"}"#);
        assert_eq!(talk.unsent_line().unwrap().1, "Show Terminal");
        talk.dock_press(Press::Unsent);
        assert!(talk.composer.empty() && matches!(talk.wants.pop(), Some(Want::Terminal(1))));
    }

    #[test]
    fn what_is_proposed_stands_in_the_empty_field_alone() {
        let mut talk = chat(r#""proposes":"run the tests""#);
        assert!(talk.proposed() == Some("run the tests") && talk.takes_proposed());
        assert!(!talk.takes_proposed(), "it is there already");
        assert_eq!((talk.composer.text(), talk.proposed()), ("run the tests", None));
    }
}
