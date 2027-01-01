//! The keys of the messages that an agent in its Terminal has. A client that
//! heard no answer says a message again by its key, maybe hours later, and the
//! chat that follows the Terminal may be another one by then: it ends half an
//! hour after everybody left it, and with an update. The one before had the
//! keys in its own journal, which goes with it, so they are kept here, by the
//! agent's conversation: the agent has nobody's words twice.
//!
//! `<state>/chats/typed/<agent>-<session>.json`: a line for each, with the
//! message it made, `{"key","id"}`, and no word of that. Until it is there the
//! message is kept as one that may have gone (`unsent`), with its key; so is
//! one that the agent does not have.

use super::js::J;
use super::unsent;
use crate::store::{Store, text_of};

/// The folder of these files.
const PLACE: &str = "typed";
/// The most that is kept of one conversation, in bytes: more than half a
/// million messages.
const MOST: u64 = 64 << 20;

fn store(agent: &str, session: &str) -> Option<Store> {
    unsent::place(PLACE, agent, session).map(|path| Store::new(path).at_most(MOST))
}

/// The keys of the conversation `session` of `agent`, each with its message.
/// An error where they are there and cannot be read.
pub fn read(agent: &str, session: &str) -> Result<Vec<(String, String)>, String> {
    let Some(store) = store(agent, session) else { return Ok(Vec::new()) };
    let kept = store.read()?;
    let one = |line: &str| {
        let line = J::parse(line)?;
        Some((line.str("key")?.to_owned(), line.str("id")?.to_owned()))
    };
    Ok(text_of(kept.as_deref()).lines().filter_map(one).collect())
}

/// Those a chat adds.
#[derive(Debug, Default)]
pub struct Typed {
    /// Those it has said already.
    known: std::collections::HashSet<String>,
    /// Those that are not there yet, each with its message.
    owed: Vec<(String, String)>,
}

impl Typed {
    /// The agent has the message `id`, which was sent with `keys`.
    pub fn has(&mut self, id: &str, keys: Vec<String>) {
        for key in keys {
            if self.known.insert(key.clone()) {
                self.owed.push((key, id.to_owned()));
            }
        }
    }

    /// Writes what is not there yet, once the conversation has a name.
    pub fn keep(&mut self, agent: &str, session: &str) {
        let Some(store) = store(agent, session).filter(|_| !self.owed.is_empty()) else { return };
        if !store.path().exists() {
            store.path().parent().into_iter().for_each(unsent::forget_old);
        }
        self.owed.retain(|(key, id)| store.add_line(&J::obj().with("key", key.as_str()).with("id", id.as_str()).text()).is_err());
    }

    /// Whether the key of the message `id` is not there yet.
    pub fn owes(&self, id: &str) -> bool {
        self.owed.iter().any(|(_, of)| of == id)
    }

    /// Whether all of them are.
    pub fn is_kept(&self) -> bool {
        self.owed.is_empty()
    }
}
