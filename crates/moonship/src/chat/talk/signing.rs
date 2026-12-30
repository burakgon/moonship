//! An agent for which nobody is signed in signs in from its chat (0.57): a
//! press on Sign In runs its own sign-in on its computer (`chat/signs.rs`),
//! the page and the code stand on a card like all else that is asked, and
//! what came to nothing goes by itself once that is done. Whoever looks from
//! a phone or another computer needs no Terminal for it.
//!
//! What is typed on the card goes to the agent's program and is kept nowhere.
//! Where another account than before came out of it, nothing goes before the
//! person says so (ADR 0070): who that is stands in the state alone.

use super::{Driver, Duration, Instant, J, Talk, Who, js, secret};
use crate::agents::Agent;
use crate::chat::failed::{self, GO, Kind, SIGN_IN, SIGN_IN_HERE};
use crate::chat::form::LINK;
use crate::chat::signs::{Asked, STANDS, Signs, Told};

const LOOKS: Duration = Duration::from_millis(200);
/// The one field of the card, and the longest that is taken for a code.
const CODE: &str = "CODE";
const LONGEST: usize = 4096;

const STARTS: &str = "Starting the sign-in…";
const WAITS: &str = "Waiting for you to sign in.";
const CHECKS: &str = "Checking the sign-in…";
const OTHER: &str = "Another account than before is signed in now.";
const OVER: &str = "It went on already.";

#[derive(Debug, Default)]
pub(super) struct Signing {
    going: Option<Going>,
    /// What it went on with last did not come of a sign-in here, or is not
    /// the account it had: the next press signs in, whoever is.
    anew: bool,
    /// Another account than before came out of the last.
    other: Option<Other>,
    /// What a test has in the place of an agent's own sign-in.
    #[cfg(test)]
    tried: Option<Signs>,
}

/// The failure that waits for the person's word, the account it had, and the
/// one it would go on with.
#[derive(Debug)]
struct Other {
    note: String,
    was: String,
    now: String,
}

#[derive(Debug)]
struct Going {
    signs: Signs,
    agent: Agent,
    /// Who pressed, and whether they sit at this computer.
    who: Who,
    here: bool,
    /// The account it had, where one of before left another.
    was: Option<String>,
    /// Where to sign in, and what to type there.
    page: Option<(String, Option<String>)>,
    card: Option<String>,
    /// A code went to the agent's program, and it has not said a word of it.
    checks: bool,
    /// Why it took none.
    why: Option<String>,
    until: f64,
}

impl Going {
    /// What the person does now, as a card. Clients of before know each of
    /// these, and say no more than its words.
    fn card(&self, id: &str, url: &str, code: Option<&str>) -> J {
        let choice = |id: &str, name: &str, how: &str| J::obj().with("id", id).with("name", name).with(how, true);
        let cancel = || choice("decline", "Cancel", "no");
        let title = format!("Sign in to {}", self.agent.title());
        let ask = J::obj().with("id", id).with("kind", "ask").with("state", "open").with("signs", self.agent.name()).with("until", self.until);
        if self.agent == Agent::Claude {
            let why = match (&self.why, self.here) {
                (Some(why), _) => why.as_str(),
                (None, false) => "Sign in on the page, then paste the code it shows here.",
                (None, true) => "Sign in on the page that opened in the browser: the chat goes on by itself. Paste a code here only where the page shows one.",
            };
            let field = J::obj().with("id", CODE).with("name", "Code").with("needed", true);
            return ask.with("of", "secret").with("title", title).with("why", why).with("what", secret::OLDER).with("url", url).with("fields", J::Arr(vec![field]));
        }
        match code {
            Some(code) => ask
                .with("of", LINK)
                .with("title", format!("{title} with the code {code}: open the page and type it there. The chat goes on by itself."))
                .with("types", code)
                .with("server", self.agent.title())
                .with("url", url)
                .with("what", url)
                .with("choices", J::Arr(vec![choice("done", "Done", "main"), cancel()])),
            // It leads back to this computer: opened on another it would
            // come to nothing.
            None => ask.with("of", "allow").with("title", title).with("why", "Sign in on the page that opened in the browser of the computer this chat runs on. The chat goes on by itself.").with("choices", J::Arr(vec![cancel()])),
        }
    }
}

