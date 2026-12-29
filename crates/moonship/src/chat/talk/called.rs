//! What the conversation is called by its person (0.52). An agent that keeps
//! names of its own is given it: the conversation goes by it in that one's
//! list too, and here once its tab is closed. For another the journal keeps
//! it, and what that agent calls the conversation later is no other name.

use super::*;
use crate::chat::asked::NOT_HERE;
use crate::chat::drive::BY_PERSON;
use crate::chat::drive::open::Refusal;
use crate::chat::naming::{self, By, Said};

/// In the head: the name is the person's, and the agent knows nothing of it.
const OURS: &str = crate::chat::journal::NAMED;

/// In the head: the conversation began with what was said before it, as where
/// another agent goes on, and the name its agent makes of that is none.
pub(super) const HANDED: &str = "handed";

const NOTHING_SAID: &str = "It has a name once something was said in it.";
const NO_NAME: &str = "Write a name.";

impl Talk {
    /// Whether it can be named: it is a conversation of its agent's, and
    /// something was said in it, which a message that waits, as for a setup,
    /// was not yet. The agent's own program names it while that
    /// has it; a Helper goes by what it was asked.
    pub(super) fn can_be_named(&self) -> bool {
        !self.helper && !self.in_terminal() && self.head.str("session").is_some_and(|session| !session.is_empty()) && self.entries.iter().any(|entry| entry.kind == "user" && entry.at >= self.since && entry.item.as_ref().and_then(|item| item.str("state")) != Some("waiting"))
    }

    /// `name`: a name for the conversation, or with `anew` one made of what
    /// was said, which changes nothing yet. None where it is answered later.
    pub(super) fn name(&mut self, key: &str, request: &J, driver: &mut dyn Driver) -> Option<Result<J, String>> {
        if self.later.waits(key) {
            return None;
        }
        if !self.can_be_named() {
            return Some(Err(if self.in_terminal() { "It goes on in the Terminal now: bring the chat back first." } else { NOTHING_SAID }.into()));
        }
        let said = |part: &str| request.str(part).unwrap_or_default().to_owned();
        if request.flag("anew") {
            let given = naming::given(&self.what_was_said());
            let by = By { asked: said("profile"), agent: self.head.str("agent").unwrap_or_default().to_owned(), home: driver.home() };
            let (how, folder) = (said("how"), self.head.str("folder").unwrap_or_default().to_owned());
            self.later.long("name", key, naming::PATIENCE, move || naming::written(&given, &how, &by, &folder));
            return None;
        }
        let Some(name) = crate::conversations::titled(&said("text")) else { return Some(Err(NO_NAME.into())) };
        match driver.asks(key, "name", &J::obj().with("text", name.as_str())) {
            Ok(None) => {
                self.later.wait(key, true);
                self.naming.push((key.to_owned(), name));
                None
            }
            Ok(Some(_)) => Some(Ok(self.goes_by(&name, false))),
            Err(why) if why == NOT_HERE => Some(Ok(self.goes_by(&name, true))),
            Err(why) => Some(Err(why)),
        }
    }

    /// The conversation goes by `name` from here on, which is `ours` where no
    /// agent keeps it.
    fn goes_by(&mut self, name: &str, ours: bool) -> J {
        self.chosen("title", &J::from(name));
        if ours || self.head.flag(OURS) {
            self.chosen(OURS, &J::Bool(ours));
        }
        J::obj().with("name", name)
    }

    /// What the agent said to a request: where that was a name, it has it
    /// now, or the conversation keeps the one it had.
    pub(super) fn named_there(&mut self, key: &str, result: Result<J, Refusal>) -> Result<J, Refusal> {
        let Some(at) = self.naming.iter().position(|(of, _)| of == key) else { return result };
        let (_, name) = self.naming.remove(at);
        result.map(|_| self.goes_by(&name, false))
    }

    /// What the agent tells of the conversation, without what it calls it
    /// where it goes by a name that the agent does not know, or by the one it
    /// had before the agent went on with it.
    pub(super) fn but_its_name(&self, mut change: J) -> J {
        let by_person = change.remove(BY_PERSON).is_some();
        if self.head.flag(OURS) || !by_person && self.head.flag(HANDED) && self.head.str("title").is_some() {
            change.remove("title");
        }
        change
    }

    /// Another conversation begins here: it has no name yet.
    pub(super) fn goes_by_none(&mut self) {
        for of in ["title", OURS, HANDED] {
            if self.head.get(of).is_some_and(|told| *told != J::Null) {
                self.chosen(of, &J::Null);
            }
        }
    }

