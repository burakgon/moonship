//! That a chat goes on elsewhere, all of it (0.51): over its field stands
//! where to, with a way there, for as long as nothing more was done here, and
//! what is sent here after all is asked about once, for the one there does not
//! hear of it. The window asks (`window/carried.rs`); the chat's program makes
//! the copy (`chat/host/carrying.rs`).

use super::model::Conversation;
use super::takeback::{Answered, can};
use super::view::{Talk, Want};
use crate::app::{connection::Connection, sidebar::Bar};
use crate::chat::js::J;

/// The ways that `can` names of going on elsewhere: under another account.
pub const ACCOUNT: &str = "account";

/// What the one it left asks of the window, with its Terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// To where it goes on.
    Open(u32),
    /// Its person is about to send something here all the same: after the turn
    /// that runs, or now.
    Send { terminal: u32, after: bool },
}

/// What the question before a copy is made has to know of the chat.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stands {
    /// How many tokens it holds, all of which are read once more.
    pub tokens: Option<f64>,
    /// What runs in the background, which stays with it.
    pub background: Vec<String>,
    /// Its plan stopped it, and nothing was said since.
    pub stopped: bool,
}

/// Where a chat goes on: who keeps the conversation there, its id, and
/// whether it is one of Moonship's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    pub agent: String,
    pub session: String,
    pub own: bool,
}

/// Where it goes on, as its program tells it.
fn went(conv: &Conversation) -> Option<&J> {
    conv.state.get("carried").filter(|told| told.str("session").is_some_and(|session| !session.is_empty()))
}

/// "as Work", or "on studio" where that is another computer.
fn whereto(told: &J) -> String {
    let to = told.str("to").unwrap_or_default();
    if told.str("of") == Some("computer") { format!("on {to}") } else { format!("as {to}") }
}

impl Talk {
    /// Whether it goes on elsewhere, and nothing was done here since.
    pub(super) fn goes_on_elsewhere(&self) -> bool {
        went(&self.conv).is_some()
    }

    /// The line over the field that says so, and its button.
    pub(super) fn carried_line(&self) -> Option<(String, Option<&'static str>)> {
        if let Some(told) = self.conv.state.get("carry").filter(|told| told.str("to").is_some()) {
            return Some((format!("Goes on {} in a moment…", whereto(told)), None));
        }
        went(&self.conv).map(|told| (format!("Goes on {}.", whereto(told)), Some("Open")))
    }

    /// Whether what is written is to be asked about before it goes: once for
    /// each time that it went on elsewhere. What begins another conversation is
    /// for none of the two.
    pub(super) fn asks_where(&mut self, after: bool) -> bool {
        let at = went(&self.conv).map(|told| told.num("at").unwrap_or_default());
        if at.is_none() || at == self.here || self.composer.anew {
            return false;
        }
        self.wants.push(Want::Carried(Ask::Send { terminal: self.terminal, after }));
        true
    }
}

/// The answer to what asked for a copy: where that is, or why there is none.
pub(super) fn answered(talk: &mut Talk, answer: &J) -> bool {
    match (answer.str("error"), answer.num("terminal")) {
        (None, Some(there)) => talk.takeback.answer(Answered::Carried(there as u32, answer.str("session").unwrap_or_default().to_owned())),
        (why, _) => talk.composer.warning = Some(why.unwrap_or("This chat’s program did not say where it goes on: look for it in the list.").to_owned()),
    }
    true
}