impl Talk {
    /// Whether a sign-in is under way: its program goes with this one.
    pub fn signs_in(&self) -> bool {
        self.signing.going.is_some()
    }

    pub(super) fn signing_wake(&self) -> Option<Instant> {
        self.signs_in().then(|| Instant::now() + LOOKS)
    }

    /// The last failure that a sign-in here still helps with.
    fn signed_out(&self) -> Option<J> {
        let signs = |note: &J| note.get("failure").and_then(|failure| failure.str("kind")) == Some(Kind::SignIn.word()) && note.arr("actions").iter().any(|action| action.str("id") == Some(SIGN_IN_HERE));
        let at = |note: &J| note.num("at").unwrap_or_default();
        self.helps.iter().filter_map(|id| self.item(id)).filter(signs).max_by(|a, b| at(a).total_cmp(&at(b)))
    }

    /// A press on Sign In: it begins, or its card is shown again. `here` says
    /// that the person sits at this computer, whose browser then does it.
    pub(super) fn sign_in_here(&mut self, who: &Who, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        let name = self.head.str("agent").unwrap_or_default().to_owned();
        let agent = crate::chat::agent_of(&name).filter(|agent| matches!(agent, Agent::Claude | Agent::Codex)).ok_or_else(|| failed::pressed(SIGN_IN, &name).unwrap_or_default())?;
        let note = self.signed_out().and_then(|note| note.str("id").map(str::to_owned));
        if note.is_none() && !self.told.flag("signin") {
            return Err(OVER.into());
        }
        let here = request.flag("here");
        if let Some(going) = self.signing.going.as_mut().filter(|going| going.here == here) {
            going.who = who.clone();
            self.shows_sign_in();
            return Ok(J::obj());
        }
        let profile = self.signs_in_as(agent, driver)?;
        // Begun the other way, that is what is left of it.
        let was = self.signing.going.as_mut().and_then(|going| going.was.take());
        self.sign_in_over();
        let was = self.signing.other.take().filter(|other| Some(&other.note) == note.as_ref()).map(|other| other.was).or(was);
        let asked = Asked { agent, profile, here, looks: !std::mem::take(&mut self.signing.anew), chat: self.chat.clone() };
        let signs = self.own_sign_in(asked)?;
        let until = js::now_ms() + STANDS.as_secs_f64() * 1000.0;
        self.signing.going = Some(Going { signs, agent, who: who.clone(), here, was, page: None, card: None, checks: false, why: None, until });
        Ok(J::obj())
    }

    fn own_sign_in(&mut self, asked: Asked) -> Result<Signs, String> {
        #[cfg(test)]
        if let Some(tried) = self.signing.tried.take() {
            return Ok(tried);
        }
        Signs::begin(asked)
    }

    /// The profile whose login its agent works with: this program's own, or
    /// that of the program it follows in a Terminal, where it is known by
    /// what that was started through, else by where it keeps its own.
    fn signs_in_as(&self, agent: Agent, driver: &dyn Driver) -> Result<String, String> {
        let of = |id: &String| crate::profiles::named(id).is_some_and(|(of, _)| of == agent);
        let through = if driver.follows() { driver.profile() } else { Some(crate::profiles::told(agent).profile) };
        if let Some(id) = through.filter(of) {
            return Ok(id);
        }
        match driver.home().filter(|home| driver.follows() && agent.home().as_ref() != Some(home)) {
            None => Ok(agent.name().to_owned()),
            // One that somebody named in a Terminal, and that Moonship does
            // not know: signed in there, too.
            Some(home) => crate::profiles::homes().into_iter().find(|(_, of, kept)| *of == agent && *kept == home).map(|(id, ..)| id).ok_or_else(|| failed::pressed(SIGN_IN, agent.chat_name()).unwrap_or_default()),
        }
    }

