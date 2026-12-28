//! That a chat goes on elsewhere, all of it (0.52): over its field stands
//! where to, with a way there, for as long as nothing more was done here, and
//! what is sent here after all is asked about once, for the one there does not
//! hear of it. While it is on its way to another computer the same line says
//! how far it is, and has it stay. The window asks (`window/carried.rs`,
//! `window/crossing.rs`); the chat's program makes the copy
//! (`chat/host/carrying.rs`) or has it leave (`chat/host/crossing.rs`).

use super::model::Conversation;
use super::takeback::{Answered, can};
use super::view::{Talk, Want};
use crate::app::{connection::Connection, sidebar::Bar};
use crate::chat::js::J;

/// The ways that `can` names of going on elsewhere: under another account, and
/// on another computer.
pub const ACCOUNT: &str = "account";
pub const COMPUTER: &str = "computer";

/// What the one it left asks of the window, with its Terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// To where it goes on.
    Open(u32),
    /// Its person is about to send something here all the same: after the turn
    /// that runs, or now.
    Send { terminal: u32, after: bool },
    /// It did not get to the computer called so, and nobody carries it any
    /// more: its person is asked as at first.
    Again { terminal: u32, to: String },
    /// Its agent asks for it to go on on the computer called so, and the person
    /// would look at that.
    Choose { terminal: u32, to: String },
}

/// What the line over the field offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    /// To where it goes on.
    Open,
    /// It stays here after all.
    Stay,
    /// Once more, where it did not get there.
    Again,
    /// Its agent asks for another computer: the question about that, or no.
    Choose,
    NotNow,
}

impl Does {
    pub fn says(self) -> &'static str {
        match self {
            Does::Open => "Open",
            Does::Stay => "Keep It Here",
            Does::Again => "Try Again",
            Does::Choose => "Continue…",
            Does::NotNow => "Not Now",
        }
    }

    /// What tests call it.
    pub fn named(self) -> &'static str {
        match self {
            Does::Open => "carried",
            Does::Stay => "stays",
            Does::Again => "again",
            Does::Choose => "choose",
            Does::NotNow => "not-now",
        }
    }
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

/// Where the chat of the Terminal `left` goes on: who keeps the conversation
/// there, its id, whether it is one of Moonship's own, and the computer by its
/// name, where it is another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    pub left: u32,
    pub agent: String,
    pub session: String,
    pub own: bool,
    pub computer: Option<String>,
}

/// Where it goes on, as its program tells it.
fn went(conv: &Conversation) -> Option<&J> {
    conv.state.get("carried").filter(|told| told.str("session").is_some_and(|session| !session.is_empty()))
}

fn of_computer(told: &J) -> bool {
    told.str("of") == Some(COMPUTER)
}

/// "goes on as Work", or "continues on studio" where that is another computer.
fn whereto(told: &J) -> String {
    let to = told.str("to").unwrap_or_default();
    if of_computer(told) { format!("continues on {to}") } else { format!("goes on as {to}") }
}

fn sentence(mut words: String) -> String {
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    words
}

/// Whether it is only asked for by its agent.
fn asked_for(told: &J) -> bool {
    told.str("at") == Some("asked")
}

/// How far one with `agent` is on its way to another computer, and what can be
/// done.
fn on_its_way(told: &J, agent: &str) -> (String, Vec<Does>) {
    let to = told.str("to").unwrap_or_default();
    if asked_for(told) {
        let why = told.str("why").map(|why| why.trim_end_matches('.')).filter(|why| !why.is_empty()).map(|why| format!(": {why}")).unwrap_or_default();
        return (format!("{agent} asks to continue on {to}{why}."), vec![Does::NotNow, Does::Choose]);
    }
    if let Some(why) = told.str("failed") {
        return (format!("It could not continue on {to}. {why}"), vec![Does::Stay, Does::Again]);
    }
    let how = match told.str("at") {
        Some("waits") => return (format!("Continues on {to} when this turn ends. A message keeps it here."), vec![Does::Stay]),
        Some("packs") => "packing…".to_owned(),
        Some("sends") => format!("{}%", (told.num("part").unwrap_or_default().clamp(0., 1.) * 100.).floor()),
        // All of it is there: it cannot be taken back now.
        _ => return (format!("Opens on {to} in a moment…"), vec![]),
    };
    (format!("On its way to {to}: {how}"), vec![Does::Stay])
}

impl Talk {
    /// Whether it goes on elsewhere, and nothing was done here since, or is on
    /// its way there.
    pub(super) fn goes_on_elsewhere(&self) -> bool {
        went(&self.conv).is_some() || self.leaving.is_some() || self.conv.state.get("carry").is_some_and(|told| told.str("to").is_some() && told.str("failed").is_none() && !asked_for(told))
    }

