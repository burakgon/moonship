//! An agent for which nobody is signed in signs in from its chat (0.57). Its
//! program asks for that on a card (`chat/talk/signing.rs`), which every
//! window and phone that looks shows. The one where a person pressed Sign In
//! does the rest by itself, once: it opens the page in their own browser, and
//! has copied the code to type there, or gives the keys to the field that
//! takes the one shown there.

use super::server_asks::{of_page, opens};
use super::view::{Talk, Want};
use crate::app::agents::is_the_makers;
use crate::chat::failed::{self, SIGN_IN_HERE};
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long its program may take to say that it began.
const BEGINS: Duration = Duration::from_secs(20);

/// A sign-in that was begun in this window.
#[derive(Debug)]
pub struct Begun {
    at: Instant,
    /// Its program said since that it goes.
    goes: bool,
    /// The page that was opened, and the card whose field got the keys.
    opened: Option<String>,
    keyed: Option<String>,
}

/// Whether a card is one of a sign-in.
pub(super) fn is(ask: &J) -> bool {
    ask.get("signs").is_some()
}

/// Whether the failure `note` says already that nobody is signed in, with the
/// button for it.
fn offers(note: &J) -> bool {
    note.arr("actions").iter().any(|action| action.str("id") == Some(SIGN_IN_HERE))
}

impl Talk {
    /// Where the sign-in is, as its program tells it: for the failure `note`,
    /// or where no failure has it.
    pub(super) fn sign_in_says(&self, note: Option<&str>) -> Option<&str> {
        let signs = self.conv.state.get("signs")?;
        signs.str("says").filter(|_| signs.str("id") == note)
    }

    /// The line over the field, where nobody is signed in: what it says and
    /// its button. None where a failure says that right over it. A program
    /// from before 0.57 leads to the Terminal.
    pub(super) fn signed_out_line(&self) -> Option<(String, &'static str)> {
        let words = || format!("{} is not signed in on this computer.", self.conv.agent_name());
        match self.conv.state.get("signs") {
            Some(signs) if signs.str("id").and_then(|note| self.conv.get(note)).is_some_and(|note| offers(&note.j)) => None,
            Some(signs) => Some((signs.str("says").map_or_else(words, str::to_owned), "Sign In")),
            None => self.conv.state.flag("signin").then(|| (words(), "Sign In in Terminal")),
        }
    }

    /// A press on Sign In, of a failure or over the field: the agent's own
    /// sign-in begins, and what is to be done here for it with it.
    pub(super) fn sign_in_here(&mut self, note: Option<&str>) {
        let mut press = J::obj().with("do", "act").with("action", SIGN_IN_HERE);
        if let Some(note) = note {
            press.set("id", note);
        }
        // Then the page may lead back by itself.
        if !self.route.remote() {
            press.set("here", true);
        }
        self.begun = Some(Begun { at: Instant::now(), goes: false, opened: None, keyed: None });
        self.ask(press);
    }

    /// The button over the field.
    pub(super) fn sign_in_over_the_field(&mut self) {
        if self.conv.state.get("signs").is_some() {
            return self.sign_in_here(None);
        }
        self.ask(J::obj().with("do", "form").with("form", "terminal"));
    }

    /// The page of a sign-in that leads back to the computer its chat runs
    /// on, for a window at that computer.
    pub(super) fn page_back_here(&self) -> Option<&str> {
        self.conv.state.get("signs")?.str("url").filter(|_| !self.route.remote())
    }