    /// Puts the card of what is to be done now, unless it stands there or a
    /// code is being looked at.
    fn shows_sign_in(&mut self) {
        let id = self.new_id();
        let stands = |id: &String| self.item(id).is_some_and(|card| card.str("state") == Some("open"));
        let Some(going) = self.signing.going.as_ref().filter(|going| !going.checks && !going.card.as_ref().is_some_and(stands)) else { return };
        let Some((url, code)) = &going.page else { return };
        let card = going.card(&id, url, code.as_deref());
        self.put(card);
        if let Some(going) = self.signing.going.as_mut() {
            going.card = Some(id);
        }
    }

    /// The person's answer to its card: the code, that they are through with
    /// it, or that they do not want it. Words that a client of before sends
    /// with that are a message.
    pub(super) fn answer_sign_in(&mut self, who: &Who, ask: &J, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        let id = ask.str("id").unwrap_or_default().to_owned();
        let going = self.signing.going.as_mut().filter(|going| going.card.as_ref() == Some(&id)).ok_or("It was withdrawn.")?;
        match request.str("choice") {
            Some("decline") => {
                self.sign_in_over();
                if let Some(words) = request.str("words").filter(|words| !words.trim().is_empty()) {
                    self.request(who, &J::obj().with("key", crate::chat::journal_id()).with("do", "send").with("text", words), driver);
                }
                return Ok(J::obj());
            }
            // It says itself once they are.
            Some("done") if going.agent != Agent::Claude => {}
            _ => {
                // It has no blank, and a copy may bring some along.
                let code: String = request.get("secret").and_then(|given| given.str(CODE)).unwrap_or_default().split_whitespace().collect();
                if code.is_empty() || code.len() > LONGEST || code.chars().any(char::is_control) {
                    return Err("Paste the code from the page, or cancel.".into());
                }
                going.signs.give(&code);
                (going.checks, going.why) = (true, None);
            }
        }
        going.card = None;
        self.remove(&[id]);
        Ok(J::obj())
    }

    /// Takes in what the sign-in tells, by the clock.
    pub fn sign_in_due(&mut self, driver: &mut dyn Driver) {
        while let Some(told) = self.signing.going.as_ref().and_then(|going| going.signs.hear()) {
            match (told, self.signing.going.as_mut()) {
                (Told::Page { url, code }, Some(going)) => {
                    going.page = Some((url, code));
                    self.shows_sign_in();
                }
                (Told::Again(why), Some(going)) => {
                    (going.checks, going.why) = (false, Some(why));
                    self.shows_sign_in();
                }
                (Told::Through { was, now, already }, _) => self.signed(was, &now, already, driver),
                (Told::Failed(why), _) => self.not_signed(&why),
                _ => {}
            }
        }
    }

    /// It is not wanted any more, or another conversation is in its place.
    pub(super) fn sign_in_over(&mut self) {
        if let Some(card) = self.signing.going.take().and_then(|going| going.card) {
            self.remove(&[card]);
        }
    }

    /// Somebody is signed in: what came to nothing goes, with whoever pressed
    /// as who sent it.
    fn signed(&mut self, was: String, now: &str, already: bool, driver: &mut dyn Driver) {
        let Some(Going { agent, who, card, was: before, .. }) = self.signing.going.take() else { return };
        if let Some(card) = card {
            self.remove(&[card]);
        }
        self.told.remove("signin");
        let was = before.unwrap_or(was);
        let other = !was.is_empty() && !now.is_empty() && was != now;
        self.signing.anew = already || other;
        // The program that runs began with nobody signed in: another begins
        // with the message, unless something it left at work would go with it.
        let behind = self.told.num("background").is_some_and(|n| n > 0.0) || self.goes_on_after();
        if agent == Agent::Claude && !driver.follows() && self.running.is_none() && !behind {
            driver.rest();
        }
        let Some(note) = self.signed_out() else { return };
        let id = note.str("id").unwrap_or_default().to_owned();
        if other {
            let action = |id: &str, name: &str| J::obj().with("id", id).with("name", name);
            let actions = vec![action(GO, "Continue"), action(SIGN_IN_HERE, "Sign In Again")];
            self.put(note.with("more", OTHER).with("action", actions[0].clone()).with("actions", J::Arr(actions)));
            self.signing.other = Some(Other { note: id, was, now: now.to_owned() });
            return;
        }
        let goes = J::obj().with("key", crate::chat::journal_id()).with("do", "act").with("id", id).with("action", GO);
        let answer = J::parse(&self.request(&who, &goes, driver)).unwrap_or_default();
        if let (Some(why), Some(note)) = (answer.str("error"), self.signed_out()) {
            self.put(note.with("more", format!("You are signed in, but it did not go on: {why}")));
        }
    }

