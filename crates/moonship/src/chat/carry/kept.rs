//! Where a conversation went on, and where one came from (0.51): kept on this
//! computer by the agent's own names of the two, whichever kind of chat has
//! them and whatever ends meanwhile.
//!
//! `<state>/chats/carried/<agent>-<session>.json` of the one that went on,
//! `chats/came/…` of the one it goes on as. Neither has a word of what was
//! said. After thirty days nothing is told of it any more.

use crate::chat::js::J;
use crate::chat::unsent;

/// What a client is told of the conversation at the other end.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Carried {
    /// The account or the computer, as it is called here.
    pub to: String,
    /// What it went to: "account" or "computer".
    pub of: String,
    /// The profile it goes on through, or came from.
    pub profile: String,
    /// What the agent calls it.
    pub session: String,
    /// When, in ms since 1970.
    pub at: f64,
    /// What is not there as it was here, in a sentence: empty where all is.
    pub said: String,
}

const WENT: &str = "carried";
const CAME: &str = "came";
const TELLS: &str = "arrived";
const WANTS: &str = "wants";

impl Carried {
    pub fn json(&self) -> J {
        let told = J::obj().with("to", self.to.as_str()).with("of", self.of.as_str()).with("profile", self.profile.as_str()).with("session", self.session.as_str()).with("at", self.at);
        if self.said.is_empty() { told } else { told.with("said", self.said.as_str()) }
    }

    fn of(told: &J) -> Option<Self> {
        let word = |key: &str| told.str(key).unwrap_or_default().to_owned();
        let carried = Self { to: word("to"), of: word("of"), profile: word("profile"), session: word("session"), at: told.num("at")?, said: word("said") };
        (!carried.session.is_empty()).then_some(carried)
    }
}

/// The conversation `here` of `agent` is to go on as `there`: known from there
/// before its chat opens.
pub fn comes(agent: &str, here: &Carried, there: &Carried) -> Result<(), String> {
    keep(CAME, agent, there, here)
}

/// It did.
pub fn note(agent: &str, here: &Carried, there: &Carried) -> Result<(), String> {
    keep(WENT, agent, here, there)
}

/// It did not after all.
pub fn forget(agent: &str, there: &Carried) {
    for path in [CAME, TELLS].into_iter().filter_map(|kind| unsent::place(kind, agent, &there.session)) {
        let _ = std::fs::remove_file(path);
    }
}

/// Has the agent told `words` as it takes up `session` for the first time.
pub fn tells(agent: &str, session: &str, words: &str) -> Result<(), String> {
    unsent::write(&unsent::place(TELLS, agent, session).ok_or("This conversation has no name to keep it by.")?, words)
}

/// What the agent is to be told of the conversation `session` that it takes
/// up: once.
pub fn told(agent: &str, session: &str) -> Option<String> {
    let path = unsent::place(TELLS, agent, session)?;
    let words = std::fs::read_to_string(&path).ok()?;
    std::fs::remove_file(path).ok()?;
    Some(words)
}

/// The agent of the conversation `session` asks its person for it to go on on
/// another computer, as `asks` has it: kept until they said something to that,
/// which is none.
pub fn wants(agent: &str, session: &str, asks: Option<&J>) -> Result<(), String> {
    let path = unsent::place(WANTS, agent, session).ok_or("This conversation has no name to keep it by.")?;
    match asks {
        Some(asks) => unsent::write(&path, &asks.text()),
        None => {
            let _ = std::fs::remove_file(path);
            Ok(())
        }
    }
}

/// What it asks for so.
pub fn wanted(agent: &str, session: &str) -> Option<J> {
    J::parse(&std::fs::read_to_string(unsent::place(WANTS, agent, session)?).ok()?)
}

fn keep(kind: &str, agent: &str, of: &Carried, told: &Carried) -> Result<(), String> {
    let path = unsent::place(kind, agent, &of.session).ok_or("This conversation has no name to keep it by.")?;
    unsent::write(&path, &told.json().text())
}

fn read(kind: &str, agent: &str, session: &str) -> Option<Carried> {
    Carried::of(&J::parse(&std::fs::read_to_string(unsent::place(kind, agent, session)?).ok()?)?)
}

/// Where the conversation `session` of `agent` went on last.
pub fn went(agent: &str, session: &str) -> Option<Carried> {
    read(WENT, agent, session)
}

/// Which conversation the one called `session` goes on from.
pub fn came(agent: &str, session: &str) -> Option<Carried> {
    read(CAME, agent, session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_of_the_two_knows_the_other_and_a_later_one_counts() {
        let id = |name: &str| format!("{name}-{}", std::process::id());
        let of = |to: &str, profile: &str, session: &str, at: f64| Carried { to: to.into(), of: "account".into(), profile: profile.into(), session: id(session), at, said: String::new() };
        let (home, work) = (of("Claude Code", "claude", "first", 5.0), of("Work", "claude@work", "second", 5.0));
        let (went, came) = (|session: &str| went("claude", &id(session)), |session: &str| came("claude", &id(session)));
        assert_eq!((went("first"), came("second")), (None, None));
        // Its chat knows where it is from as it opens; the first one says where
        // it went once it did.
        comes("claude", &home, &work).unwrap();
        assert_eq!((went("first"), came("second")), (None, Some(home.clone())));
        note("claude", &home, &work).unwrap();
        assert_eq!((went("first"), came("second")), (Some(work.clone()), Some(home.clone())));
        assert_eq!((went("second"), came("first"), super::went("codex", &id("first"))), (None, None, None));
        // It was to go on a second time and did not: it went where it had.
        let again = of("Work", "claude@work", "third", 9.0);
        comes("claude", &home, &again).unwrap();
        forget("claude", &again);
        assert_eq!((went("first"), came("third")), (Some(work), None));
        // And then it did.
        comes("claude", &home, &again).and_then(|()| note("claude", &home, &again)).unwrap();
        assert_eq!((went("first"), came("third")), (Some(again.clone()), Some(home.clone())));
        assert!(note("claude", &Carried { session: "../x".into(), ..home }, &again).is_err());
    }

    #[test]
    fn what_an_agent_asks_for_stays_until_its_person_said_something_to_it() {
        let id = format!("asks-{}", std::process::id());
        let asks = J::obj().with("to", "workbench").with("why", "this needs a Mac");
        assert_eq!(wanted("claude", &id), None);
        wants("claude", &id, Some(&asks)).unwrap();
        assert_eq!((wanted("claude", &id), wanted("claude", "another")), (Some(asks), None));
        wants("claude", &id, None).unwrap();
        assert_eq!(wanted("claude", &id), None);
    }
}