    /// Goes on with the sign-in that was begun here, by what its program told
    /// since. Whether that changed what is seen.
    pub(super) fn follow_begun(&mut self) -> bool {
        let Some(begun) = &mut self.begun else { return false };
        let goes = self.conv.state.get("signs").is_some_and(|signs| signs.str("says").is_some());
        // It is through, or was given up.
        if !goes {
            if begun.goes || begun.at.elapsed() > BEGINS {
                self.begun = None;
            }
            return false;
        }
        begun.goes = true;
        let card = self.waiting().find(|ask| is(&ask.j)).cloned();
        let page = match (&card, self.page_back_here()) {
            (_, Some(page)) => Some((page.to_owned(), None)),
            // Where the person sits at its computer Claude Code opens it.
            (Some(card), None) if of_page(&card.j) || self.route.remote() => Some((card.str("url").to_owned(), card.j.str("types").map(str::to_owned))),
            _ => None,
        };
        let new = |begun: &Begun, page: &str| begun.opened.as_deref() != Some(page) && is_the_makers(page);
        let page = page.filter(|(page, _)| self.begun.as_ref().is_some_and(|begun| new(begun, page)));
        let field = card.filter(|card| super::secret::is(card) && self.begun.as_ref().is_some_and(|begun| begun.keyed.as_ref() != Some(&card.id)));
        if page.is_none() && field.is_none() {
            return false;
        }
        if let Some((page, types)) = page {
            if let Some(begun) = &mut self.begun {
                begun.opened = Some(page.clone());
            }
            self.opens_to_sign_in(page, types);
        }
        if let Some(card) = field {
            if let Some(begun) = &mut self.begun {
                begun.keyed = Some(card.id.clone());
            }
            self.bring_forward(card.id.clone());
            self.type_on_card_of(&card.id);
        }
        true
    }

    /// Opens a page to sign in on in the person's own browser, where they are
    /// signed in to much already, with the code to type there copied.
    pub(super) fn opens_to_sign_in(&mut self, page: String, types: Option<String>) {
        self.follow_ask();
        if let Some(code) = types {
            self.copy(code.clone(), code);
        }
        self.wants.push(Want::OpenOutside(self.terminal, page));
        if let Some(asking) = self.asking.as_mut() {
            opens(asking);
        }
    }