    /// Nobody is, for `why`; for nothing where the person took it back. It is
    /// not tried again by itself.
    fn not_signed(&mut self, why: &str) {
        let agent = self.signing.going.as_ref().map(|going| going.agent);
        self.sign_in_over();
        let Some(agent) = agent.filter(|_| !why.is_empty()) else { return };
        let id = self.new_id();
        let note = self.signed_out().unwrap_or_else(|| failed::signed_out(agent).on(J::obj().with("id", id)));
        self.put(note.with("more", why));
    }

    /// Whether nobody is signed in and that can be done here; and where it is:
    /// `id`, the failure that has the button for it, what it `says` while it
    /// goes, and a page that only a browser at this very computer opens to
    /// any end.
    pub(super) fn tell_signing(&self, state: &mut J) {
        let Signing { going, other, .. } = &self.signing;
        let offers = self.told.flag("signin") && self.head.str("agent").and_then(crate::chat::agent_of).is_some_and(|agent| matches!(agent, Agent::Claude | Agent::Codex));
        if going.is_none() && other.is_none() && !offers {
            return;
        }
        let note = self.signed_out().and_then(|note| note.str("id").map(str::to_owned));
        let says = match (going, other) {
            (Some(going), _) if going.checks => Some(CHECKS.to_owned()),
            (Some(going), _) => Some(if going.page.is_some() { WAITS } else { STARTS }.to_owned()),
            (None, Some(other)) if note.as_ref() == Some(&other.note) => Some(format!("{} is signed in now. Before, it was {}.", other.now, other.was)),
            _ if offers => None,
            _ => return,
        };
        let mut signs = J::obj();
        if let Some(says) = says {
            signs.set("says", says);
        }
        if let Some(note) = note {
            signs.set("id", note);
        }
        if let Some((url, None)) = going.as_ref().filter(|going| going.agent == Agent::Codex).and_then(|going| going.page.as_ref()) {
            signs.set("url", url.as_str());
        }
        state.set("signs", signs);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;
    use crate::chat::drive::Event;
    use crate::chat::failed::{ACCOUNT, CODEX_SIGNED_OUT, REFUSED};
    use std::sync::mpsc::{Receiver, Sender, TryRecvError};

    const URL: &str = "https://claude.ai/oauth/authorize?code=true&state=made-up";
    const A: &str = "ada@example.com";
    const B: &str = "bea@example.com";

    /// A chat of `agent` whose turn on “Mend it” failed as nobody was signed
    /// in.
    fn signed_out(name: &str, agent: &str) -> (Tried, Taker) {
        let (mut t, mut d) = (talk(name), Taker::default());
        t.head.set("agent", agent);
        d.turns = true;
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), &mut d);
        t.apply(Event::State(J::obj().with("signin", true)), &mut d);
        let of = if agent == "codex" { Agent::Codex } else { Agent::Claude };
        t.apply(Event::Set(failed::signed_out(of).saying("Not logged in").on(J::obj().with("id", "n1"))), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        t.publish_state();
        d.sent.clear();
        (t, d)
    }

