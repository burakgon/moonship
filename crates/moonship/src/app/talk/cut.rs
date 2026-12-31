//! Goes on with conversations that were cut off, each through the program of
//! its chat and whatever is in front: it waits until that has read what was
//! said and offers Continue, presses that once, and sees that it was taken.
//! Where a message waited to go as the agent was cut off, Resume is what the
//! chat offers, and what is pressed.

use super::line::{Heard, Line};
use crate::app::computers::Chat;
use crate::app::connection::Connection;
use crate::app::sidebar::CutOff;
use crate::chat::failed::GO;
use crate::chat::RESTARTED;
use crate::chat::js::J;
use desktop::window::View;
use std::time::{Duration, Instant};

/// Those that went on, and the names of those that did not, each with why.
type Ended = (Vec<Chat>, Vec<(String, String)>);

/// How long a chat may take until it offers to go on: its agent starts first,
/// and one that follows an agent in its Terminal reads what was said there.
pub const LONGEST: Duration = Duration::from_secs(60);
/// How long one that went on may still be told as cut off by its computer.
pub const SETTLES: Duration = Duration::from_secs(15);
/// What stands in the way of one whose messages were held before the restart.
const WAITS: &str = "A message of yours waits there.";
/// Of one beside a Terminal that ended before a message was typed there.
const UNSENT: &str = "Your last message there was not sent.";
/// And of one that offered nothing in all that time.
const NOTHING: &str = "It has nothing to continue.";

/// How far one is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum At {
    /// It has not offered to go on yet.
    Waits,
    /// It was pressed, and has not answered.
    Pressed,
    Went(Instant),
    /// It stays as it is, and why.
    Stays(String),
}

/// What a chat told of how it goes on.
#[derive(Debug)]
struct Known {
    at: At,
    /// The note that offers it.
    offered: Option<String>,
    /// What it says in its place, as why its agent did not start.
    says: Option<String>,
    /// Why messages wait there, if any do.
    held: Option<String>,
}

impl Default for Known {
    fn default() -> Known {
        Known { at: At::Waits, offered: None, says: None, held: None }
    }
}

impl Known {
    /// Takes in what its line heard; what is to be said to it now, by `key`.
    fn hear(&mut self, heard: Heard, key: &str, now: Instant) -> Option<J> {
        let line = match heard {
            // Its answer may have gone with the line of before: it is pressed
            // again by the same key, which does nothing twice.
            Heard::Open => {
                if self.at == At::Pressed {
                    (self.at, self.offered) = (At::Waits, None);
                }
                return None;
            }
            Heard::Lost(why) => {
                self.says = Some(why);
                return None;
            }
            Heard::Line(line) => line,
        };
        if line.str("re") == Some(key) {
            // What is offered no more was pressed on another client meanwhile:
            // it goes on just as well.
            self.at = match line.str("error").filter(|_| self.offered.is_some() || self.held.is_some()) {
                Some(why) => At::Stays(why.to_owned()),
                None => At::Went(now),
            };
            return None;
        }
        self.offered.take_if(|id| line.arr("gone").iter().any(|gone| gone.as_str() == Some(id.as_str())));
        for item in line.arr("set") {
            if item.str("kind") == Some("user") && item.str("state") == Some("failed") {
                self.says = Some(UNSENT.to_owned());
            }
            if item.str("kind") != Some("note") {
                continue;
            }
            let goes = item.get("action").into_iter().chain(item.arr("actions")).any(|action| action.str("id") == Some(GO));
            if goes {
                self.offered = item.str("id").map(str::to_owned);
            } else {
                self.offered.take_if(|id| Some(id.as_str()) == item.str("id"));
                if matches!(item.str("tone"), Some("warn" | "bad")) {
                    self.says = item.str("text").map(str::to_owned);
                }
            }
        }
        if let Some(state) = line.get("state") {
            self.held = state.str("held").map(str::to_owned);
        }
        if self.at != At::Waits {
            return None;
        }
        if let Some(note) = &self.offered {
            self.at = At::Pressed;
            return Some(J::obj().with("key", key).with("do", "act").with("id", note.as_str()).with("action", GO));
        }
        // All was told: what waits there goes as it would have if nothing had
        // ended, and what its person held stays.
        match self.held.as_deref().filter(|_| line.flag("ready"))? {
            RESTARTED => {
                self.at = At::Pressed;
                Some(J::obj().with("key", key).with("do", "go"))
            }
            _ => {
                self.at = At::Stays(WAITS.to_owned());
                None
            }
        }
    }
}

