//! What an agent said last of what a chat with it lets its person choose: its
//! models, how hard each can think, what it may do unasked (0.55). It is kept
//! for each account beside the chats, so that a chat offers it before its
//! agent runs: one that is opened again, was taken up from a Terminal or was
//! found again begins its agent with the next message alone (rule 7), and with
//! what was chosen till then. What the agent says as it begins holds over it.

use crate::agents::Agent;
use crate::chat::js::{self, J};
use crate::chat::unsent;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// For how long what was said is not asked for anew.
const YOUNG: f64 = 3_600_000.0;
/// How often it is looked whether an answer came: it is awaited for ten
/// seconds at most, and only while somebody looks.
const LOOKS: Duration = Duration::from_millis(100);

/// Where it is kept, for the account this program's Terminal goes through.
#[cfg(not(test))]
fn file(agent: Agent) -> Option<PathBuf> {
    let home = (agent == Agent::Claude).then(super::claude::own_folder).flatten().map(|home| home.display().to_string()).unwrap_or_default();
    let account = crate::versions::number(&format!("{}\n{home}", crate::profiles::told(agent).profile));
    unsent::place("offers", agent.name(), &format!("{account:016x}"))
}

/// A test keeps it apart, and only one that says so.
#[cfg(test)]
fn file(agent: Agent) -> Option<PathBuf> {
    let of = tests::OF.with(|of| of.borrow().clone())?;
    unsent::place("offers", agent.name(), &of)
}

/// What `agent` said last, and whether that was within the hour: none where
/// it never said.
pub(super) fn had(agent: Agent) -> Option<(J, bool)> {
    let told = J::parse(&std::fs::read_to_string(file(agent)?).ok()?)?;
    let age = js::now_ms() - told.num("at")?;
    Some((told.get("told")?.clone(), (0.0..YOUNG).contains(&age)))
}

/// `agent` says `told` now.
pub(super) fn says(agent: Agent, told: J) {
    let Some(file) = file(agent) else { return };
    if had(agent).is_some_and(|(had, young)| young && had == told) {
        return;
    }
    if file.parent().is_some_and(|folder| unsent::folder(folder).is_ok()) {
        let _ = unsent::place_whole(&file, &J::obj().with("at", js::now_ms()).with("told", told).text());
    }
}

/// An agent asked for its models away from the loop.
#[derive(Debug, Default)]
pub(super) struct Asks {
    told: Option<Receiver<Vec<J>>>,
    /// It was asked, or need not be: not again for this chat.
    over: bool,
}

impl Asks {
    /// They are as young as they need be.
    pub(super) fn need_not(&mut self) {
        (self.told, self.over) = (None, true);
    }

    /// Whether it is asked now.
    #[cfg(test)]
    pub(super) fn runs(&self) -> bool {
        self.told.is_some()
    }

    /// Whether it may still tell of some.
    pub(super) fn may_tell(&self) -> bool {
        self.told.is_some() || !self.over
    }

    /// Has `how` ask it, once.
    pub(super) fn ask(&mut self, how: impl FnOnce() -> Vec<J> + Send + 'static) {
        if std::mem::replace(&mut self.over, true) {
            return;
        }
        let (tell, told) = channel();
        if std::thread::Builder::new().name("chat-models".into()).spawn(move || drop(tell.send(how()))).is_ok() {
            self.told = Some(told);
        }
    }

    pub(super) fn wake(&self) -> Option<Instant> {
        self.told.as_ref().map(|_| Instant::now() + LOOKS)
    }

    /// What it told, once: none of them where it told of none.
    pub(super) fn told(&mut self) -> Option<Vec<J>> {
        let told = match self.told.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            told => told.unwrap_or_default(),
        };
        self.told = None;
        Some(told)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    thread_local! {
        pub(super) static OF: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }

    /// This test keeps what agents say, apart from the others.
    pub(in crate::chat::drive) fn kept_for(of: &str) {
        OF.with(|name| *name.borrow_mut() = Some(of.to_owned()));
    }

    #[test]
    fn what_an_agent_said_last_is_told_again_and_written_only_where_it_is_other() {
        assert!(had(Agent::Pi).is_none());
        says(Agent::Pi, J::obj().with("models", J::Arr(vec!["one".into()])));
        assert!(had(Agent::Pi).is_none(), "nothing is kept where no test says so");
        kept_for("offers-again");
        assert!(had(Agent::Pi).is_none());
        let told = J::obj().with("models", J::Arr(vec!["one".into()]));
        says(Agent::Pi, told.clone());
        assert_eq!(had(Agent::Pi), Some((told.clone(), true)));
        assert!(had(Agent::Claude).is_none(), "each agent's is its own");
        let wrote = |agent| std::fs::metadata(file(agent).unwrap()).unwrap().modified().unwrap();
        let first = wrote(Agent::Pi);
        says(Agent::Pi, told);
        assert_eq!(wrote(Agent::Pi), first);
        // Of the day before: told all the same, and asked for anew.
        let old = J::obj().with("at", js::now_ms() - 86_400_000.0).with("told", J::obj().with("models", J::Arr(vec!["old".into()])));
        std::fs::write(file(Agent::Pi).unwrap(), old.text()).unwrap();
        let (told, young) = had(Agent::Pi).unwrap();
        assert!(!young && told.arr("models")[0].as_str() == Some("old"));
    }

    #[test]
    fn an_agent_is_asked_once_and_what_it_told_comes_once() {
        let mut asks = Asks::default();
        assert!(asks.may_tell() && asks.told().is_none() && asks.wake().is_none());
        asks.ask(|| vec!["one".into()]);
        assert!(asks.runs() && asks.wake().is_some());
        let until = Instant::now() + Duration::from_secs(10);
        let told = std::iter::from_fn(|| {
            std::thread::sleep(Duration::from_millis(2));
            (Instant::now() < until).then(|| asks.told())
        });
        assert_eq!(told.flatten().next(), Some(vec!["one".into()]));
        assert!(asks.told().is_none() && !asks.may_tell());
        asks.ask(|| vec!["two".into()]);
        assert!(!asks.runs());
    }
}