    /// Presses Sign In, with a sign-in that this test speaks for.
    fn presses(t: &mut Talk, d: &mut Taker, key: &str) -> (Sender<Told>, Receiver<String>) {
        let (signs, tell, given) = Signs::held();
        t.signing.tried = Some(signs);
        let answer = t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"act","id":"n1","action":"sign-in-here"}}"#)), d);
        assert!(answer.contains(r#""ok":true"#), "{answer}");
        (tell, given)
    }

    fn page(code: Option<&str>) -> Told {
        Told::Page { url: URL.into(), code: code.map(str::to_owned) }
    }

    fn through(was: &str, now: &str) -> Told {
        Told::Through { was: was.into(), now: now.into(), already: false }
    }

    fn says(t: &Talk) -> Option<String> {
        t.state().get("signs").and_then(|signs| signs.str("says")).map(str::to_owned)
    }

    /// The card that is open.
    fn card(t: &Talk) -> Option<J> {
        t.asks().first().and_then(|id| t.item(id))
    }

    fn answers(t: &mut Talk, d: &mut Taker, key: &str, with: &str) -> String {
        let id = card(t).unwrap().str("id").unwrap().to_owned();
        t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"answer","ask":"{id}",{with}}}"#)), d)
    }

    #[test]
    fn claude_code_signs_in_from_its_chat_with_a_code_that_is_kept_nowhere_and_the_message_goes_by_itself() {
        let (mut t, mut d) = signed_out("signs-claude", "claude");
        assert_eq!(t.item("n1").unwrap().arr("actions").iter().filter_map(|action| action.str("id")).collect::<Vec<_>>(), [SIGN_IN_HERE, ACCOUNT]);
        let (tell, given) = presses(&mut t, &mut d, "k2");
        assert_eq!((says(&t).as_deref(), t.state().get("signs").unwrap().str("id")), (Some(STARTS), Some("n1")));
        tell.send(page(None)).unwrap();
        t.sign_in_due(&mut d);
        let first = card(&t).unwrap();
        assert_eq!((says(&t).as_deref(), first.str("of"), first.str("signs"), first.str("title"), first.str("url")), (Some(WAITS), Some("secret"), Some("claude"), Some("Sign in to Claude Code"), Some(URL)));
        assert_eq!(first.arr("fields")[0].text(), r#"{"id":"CODE","name":"Code","needed":true}"#);
        // Pressed once more, on another client, it is the same.
        t.request(&person(), &request(r#"{"key":"k3","do":"act","id":"n1","action":"sign-in-here"}"#), &mut d);
        assert_eq!(t.asks().len(), 1);
        assert!(answers(&mut t, &mut d, "k4", r#""secret":{"CODE":"  "}"#).contains("Paste the code from the page, or cancel."));
        assert!(answers(&mut t, &mut d, "k5", r#""secret":{"CODE":" abc-half\n"}"#).contains(r#""ok":true"#));
        assert_eq!((given.try_recv().as_deref(), says(&t).as_deref(), card(&t)), (Ok("abc-half"), Some(CHECKS), None));
        tell.send(Told::Again("Copy all of it, including the # in the middle.".into())).unwrap();
        t.sign_in_due(&mut d);
        assert_eq!(card(&t).unwrap().str("why"), Some("Copy all of it, including the # in the middle."));
        answers(&mut t, &mut d, "k6", r#""secret":{"CODE":"abc-whole#one"}"#);
        assert_eq!(given.try_recv().as_deref(), Ok("abc-whole#one"));
        assert!(d.sent.is_empty());
        tell.send(through(A, A)).unwrap();
        t.sign_in_due(&mut d);
        t.publish_state();
        // It stands there once, sent again, and nothing of the sign-in.
        assert_eq!((d.sent.as_slice(), d.rested, t.state().get("signin"), says(&t), card(&t), t.item("n1")), (&["Mend it".to_owned()][..], 1, None, None, None, None));
        assert_eq!(t.recent(9).iter().filter(|item| item.str("kind") == Some("user")).count(), 1);
        let kept = std::fs::read_to_string(t.1.join("c.jsonl")).unwrap();
        assert!(!kept.contains("abc-") && !kept.contains(A), "{kept}");
    }

    #[test]
    fn another_account_than_before_goes_on_with_a_word_alone_and_the_first_one_again_by_itself() {
        let (mut t, mut d) = signed_out("signs-other", "claude");
        let (tell, _given) = presses(&mut t, &mut d, "k2");
        tell.send(through(A, B)).unwrap();
        t.sign_in_due(&mut d);
        t.publish_state();
        let note = t.item("n1").unwrap();
        assert!(d.sent.is_empty() && note.str("more") == Some(OTHER));
        assert_eq!(note.arr("actions").iter().filter_map(|action| action.str("name")).collect::<Vec<_>>(), ["Continue", "Sign In Again"]);
        assert_eq!(says(&t).as_deref(), Some("bea@example.com is signed in now. Before, it was ada@example.com."));
        assert!(!std::fs::read_to_string(t.1.join("c.jsonl")).unwrap().contains(B));
        // Signed in again, now with the one it had: its own reading named the
        // other last.
        let (tell, _given) = presses(&mut t, &mut d, "k3");
        assert_eq!(says(&t).as_deref(), Some(STARTS));
        tell.send(through(B, A)).unwrap();
        t.sign_in_due(&mut d);
        assert_eq!(d.sent, ["Mend it"]);

        let (mut t, mut d) = signed_out("signs-other-goes", "claude");
        let (tell, _given) = presses(&mut t, &mut d, "k2");
        tell.send(through(A, B)).unwrap();
        t.sign_in_due(&mut d);
        assert!(t.request(&person(), &request(r#"{"key":"k3","do":"act","id":"n1","action":"carry-on"}"#), &mut d).contains(r#""ok":true"#));
        assert!(d.sent == ["Mend it"] && says(&t).is_none());
    }

    #[test]
    fn a_sign_in_that_fails_says_why_and_one_that_is_cancelled_says_nothing_and_a_program_begins_none() {
        let (mut t, mut d) = signed_out("signs-fails", "claude");
        let (tell, given) = presses(&mut t, &mut d, "k2");
        tell.send(page(None)).unwrap();
        t.sign_in_due(&mut d);
        assert!(answers(&mut t, &mut d, "k3", r#""choice":"decline""#).contains(r#""ok":true"#));
        assert_eq!((given.try_recv(), says(&t), card(&t), t.item("n1").unwrap().str("more")), (Err(TryRecvError::Disconnected), None, None, Some("Not logged in")));
        assert!(d.sent.is_empty());
        let (tell, _given) = presses(&mut t, &mut d, "k4");
        tell.send(Told::Failed("That code wasn't accepted.".into())).unwrap();
        t.sign_in_due(&mut d);
        assert_eq!((says(&t), t.item("n1").unwrap().str("more"), d.sent.len()), (None, Some("That code wasn't accepted."), 0));
        assert_eq!(t.item("n1").unwrap().arr("actions").len(), 2);
        let program = Who { inside: true, by: "Terminal 4".into() };
        let press = |key: &str| request(&format!(r#"{{"key":"{key}","do":"act","id":"n1","action":"sign-in-here"}}"#));
        assert!(t.request(&program, &press("k5"), &mut d).contains(r#""error""#) && !t.signs_in());
        // Somebody said something else since, and that went.
        t.request(&person(), &request(r#"{"key":"k6","do":"send","text":"And the tests"}"#), &mut d);
        t.apply(Event::Ended("done"), &mut d);
        assert!(t.state().get("signin").is_none() && t.request(&person(), &press("k7"), &mut d).contains(OVER));
    }

    /// Codex takes no message while nobody is signed in: each came to nothing
    /// before a turn began, and goes in its own place.
    #[test]
    fn what_codex_refused_goes_once_it_is_signed_in_with_the_code_on_the_card() {
        let (mut t, mut d) = (talk("signs-codex"), Taker::default());
        t.head.set("agent", "codex");
        t.apply(Event::State(J::obj().with("signin", true)), &mut d);
        for (n, text) in ["Mend it", "And the tests"].into_iter().enumerate() {
            let answer = t.request(&person(), &request(&format!(r#"{{"key":"k{n}","do":"send","text":"{text}"}}"#)), &mut d);
            let id = J::parse(&answer).unwrap().str("id").unwrap().to_owned();
            // The first by a program of before, which said why there.
            let refused = t.item(&id).unwrap().with("state", "failed");
            t.apply(Event::Set(if n == 0 { refused.with("why", CODEX_SIGNED_OUT) } else { refused.with(REFUSED, "signin") }), &mut d);
        }
        t.apply(Event::Set(failed::signed_out(Agent::Codex).on(J::obj().with("id", "n1"))), &mut d);
        t.publish_state();
        d.sent.clear();
        let (tell, _given) = presses(&mut t, &mut d, "p1");
        tell.send(page(Some("LAB1-23456"))).unwrap();
        t.sign_in_due(&mut d);
        let link = card(&t).unwrap();
        assert_eq!((link.str("of"), link.str("types"), link.str("url")), (Some("link"), Some("LAB1-23456"), Some(URL)));
        assert!(link.str("title").unwrap().starts_with("Sign in to Codex with the code LAB1-23456: "));
        // It holds up nothing: the field is that of a chat at rest.
        assert_eq!((t.state().str("phase"), t.state().arr("asks").len()), (Some("quiet"), 1));
        // Put away it goes on, and another press shows it again.
        answers(&mut t, &mut d, "p2", r#""choice":"done""#);
        assert_eq!((card(&t), says(&t).as_deref()), (None, Some(WAITS)));
        t.request(&person(), &request(r#"{"key":"p3","do":"act","id":"n1","action":"sign-in-here"}"#), &mut d);
        assert_eq!(card(&t).unwrap().str("types"), Some("LAB1-23456"));
        tell.send(through("", A)).unwrap();
        t.sign_in_due(&mut d);
        assert_eq!((d.sent.as_slice(), d.rested), (&["Mend it".to_owned(), "And the tests".to_owned()][..], 0));
        let said: Vec<_> = t.recent(20).iter().filter(|item| item.str("kind") == Some("user")).filter_map(|item| item.str("text").map(str::to_owned)).collect();
        assert_eq!(said, ["Mend it", "And the tests"]);
    }

    /// A client of before takes what is written under the card for words that
    /// go with its no: they are a message.
    #[test]
    fn what_a_client_of_before_sends_with_the_cards_no_is_a_message() {
        let (mut t, mut d) = signed_out("signs-words", "codex");
        let (tell, _given) = presses(&mut t, &mut d, "k2");
        tell.send(page(Some("LAB1-23456"))).unwrap();
        t.sign_in_due(&mut d);
        assert!(answers(&mut t, &mut d, "k3", r#""choice":"decline","words":"Never mind, tell me first""#).contains(r#""ok":true"#));
        assert_eq!((d.sent.as_slice(), t.signs_in()), (&["Never mind, tell me first".to_owned()][..], false));
    }

    /// The page leads back to the chat's own computer: only a window there
    /// opens it. Nothing waits here, so nothing goes.
    #[test]
    fn who_sits_at_the_chats_computer_signs_in_with_its_browser_also_before_the_first_message() {
        let (mut t, mut d) = (talk("signs-here"), Taker::default());
        t.head.set("agent", "codex");
        t.apply(Event::State(J::obj().with("signin", true)), &mut d);
        let mut begins = |t: &mut Tried, key: &str, here: bool| {
            let (signs, tell, given) = Signs::held();
            t.signing.tried = Some(signs);
            let press = J::obj().with("key", key).with("do", "act").with("action", SIGN_IN_HERE).with("here", here);
            assert!(t.request(&person(), &press, &mut d).contains(r#""ok":true"#));
            (tell, given)
        };
        let (_elsewhere, given) = begins(&mut t, "k1", false);
        // Another way begins it anew.
        let (tell, _given) = begins(&mut t, "k2", true);
        assert_eq!(given.try_recv(), Err(TryRecvError::Disconnected));
        tell.send(page(None)).unwrap();
        t.sign_in_due(&mut Taker::default());
        let shown = card(&t).unwrap();
        assert_eq!((shown.str("of"), shown.get("url"), shown.arr("choices").len()), (Some("allow"), None, 1));
        assert_eq!(t.state().get("signs").unwrap().str("url"), Some(URL));
        let mut d = Taker::default();
        tell.send(Told::Failed("Login server error".into())).unwrap();
        t.sign_in_due(&mut d);
        let note = t.recent(9).into_iter().rfind(|item| item.str("kind") == Some("note")).unwrap();
        assert_eq!((note.str("text"), note.str("more")), (Some(CODEX_SIGNED_OUT), Some("Login server error")));
        t.signing.tried = Some({
            let (signs, tell, _given) = Signs::held();
            tell.send(through("", A)).unwrap();
            signs
        });
        let press = J::obj().with("key", "k3").with("do", "act").with("id", note.str("id").unwrap()).with("action", SIGN_IN_HERE);
        t.request(&person(), &press, &mut d);
        t.sign_in_due(&mut d);
        assert!(d.sent.is_empty() && !t.signs_in() && t.state().get("signin").is_none());
    }
}