/// One of them, and the line to its chat while that is needed.
struct One {
    of: CutOff,
    key: String,
    line: Option<Line>,
    known: Known,
}

/// Those a press went on with, until each did or stays.
#[derive(Default)]
pub struct Cuts {
    all: Vec<One>,
    began: Option<Instant>,
    /// How many presses there were: each goes by keys of its own.
    presses: usize,
}

impl Cuts {
    pub fn idle(&self) -> bool {
        self.all.is_empty()
    }

    /// Goes on with all of these.
    pub fn begin(&mut self, view: View, all: Vec<(Connection, CutOff)>, now: Instant) {
        self.presses += 1;
        self.began = Some(now);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        for (at, (route, of)) in all.into_iter().enumerate() {
            let key = format!("c{nanos:x}-{}-{}-{at}", std::process::id(), self.presses);
            let line = Some(Line::end(view, &route, of.terminal, of.follow));
            self.all.push(One { of, key, line, known: Known::default() });
        }
    }

    /// Takes in what they told; `cut` are those that are still cut off.
    /// Whether how that goes is another now.
    pub fn tend(&mut self, cut: &[CutOff], now: Instant) -> bool {
        let late = self.began.is_none_or(|began| now.saturating_duration_since(began) >= LONGEST);
        let before = self.over();
        for one in &mut self.all {
            for heard in one.line.as_ref().map(Line::take).unwrap_or_default() {
                if let Some(asks) = one.known.hear(heard, &one.key, now)
                    && !one.line.as_ref().is_some_and(|line| line.say(&asks))
                {
                    // Its line was lost just then: at the next one.
                    one.known.at = At::Waits;
                }
            }
            if matches!(one.known.at, At::Waits | At::Pressed) {
                if !cut.iter().any(|cut| (&cut.computer, cut.terminal) == (&one.of.computer, one.of.terminal)) {
                    // Its own Continue was pressed, or it is gone.
                    one.known.at = At::Went(now);
                } else if late {
                    one.known.at = At::Stays(one.known.says.take().unwrap_or_else(|| NOTHING.to_owned()));
                }
            }
            if matches!(one.known.at, At::Went(_) | At::Stays(_)) {
                one.line = None;
            }
        }
        self.over() != before
    }

    /// How many are through.
    fn over(&self) -> usize {
        self.all.iter().filter(|one| matches!(one.known.at, At::Went(_) | At::Stays(_))).count()
    }

    /// How many are through, and all of them, while they are gone on with.
    pub fn stands(&self) -> Option<(usize, Vec<Chat>)> {
        (!self.idle()).then(|| (self.over(), self.all.iter().map(|one| one.of.told()).collect()))
    }