    /// What is done about a failure that only this module does. Whether that
    /// was `action`.
    pub(super) fn signs_for(&mut self, note: &str, action: &str) -> bool {
        match action {
            SIGN_IN_HERE => self.sign_in_here(Some(note)),
            // As a program from before 0.57 names it.
            failed::SIGN_IN => self.wants.push(Want::Login(self.terminal, note.to_owned())),
            _ => return false,
        }
        true
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::{Pick, tests::heard::{chat, hears, tells}};
    use super::super::sending::pressed;
    use super::super::server_asks::OPEN;
    use super::*;
    use crate::app::connection::Connection;

    const CODEX: &str = r#""of":"link","signs":"codex","types":"LAB1-23456","server":"Codex","title":"Sign in to Codex with the code LAB1-23456: open the page and type it there.","url":"https://auth.openai.com/codex/device","what":"https://auth.openai.com/codex/device","choices":[{"id":"done","name":"Done","main":true},{"id":"decline","name":"Cancel","no":true}]"#;
    const CLAUDE: &str = r#""of":"secret","signs":"claude","title":"Sign in to Claude Code","url":"https://claude.ai/oauth/authorize?code=true","fields":[{"id":"CODE","name":"Code","needed":true}]"#;

    /// A chat for which nobody is signed in, on this computer or on another,
    /// its failure `n` last.
    fn signed_out(elsewhere: bool) -> Talk {
        let mut talk = chat();
        if elsewhere {
            talk.route = Connection::unreached("workbench");
        }
        hears(&mut talk, &[r#"{"state":{"signin":true,"signs":{"id":"n"}},"set":[{"id":"n","kind":"note","at":2,"tone":"bad","text":"Codex is not signed in on this computer.","failure":{"kind":"signin"},"actions":[{"id":"sign-in-here","name":"Sign In"}]}]}"#.into()]);
        talk
    }

    /// The program tells where the sign-in is, and its card where one stands
    /// there, by its id.
    fn goes(talk: &mut Talk, signs: &str, card: Option<(&str, &str)>) {
        let asks = card.map(|(id, _)| format!(r#""{id}""#)).unwrap_or_default();
        let state = format!(r#"{{"state":{{"signin":true,"asks":[{asks}],"signs":{signs}}}}}"#);
        let card = card.map(|(id, card)| tells(id, card, "open").swap_remove(0));
        hears(talk, &card.into_iter().chain([state]).collect::<Vec<_>>());
    }

    /// What the window did by itself since: what it copied and opened.
    fn did(talk: &mut Talk) -> Vec<String> {
        talk.follow_ask();
        talk.follow_begun();
        std::mem::take(&mut talk.wants)
            .into_iter()
            .filter_map(|want| match want {
                Want::Clipboard(text) => Some(format!("copied {text}")),
                Want::OpenOutside(_, page) => Some(format!("opened {page}")),
                _ => None,
            })
            .collect()
    }

    fn buttons(talk: &Talk) -> Vec<String> {
        talk.ask_shown().unwrap().j.arr("choices").iter().filter_map(|choice| choice.str("name").map(str::to_owned)).collect()
    }

    /// Drawn long enough to be read, so that a press on it counts.
    fn presses(talk: &mut Talk, choice: &str) {
        let asking = talk.asking.as_mut().unwrap();
        (asking.drawn, asking.seen_end, asking.guarded, asking.next, asking.since, asking.came) = (true, true, false, false, None, None);
        talk.card_press(&Pick::Choice(choice.into()));
    }

    const WAITS: &str = r#"{"id":"n","says":"Waiting for you to sign in."}"#;
    const OPENED: [&str; 2] = ["copied LAB1-23456", "opened https://auth.openai.com/codex/device"];

    /// The page opens once by itself, with its code copied, where Sign In was
    /// pressed; every other window and phone shows both and does nothing.
    #[test]
    fn the_page_opens_with_its_code_copied_where_sign_in_was_pressed_and_nowhere_else() {
        let (mut pressed, mut looks) = (signed_out(true), signed_out(true));
        pressed.helps_press("n", SIGN_IN_HERE);
        let request = pressed.asked.last().unwrap().1.clone();
        assert_eq!((request.str("action"), request.str("id"), request.flag("here")), (Some("sign-in-here"), Some("n"), false));
        goes(&mut pressed, r#"{"id":"n","says":"Starting the sign-in…"}"#, None);
        assert_eq!((did(&mut pressed), pressed.sign_in_says(Some("n"))), (vec![], Some("Starting the sign-in…")));
        for talk in [&mut pressed, &mut looks] {
            goes(talk, WAITS, Some(("i1", CODEX)));
        }
        assert_eq!((did(&mut pressed), did(&mut pressed)), (OPENED.map(str::to_owned).to_vec(), vec![]));
        assert_eq!((did(&mut looks), buttons(&looks), buttons(&pressed)), (vec![], vec!["Open Page".to_owned(), "Cancel".into()], vec!["Open Again".to_owned(), "Cancel".into()]));
        let ask = looks.ask_shown().unwrap().into_owned();
        assert_eq!((ask.str("title"), ask.str("code"), ask.str("what"), ask.str("whose")), ("Sign in to Codex", "LAB1-23456", "auth.openai.com", ""));
        // By a press there, too, and once more where it opened already.
        for talk in [&mut looks, &mut pressed] {
            presses(talk, OPEN);
            assert_eq!(did(talk), OPENED);
        }
        // Through: another sign-in is another press.
        goes(&mut pressed, "{}", None);
        assert_eq!((did(&mut pressed), pressed.begun.is_none()), (vec![], true));
    }

    /// The code of Claude Code's page goes in a field that has the keys, also
    /// on the card that comes after a code it did not take. At the computer
    /// where it runs it opens its page itself.
    #[test]
    fn the_field_for_the_code_has_the_keys_and_its_page_opens_once() {
        for elsewhere in [true, false] {
            let mut talk = signed_out(elsewhere);
            talk.helps_press("n", SIGN_IN_HERE);
            assert_eq!(talk.asked.last().unwrap().1.flag("here"), !elsewhere);
            for (id, opens) in [("i1", elsewhere), ("i2", false)] {
                goes(&mut talk, WAITS, Some((id, CLAUDE)));
                assert_eq!(did(&mut talk), if opens { vec!["opened https://claude.ai/oauth/authorize?code=true"] } else { vec![] }, "{elsewhere} {id}");
                assert!(talk.types_on_card(), "{elsewhere} {id}");
                hears(&mut talk, &[format!(r#"{{"gone":["{id}"]}}"#)]);
                goes(&mut talk, r#"{"id":"n","says":"Checking the sign-in…"}"#, None);
                assert_eq!(did(&mut talk), Vec::<String>::new());
            }
        }
    }

    /// What is written while its card stands is a message, as in any chat at
    /// rest, and no answer to it: Return leaves the key to the field, Stop
    /// does not stand there, and Cancel takes none of it along.
    #[test]
    fn what_is_written_under_its_card_is_a_message() {
        const RETURN: u16 = 0x24;
        let here = r#""of":"allow","signs":"codex","title":"Sign in to Codex","choices":[{"id":"decline","name":"Cancel","no":true}]"#;
        for (card, before) in [(CODEX, false), (CODEX, true), (here, false)] {
            let mut talk = signed_out(true);
            if before {
                talk.composer.set("And the tests");
            }
            goes(&mut talk, WAITS, Some(("i1", card)));
            talk.follow_ask();
            assert!(!talk.stops() && !talk.instead() && !talk.behind_the_card());
            talk.composer.set("And the tests");
            assert!(!talk.card_key(&pressed(RETURN, 0), 1.) && !talk.instead() && !talk.behind_the_card(), "{card} {before}");
            presses(&mut talk, "decline");
            let answer = talk.asked.last().unwrap().1.clone();
            assert_eq!((answer.str("choice"), answer.get("words"), talk.composer.text()), (Some("decline"), None, "And the tests"));
        }
    }

    /// Codex's page leads back to the computer it runs on: only a window at
    /// that opens it, and nothing but a page of its maker's opens by itself.
    #[test]
    fn a_page_that_leads_back_opens_at_its_own_computer_alone() {
        let page = "https://auth.openai.com/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A1455";
        let card = r#""of":"allow","signs":"codex","title":"Sign in to Codex","choices":[{"id":"decline","name":"Cancel","no":true}]"#;
        for (elsewhere, url, opens) in [(false, page, true), (true, page, false), (false, "https://openai.example/a", false)] {
            let mut talk = signed_out(elsewhere);
            talk.helps_press("n", SIGN_IN_HERE);
            goes(&mut talk, &format!(r#"{{"id":"n","says":"Waiting for you to sign in.","url":"{url}"}}"#), Some(("i1", card)));
            assert_eq!(did(&mut talk), if opens { vec![format!("opened {url}")] } else { vec![] });
            assert_eq!(buttons(&talk).len(), if elsewhere { 1 } else { 2 });
        }
    }

    /// One line says that nobody is signed in: the failure's own, or where
    /// that is gone the one over the field. A program from before 0.57 has no
    /// sign-in of its own and leads to the Terminal.
    #[test]
    fn that_nobody_is_signed_in_is_said_once_with_the_way_that_is_there() {
        let mut talk = signed_out(true);
        let line = |talk: &Talk| talk.signed_out_line().map(|(words, button)| (words.contains("is not signed in on this computer."), button));
        assert_eq!(line(&talk), None);
        goes(&mut talk, "{}", None);
        assert_eq!(line(&talk), Some((true, "Sign In")));
        talk.sign_in_over_the_field();
        let request = talk.asked.last().unwrap().1.clone();
        assert_eq!((request.str("action"), request.str("id")), (Some("sign-in-here"), None));
        goes(&mut talk, r#"{"says":"Checking the sign-in…"}"#, None);
        assert_eq!(talk.signed_out_line(), Some(("Checking the sign-in…".to_owned(), "Sign In")));
        let mut old = chat();
        hears(&mut old, &[r#"{"state":{"signin":true}}"#.into()]);
        assert_eq!(line(&old), Some((true, "Sign In in Terminal")));
        old.sign_in_over_the_field();
        assert_eq!(old.asked.last().unwrap().1.str("form"), Some("terminal"));
    }
}