    /// The line over the field that says so or how far it is, and its buttons.
    pub(super) fn carried_line(&self) -> Option<(String, Vec<Does>)> {
        if let Some(told) = self.conv.state.get("carry").filter(|told| told.str("to").is_some()) {
            return Some(if of_computer(told) { on_its_way(told, self.conv.agent_name()) } else { (sentence(format!("{} in a moment…", whereto(told))), vec![]) });
        }
        // Its program did not say yet that it leaves, as its person asked.
        if let Some(to) = &self.leaving {
            return Some((format!("On its way to {to}…"), vec![]));
        }
        let told = went(&self.conv)?;
        let said = told.str("said").filter(|said| !said.is_empty()).map(|said| format!(" {said}")).unwrap_or_default();
        Some((sentence(format!("{}.{said}", whereto(told))), vec![Does::Open]))
    }

    /// A press of one of them.
    pub(super) fn carried_press(&mut self, does: Does) {
        let terminal = self.terminal;
        match does {
            Does::Open => self.wants.push(Want::Carried(Ask::Open(terminal))),
            Does::Stay | Does::NotNow => drop(self.ask(J::obj().with("do", "carry").with("stay", true))),
            Does::Again => {
                let Some(told) = self.conv.state.get("carry") else { return };
                // Whoever carries it waits for that, or is gone.
                if told.flag("again") {
                    self.ask(J::obj().with("do", "carry").with("again", true));
                } else if let Some(to) = told.str("to").map(str::to_owned) {
                    self.wants.push(Want::Carried(Ask::Again { terminal, to }));
                }
            }
            Does::Choose => {
                let to = self.conv.state.get("carry").and_then(|told| told.str("to")).unwrap_or_default().to_owned();
                self.wants.push(Want::Carried(Ask::Choose { terminal, to }));
            }
        }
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

/// The answer to what asked for a copy: where that is, or why there is none. Of
/// one on its way to another computer its state says what came of it.
pub(super) fn answered(talk: &mut Talk, request: &J, answer: &J) -> bool {
    if request.flag("stay") || request.flag("again") {
        if let Some(why) = answer.str("error") {
            talk.composer.warning = Some(why.to_owned());
        }
        return true;
    }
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
    /// on elsewhere, by the `way` that `can` names; none where it cannot. One
    /// that works can, once it is quiet.
    pub fn before_carry(&self, route: &Connection, terminal: u32, way: &str) -> Option<Stands> {
        let talk = self.talk_of(route, terminal).filter(|talk| can(&talk.conv, way))?;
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

    /// The chat of `terminal` was told to leave for the computer called `to`:
    /// its program has yet to say that it is on its way.
    pub fn leaves(&mut self, route: &Connection, terminal: u32, to: String) {
        let Some(talk) = self.talk_to(route, terminal) else { return };
        (talk.leaving, talk.composer.warning) = (Some(to), None);
    }

    /// It is, or is not and `why`.
    pub fn left(&mut self, route: &Connection, terminal: u32, why: Option<String>) {
        let Some(talk) = self.talk_to(route, terminal) else { return };
        talk.leaving = None;
        if why.is_some() {
            talk.composer.warning = why;
        }
    }

    /// When all of the chat of `terminal` went on elsewhere last.
    pub fn went_at(&self, route: &Connection, terminal: u32) -> Option<f64> {
        went(&self.talk_of(route, terminal)?.conv)?.num("at")
    }

    /// Whether the chat of `terminal` is on its way to another computer.
    pub fn on_its_way(&self, route: &Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| talk.leaving.is_some() || talk.conv.state.get("carry").is_some_and(|told| of_computer(told) && !asked_for(told)))
    }

    /// Whether nothing is written in the field of the chat of `terminal`.
    pub fn field_empty(&self, route: &Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_none_or(|talk| talk.composer.empty())
    }

    /// The copy `session` of the conversation in `terminal`, on the computer of
    /// that name, shows as that one does: as a chat, or in its Terminal.
    pub fn shows_as(&mut self, route: &Connection, bar: &Bar, terminal: u32, (computer, session): (&str, &str)) {
        if bar.chat_of(terminal).is_none() && !session.is_empty() && self.forms.chat(route, bar, terminal) {
            self.forms.goes_on(computer, session);
        }
    }

    /// Where the chat of `terminal` goes on, for a press of Open.
    pub fn carried_to(&self, route: &Connection, terminal: u32) -> Option<There> {
        let talk = self.talk_of(route, terminal)?;
        let told = went(&talk.conv)?;
        let computer = told.str("to").filter(|_| of_computer(told)).map(str::to_owned);
        Some(There { left: terminal, agent: talk.conv.hello.str("agent").unwrap_or_default().to_owned(), session: told.str("session")?.to_owned(), own: !talk.followed, computer })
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
        assert_eq!(chat(r#","carry":{"to":"Work","of":"account","at":"packs"}"#).carried_line(), Some(("Goes on as Work in a moment…".into(), vec![])));
        let mut talk = chat(WENT);
        assert_eq!(talk.carried_line(), Some(("Goes on as Work.".into(), vec![Does::Open])));
        talk.dock_press(Press::Carried(Does::Open));
        assert!(matches!(talk.wants.pop(), Some(Want::Carried(Ask::Open(1)))));
        // Once something was done here after all, nothing is said of it.
        hears(&mut talk, &[state("").replace(r#""n":1"#, r#""n":2"#)]);
        assert_eq!(talk.carried_line(), None);
    }

    /// On its way to another computer the line says how far it is, and has it
    /// stay for as long as that can be.
    #[test]
    fn on_its_way_to_another_computer_it_says_how_far_it_is_and_can_be_kept_here() {
        let says = |more: &str| chat(&format!(r#","carry":{{"to":"workbench","of":"computer","way":"k",{more}}}"#)).carried_line().unwrap();
        assert_eq!(says(r#""at":"waits""#), ("Continues on workbench when this turn ends. A message keeps it here.".into(), vec![Does::Stay]));
        assert_eq!(says(r#""at":"packs""#), ("On its way to workbench: packing…".into(), vec![Does::Stay]));
        assert_eq!(says(r#""at":"sends","part":0.4"#), ("On its way to workbench: 40%".into(), vec![Does::Stay]));
        assert_eq!(says(r#""at":"opens""#), ("Opens on workbench in a moment…".into(), vec![]));
        assert_eq!(says(r#""at":"sends","failed":"The way to workbench was lost.""#), ("It could not continue on workbench. The way to workbench was lost.".into(), vec![Does::Stay, Does::Again]));
        // There it says which is another one there, and nothing more is done
        // about a plan's stop here.
        let there = WENT.replace("account", "computer").replace("Work", "workbench");
        let talk = chat(&there.replace(r#""at""#, r#""said":"main has other work on that computer, so it continues on main-2.","at""#));
        assert_eq!(talk.carried_line().unwrap(), ("Continues on workbench. main has other work on that computer, so it continues on main-2.".into(), vec![Does::Open]));
        assert!(talk.goes_on_elsewhere() && !chat("").goes_on_elsewhere());
    }

    /// An agent that needs another computer asks for it, and its person looks at
    /// that or says no: nothing is on its way by that.
    #[test]
    fn what_its_agent_asks_for_stands_over_the_field_until_its_person_answers() {
        let mut talk = chat(r#","carry":{"to":"workbench","of":"computer","at":"asked","why":"this needs a Mac."}"#);
        assert_eq!(talk.carried_line(), Some(("The agent asks to continue on workbench: this needs a Mac.".into(), vec![Does::NotNow, Does::Choose])));
        assert!(!talk.goes_on_elsewhere());
        talk.dock_press(Press::Carried(Does::Choose));
        assert!(matches!(talk.wants.pop(), Some(Want::Carried(Ask::Choose { terminal: 1, to })) if to == "workbench"));
        assert_eq!(asked_of(&talk, "stay"), 0);
        talk.dock_press(Press::Carried(Does::NotNow));
        assert_eq!(asked_of(&talk, "stay"), 1);
        assert_eq!(chat(r#","carry":{"to":"workbench","of":"computer","at":"asked","why":""}"#).carried_line().unwrap().0, "The agent asks to continue on workbench.");
    }

    fn asked_of(talk: &Talk, what: &str) -> usize {
        talk.asked.iter().filter(|(_, request)| request.str("do") == Some("carry") && request.flag(what)).count()
    }

    /// Whoever carries it tries again where they still wait for that; else the
    /// person is asked as at first, about the same computer.
    #[test]
    fn keeping_it_here_and_trying_again_go_to_whoever_carries_it() {
        let failed = |more: &str| format!(r#","carry":{{"to":"workbench","of":"computer","way":"k","at":"sends","failed":"Lost."{more}}}"#);
        let mut talk = chat(&failed(r#","again":true"#));
        talk.dock_press(Press::Carried(Does::Again));
        talk.dock_press(Press::Carried(Does::Stay));
        assert_eq!((asked_of(&talk, "again"), asked_of(&talk, "stay"), talk.wants.len()), (1, 1, 0));
        // It cannot be kept any more, and why is said. A yes says nothing.
        let (key, request) = talk.asked.last().cloned().unwrap();
        hears(&mut talk, &[format!(r#"{{"re":"{key}","error":"It continues on workbench now: a moment."}}"#)]);
        assert_eq!((request.flag("stay"), talk.composer.warning.take().as_deref()), (true, Some("It continues on workbench now: a moment.")));
        let (key, _) = talk.asked.last().cloned().unwrap();
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true}}"#)]);
        assert_eq!(talk.composer.warning, None);
        let mut talk = chat(&failed(""));
        talk.dock_press(Press::Carried(Does::Again));
        assert!(matches!(talk.wants.pop(), Some(Want::Carried(Ask::Again { terminal: 1, to })) if to == "workbench"));
        assert_eq!(asked_of(&talk, "again"), 0);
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