    /// Once each went on, and its computer says so too, or stays: those that
    /// did, and the names of those that did not, each with why.
    pub fn ended(&mut self, cut: &[CutOff], now: Instant) -> Option<Ended> {
        let told = |one: &One| cut.iter().any(|cut| (&cut.computer, cut.terminal) == (&one.of.computer, one.of.terminal));
        let through = |one: &One| match &one.known.at {
            At::Went(since) => !told(one) || now.saturating_duration_since(*since) >= SETTLES,
            At::Stays(_) => true,
            At::Waits | At::Pressed => false,
        };
        if self.idle() || !self.all.iter().all(through) {
            return None;
        }
        let (mut went, mut stay) = (Vec::new(), Vec::new());
        for one in self.all.drain(..) {
            match one.known.at {
                At::Stays(why) => stay.push((one.of.name, why)),
                _ => went.push(one.of.told()),
            }
        }
        Some((went, stay))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(line: &str) -> Heard {
        Heard::Line(J::parse(line).unwrap())
    }

    const CUT: &str = r#"{"n":4,"set":[{"id":"i1","kind":"user","text":"Mend it"},{"id":"n7","kind":"note","of":"cut-off","tone":"plain","text":"The turn was cut off before it ended.","action":{"id":"carry-on","name":"Continue"}}]}"#;
    const PRESS: &str = r#"{"key":"k","do":"act","id":"n7","action":"carry-on"}"#;

    #[test]
    fn it_is_pressed_once_it_is_offered_and_once_alone() {
        let now = Instant::now();
        let mut known = Known::default();
        let mut hear = |heard: Heard| (known.hear(heard, "k", now).map(|line| line.text()), known.at.clone());
        assert_eq!(hear(Heard::Open), (None, At::Waits));
        assert_eq!(hear(said(r#"{"hello":1,"epoch":"one"}"#)), (None, At::Waits));
        // What its follower reads comes when it was read.
        assert_eq!(hear(said(r#"{"n":3,"set":[{"id":"i1","kind":"user","text":"Mend it"}]}"#)), (None, At::Waits));
        assert_eq!(hear(said(r#"{"ready":true,"n":3}"#)), (None, At::Waits));
        assert_eq!(hear(said(CUT)), (Some(PRESS.to_owned()), At::Pressed));
        assert_eq!(hear(said(CUT)), (None, At::Pressed));
        assert_eq!(hear(said(r#"{"re":"other","error":"No."}"#)), (None, At::Pressed));
        // Its answer was lost with the line: once more, by the same key.
        assert_eq!(hear(Heard::Lost("The connection to the chat was lost.".into())), (None, At::Pressed));
        assert_eq!(hear(Heard::Open), (None, At::Waits));
        assert_eq!(hear(said(CUT)), (Some(PRESS.to_owned()), At::Pressed));
        assert_eq!(hear(said(r#"{"re":"k","ok":true}"#)), (None, At::Went(now)));
        assert_eq!(hear(said(CUT)), (None, At::Went(now)));
    }

    #[test]
    fn what_waited_to_go_as_all_ended_goes_and_what_its_person_held_stays() {
        let now = Instant::now();
        let (held, ready) = (|why: &str| said(&format!(r#"{{"n":5,"state":{{"phase":"quiet","queue":["q1"],"held":"{why}"}}}}"#)), || said(r#"{"ready":true,"n":5}"#));
        let mut known = Known::default();
        let mut hear = |heard: Heard| (known.hear(heard, "k", now).map(|line| line.text()), known.at.clone());
        // Not before all is told: more may stand behind it.
        assert_eq!(hear(held(RESTARTED)), (None, At::Waits));
        assert_eq!(hear(ready()), (Some(r#"{"key":"k","do":"go"}"#.to_owned()), At::Pressed));
        assert_eq!(hear(said(r#"{"re":"k","ok":true}"#)), (None, At::Went(now)));
        let mut known = Known::default();
        assert!(known.hear(held("Paused."), "k", now).is_none() && known.hear(ready(), "k", now).is_none());
        assert_eq!(known.at, At::Stays(WAITS.into()));
    }

    #[test]
    fn one_that_went_on_meanwhile_did_and_one_that_cannot_says_why() {
        let now = Instant::now();
        let told = |lines: &[&str]| {
            let mut known = Known::default();
            lines.iter().for_each(|line| drop(known.hear(said(line), "k", now)));
            known
        };
        let refused = r#"{"re":"k","error":"The agent did not start."}"#;
        assert_eq!(told(&[CUT, refused]).at, At::Stays("The agent did not start.".into()));
        // Another client was first: its note is gone, or has nothing to press.
        assert_eq!(told(&[CUT, r#"{"n":5,"gone":["n7"]}"#, refused]).at, At::Went(now));
        assert_eq!(told(&[CUT, r#"{"n":5,"set":[{"id":"n7","kind":"note","tone":"plain","text":"The turn was cut off before it ended."}]}"#, refused]).at, At::Went(now));
        assert_eq!(told(&[CUT, r#"{"n":5,"gone":["i1"]}"#, refused]).at, At::Stays("The agent did not start.".into()));
        // One beside a Terminal, where a message was not typed in time.
        let unsent = told(&[r#"{"n":5,"set":[{"id":"i2","kind":"user","text":"And the tests","state":"failed"}]}"#]);
        assert_eq!((unsent.at, unsent.says.as_deref()), (At::Waits, Some(UNSENT)));
        // What it says in place of an offer, and one of another kind.
        let failed = r#"{"n":5,"set":[{"id":"n8","kind":"note","tone":"bad","text":"Claude is not signed in.","action":{"id":"sign-in","name":"Sign In"}}]}"#;
        let known = told(&[failed]);
        assert_eq!((known.at, known.says.as_deref()), (At::Waits, Some("Claude is not signed in.")));
        let known = told(&[r#"{"n":5,"set":[{"id":"n8","kind":"note","tone":"bad","text":"Claude is overloaded.","failure":{"kind":"busy"},"action":{"id":"terminal","name":"Show Terminal"},"actions":[{"id":"terminal","name":"Show Terminal"},{"id":"carry-on","name":"Continue"}]}]}"#]);
        assert_eq!((known.at, known.offered.as_deref()), (At::Pressed, Some("n8")));
    }
}