impl super::Talks {
    fn talk_to(&mut self, route: &Connection, terminal: u32) -> Option<&mut Talk> {
        self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route))
    }

    /// What there is to know of the chat of `terminal` before all of it goes
    /// on under another account; none where it cannot. One that works can,
    /// once it is quiet.
    pub fn before_carry(&self, route: &Connection, terminal: u32) -> Option<Stands> {
        let talk = self.talk_of(route, terminal).filter(|talk| can(&talk.conv, ACCOUNT))?;
        let works = super::work::works(&talk.conv).into_iter();
        Some(Stands {
            tokens: talk.conv.state.get("context").and_then(|context| context.num("used")).filter(|used| *used > 0.),
            background: works.map(|work| if work.title.is_empty() { work.what } else { work.title }).collect(),
            stopped: talk.conv.state.get("usedUp").is_some_and(|stop| *stop != J::Null),
        })
    }

    /// Whether the chat of `terminal` is one of Moonship's own.
    pub fn is_own(&self, route: &Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| !talk.followed)
    }

    /// Whether the agent of the chat of `terminal` is at work, or asks.
    pub fn works(&self, route: &Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| talk.conv.at_work())
    }

    /// Has the program of the chat of `terminal` make the copy that goes on as
    /// `profile`, and say "continue" there at once where `go`.
    pub fn carry(&mut self, route: &Connection, terminal: u32, profile: &str, go: bool) {
        let Some(talk) = self.talk_to(route, terminal) else { return };
        // What was said of an earlier try is over.
        talk.composer.warning = None;
        let request = J::obj().with("do", "carry").with("profile", profile);
        talk.ask(if go { request.with("go", true) } else { request });
    }

    /// The copy `session` of the conversation in `terminal` shows as that one
    /// does: as a chat, or in its Terminal.
    pub fn shows_as(&mut self, route: &Connection, bar: &Bar, terminal: u32, session: &str) {
        if bar.chat_of(terminal).is_none() && !session.is_empty() && self.forms.chat(route, bar, terminal) {
            self.forms.goes_on(route, session);
        }
    }

    /// Where the chat of `terminal` goes on, for a press of Open.
    pub fn carried_to(&self, route: &Connection, terminal: u32) -> Option<There> {
        let talk = self.talk_of(route, terminal)?;
        let session = went(&talk.conv)?.str("session")?.to_owned();
        Some(There { agent: talk.conv.hello.str("agent").unwrap_or_default().to_owned(), session, own: !talk.followed })
    }

    /// How the question about sending in the one it left names the other.
    pub fn carried_as(&self, route: &Connection, terminal: u32) -> Option<String> {
        self.talk_of(route, terminal).and_then(|talk| went(&talk.conv).map(whereto))
    }

    /// The person said to send it here: what is written goes, and nothing is
    /// asked of it again.
    pub fn send_here(&mut self, route: &Connection, terminal: u32, after: bool) {
        let Some(talk) = self.talk_to(route, terminal) else { return };
        talk.here = went(&talk.conv).map(|told| told.num("at").unwrap_or_default());
        talk.send(after);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::hears;
    use super::super::composer::Press;
    use super::*;

    /// A chat whose state has `more`.
    fn chat(more: &str) -> Talk {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("old"), true);
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c","agent":"claude"}"#.into(), state(more)]);
        talk
    }

    fn state(more: &str) -> String {
        format!(r#"{{"n":1,"ready":true,"state":{{"follows":true,"phase":"quiet"{more}}}}}"#)
    }

    const WENT: &str = r#","carried":{"to":"Work","of":"account","profile":"claude@work","session":"s2","at":1798369500000}"#;

    #[test]
    fn over_the_field_stands_where_it_goes_on_and_a_way_there() {
        assert_eq!(chat("").carried_line(), None);
        assert_eq!(chat(r#","carry":{"to":"Work","of":"account","at":"packs"}"#).carried_line(), Some(("Goes on as Work in a moment…".into(), None)));
        let mut talk = chat(WENT);
        assert_eq!(talk.carried_line(), Some(("Goes on as Work.".into(), Some("Open"))));
        assert_eq!(chat(&WENT.replace("account", "computer").replace("Work", "workbench")).carried_line().unwrap().0, "Goes on on workbench.");
        talk.dock_press(Press::Carried);
        assert!(matches!(talk.wants.pop(), Some(Want::Carried(Ask::Open(1)))));
        // Once something was done here after all, nothing is said of it.
        hears(&mut talk, &[state("").replace(r#""n":1"#, r#""n":2"#)]);
        assert_eq!(talk.carried_line(), None);
    }

    /// Where its plan stopped it, what starts in its profile's place goes on
    /// with all of it only where it is an account of the same agent and the
    /// chat's program can make the copy: the button says which it is.
    #[test]
    fn where_its_plan_stopped_it_the_button_says_whether_all_of_it_goes_on() {
        let says = |can: &str, same: bool| {
            let mut talk = chat(&format!(r#","can":[{can}],"usedUp":{{"until":1798369500000}}"#));
            talk.going.plan = Some(super::super::going_on::Plan { fallback: Some("Work".into()), same, ..Default::default() });
            talk.going_forms().2.into_iter().map(|(_, says)| says).collect::<Vec<_>>()
        };
        assert_eq!(says(r#""account""#, true), ["Continue as Work"]);
        assert_eq!(says(r#""account""#, false), ["Continue with Work"]);
        assert_eq!(says("", true), ["Continue with Work"]);
    }

    fn sent(talk: &Talk) -> Vec<&str> {
        talk.asked.iter().filter(|(_, request)| request.str("do") == Some("send")).filter_map(|(_, request)| request.str("text")).collect()
    }

    #[test]
    fn what_is_sent_in_the_one_it_left_is_asked_about_once_and_stays_in_the_field_until_then() {
        let mut talk = chat(WENT);
        talk.composer.set("and the docs");
        assert!(!talk.send(false));
        assert!(matches!(talk.wants.pop(), Some(Want::Carried(Ask::Send { terminal: 1, after: false }))));
        assert_eq!((talk.composer.text(), sent(&talk)), ("and the docs", vec![]));
        // The person said to: that goes, and the next is not asked about.
        talk.here = Some(1_798_369_500_000.);
        assert!(talk.send(false));
        talk.composer.set("and the tests");
        assert!(talk.send(false));
        assert_eq!(sent(&talk), ["and the docs", "and the tests"]);
        assert!(!talk.wants.iter().any(|want| matches!(want, Want::Carried(_))));
        // It went on elsewhere once more: that is another question.
        hears(&mut talk, &[state(&WENT.replace("1798369500000", "1798369900000")).replace(r#""n":1"#, r#""n":3"#)]);
        talk.composer.set("and this");
        assert!(!talk.send(false));
        // Nothing is asked of a chat that did not go anywhere.
        let mut talk = chat("");
        talk.composer.set("Mend it");
        assert!(talk.send(false));
    }
}