    /// What was said since this conversation began, for a name to be made of:
    /// the person's first message, and the newest of each side.
    fn what_was_said(&self) -> Vec<Said> {
        let from = self.begun();
        let of = |kind: &str| (from..self.entries.len()).filter(|&at| self.entries[at].kind == kind && self.entries[at].at >= self.since).collect::<Vec<usize>>();
        let (yours, answers) = (of("user"), of("text"));
        let newest = |all: &[usize]| all[all.len().saturating_sub(naming::NEWEST)..].to_vec();
        let mut places: Vec<usize> = yours.first().copied().into_iter().chain(newest(&yours)).chain(newest(&answers)).collect();
        places.sort_unstable();
        places.dedup();
        let said = |item: J| {
            let you = item.str("kind") == Some("user");
            if item.get("in").is_some() || you && sender(&item).as_deref() == Some(AT_RESET) {
                return None;
            }
            let text = crate::chat::visuals::line::told(item.str("text").unwrap_or_default()).into_owned();
            let files: Vec<&str> = item.arr("files").iter().filter_map(|file| file.str("name")).collect();
            let files = if files.is_empty() { String::new() } else { format!("\n[Files: {}]", files.join(", ")) };
            Some(Said { you, text: text + &files })
        };
        places.into_iter().filter_map(|at| said(self.item(&self.entries[at].id)?)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, person, request, talk};
    use super::*;

    fn spoken(name: &str) -> super::super::tests::Tried {
        let mut talk = talk(name);
        talk.apply(Event::Session("0b0e7c1a-5e6f-4a7b-8c9d-0e1f2a3b4c5d".into()), &mut Taker::default());
        talk
    }

    #[test]
    fn a_name_is_the_agents_too_where_it_keeps_names_and_the_journals_else() {
        let mut talk = spoken("called");
        let mut driver = Taker::default();
        let ask = |talk: &mut super::super::tests::Tried, driver: &mut Taker, key: &str, text: &str| talk.request(&person(), &J::obj().with("key", key).with("do", "name").with("text", text), driver);
        // Nothing was said: there is nothing to name.
        assert!(!talk.can_be_named());
        assert!(ask(&mut talk, &mut driver, "k0", "Mend the parser").contains(NOTHING_SAID));
        talk.put(request(r#"{"id":"u1","kind":"user","text":"The parser drops the last line.","state":"waiting"}"#));
        assert!(!talk.can_be_named(), "it waits still");
        talk.put(request(r#"{"id":"u1","kind":"user","text":"The parser drops the last line.","state":"sent"}"#));
        assert!(talk.state().arr("can").contains(&J::from("name")));
        assert!(ask(&mut talk, &mut driver, "k1", " \u{202e}\n ").contains(NO_NAME));
        // An agent that keeps none: what it calls it later is no other name.
        assert_eq!(ask(&mut talk, &mut driver, "k2", " Mend  the parser\nnow"), r#"{"re":"k2","ok":true,"name":"Mend the parser"}"#);
        talk.apply(Event::Head(J::obj().with("title", "Fixing parser issue").with("effort", "high")), &mut driver);
        assert_eq!(talk.head.str("effort"), Some("high"));
        assert_eq!(talk.state().str("title"), Some("Mend the parser"));
        // One that does answers later, and only then it goes by it.
        driver.names = true;
        assert_eq!(ask(&mut talk, &mut driver, "k3", "The last line"), "");
        assert_eq!((ask(&mut talk, &mut driver, "k3", "The last line").as_str(), talk.title()), ("", Some("Mend the parser")));
        talk.apply(Event::Answer("k3".into(), Ok(J::obj())), &mut driver);
        assert_eq!(talk.take_later(), [("k3".to_owned(), r#"{"re":"k3","ok":true,"name":"The last line"}"#.to_owned())]);
        // Its person may name it there as well.
        talk.apply(Event::Head(J::obj().with("title", "Named in the Terminal")), &mut driver);
        assert_eq!(talk.title(), Some("Named in the Terminal"));
        assert_eq!(ask(&mut talk, &mut driver, "k4", "Never"), "");
        talk.apply(Event::Answer("k4".into(), Err("Claude Code says: no".into())), &mut driver);
        assert!(talk.take_later()[0].1.contains("Claude Code says: no"));
        assert_eq!(talk.title(), Some("Named in the Terminal"));
    }

    #[test]
    fn a_conversation_another_agent_goes_on_with_keeps_its_name_until_its_person_changes_it() {
        let mut talk = spoken("called-handed");
        let mut driver = Taker::default();
        let mut tells = |talk: &mut super::super::tests::Tried, change: J| {
            talk.apply(Event::Head(change), &mut driver);
            (talk.title().map(str::to_owned), talk.head.get(BY_PERSON).is_some())
        };
        let named = |name: &str| J::obj().with("title", name);
        assert_eq!(tells(&mut talk, named("Mend the parser")), (Some("Mend the parser".into()), false));
        // What was said went along with the first message to the next one, which
        // calls its own conversation after that.
        talk.set_head(HANDED, J::Bool(true));
        assert_eq!(tells(&mut talk, named("You are taking over a conversation")), (Some("Mend the parser".into()), false));
        assert_eq!(tells(&mut talk, named("The last line").with(BY_PERSON, true)), (Some("The last line".into()), false));
        // Another begins here: what its agent calls that is its name.
        talk.goes_by_none();
        assert_eq!(tells(&mut talk, named("Sort the rows")), (Some("Sort the rows".into()), false));
    }

    #[test]
    fn a_name_is_made_of_what_was_said_in_this_conversation_and_not_by_the_program() {
        let mut talk = spoken("called-of");
        let said = |n: usize, kind: &str, text: &str| J::obj().with("id", format!("{kind}{n}")).with("kind", kind).with("text", text).with("state", "sent");
        talk.put(said(0, "user", "Another matter"));
        talk.put(J::obj().with("id", "n1").with("kind", "note").with("tone", "plain").with("text", anew("Claude Code")));
        talk.put(said(1, "user", "Mend it").with("files", vec![J::obj().with("name", "parser.rs")]));
        talk.put(said(1, "text", "Mended.\n\n::moonship-visual{file=\"a.html\" title=\"Before and after\"}"));
        talk.put(said(2, "text", "What a sub-agent says").with("in", "s1"));
        talk.put(said(2, "user", "continue").with("by", AT_RESET));
        for n in 3..100 {
            talk.put(said(n, "user", &format!("And {n}")));
        }
        let all = talk.what_was_said();
        assert_eq!(all[..2], [Said { you: true, text: "Mend it\n[Files: parser.rs]".into() }, Said { you: false, text: "Mended.\n\n[Page: Before and after]".into() }]);
        assert_eq!((all.len(), all[2].text.as_str()), (2 + naming::NEWEST, "And 60"));
    }
}
