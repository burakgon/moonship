//! Which conversations that go on in their Terminals a window shows as
//! chats. One is once a person chose it, until they choose again: in the
//! next window too, and in another Terminal after a reboot, as it is known
//! by its agent's session.

use crate::app::{connection::Connection, kept, sidebar::Bar};
use std::collections::HashMap;

/// No more are remembered of a computer: the one chosen first goes.
const MOST: usize = 200;

#[derive(Default)]
pub struct Forms(HashMap<String, Held>);

/// Of one computer.
struct Held {
    /// The sessions shown as chats, the last chosen last.
    chats: Vec<String>,
    /// The session of each Terminal as it was last told.
    had: Vec<(u32, String)>,
}

impl Held {
    fn of(computer: &str) -> Held {
        let kept = file(computer).and_then(|path| kept::get(&path)).and_then(|bytes| String::from_utf8(bytes).ok());
        Held { chats: kept.unwrap_or_default().lines().map(str::to_owned).collect(), had: vec![] }
    }

    fn keep(&mut self, computer: &str) {
        self.chats.drain(..self.chats.len().saturating_sub(MOST));
        if let Some(path) = file(computer)
            && let Err(e) = kept::put(&path, self.chats.join("\n").as_bytes())
        {
            eprintln!("moonship: which conversations show as chats could not be kept: {e}");
        }
    }

    /// Takes which session each Terminal has now; whether that changed one
    /// shown as a chat. One begun anew in its Terminal, as `/clear` does,
    /// shows as the one before it did.
    fn told(&mut self, now: &[(u32, String)]) -> bool {
        if self.had == now {
            return false;
        }
        let mut changed = false;
        for (id, session) in now {
            let before = self.had.iter().find(|(had, was)| had == id && was != session);
            if let Some(chat) = before.and_then(|(_, was)| self.chats.iter_mut().find(|chat| *chat == was)) {
                session.clone_into(chat);
                changed = true;
            }
        }
        self.had = now.to_vec();
        changed
    }
}

fn file(computer: &str) -> Option<std::path::PathBuf> {
    kept::path("forms", &[computer])
}

impl Forms {
    /// Takes what the computer in front tells of its conversations.
    pub fn sync(&mut self, route: &Connection, bar: &Bar) {
        let name = route.name();
        if !self.0.contains_key(name) {
            self.0.insert(name.to_owned(), Held::of(name));
        }
        if let Some(held) = self.0.get_mut(name)
            && held.told(bar.talks())
        {
            held.keep(name);
        }
    }

    /// Whether the conversation that goes on in Terminal `id` shows as a
    /// chat.
    pub fn chat(&self, route: &Connection, bar: &Bar, id: u32) -> bool {
        bar.talk_of(id).is_some_and(|session| self.0.get(route.name()).is_some_and(|held| held.chats.iter().any(|chat| chat == session)))
    }

    /// A person chose how the conversation in Terminal `id` shows.
    pub fn choose(&mut self, route: &Connection, bar: &Bar, id: u32, chat: bool) {
        let (name, Some(session)) = (route.name(), bar.talk_of(id)) else { return };
        let held = self.0.entry(name.to_owned()).or_insert_with(|| Held::of(name));
        held.chats.retain(|chat| chat != session);
        if chat {
            held.chats.push(session.to_owned());
        }
        held.keep(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_begun_anew_in_its_terminal_shows_as_the_one_before() {
        let told = |of: &[(u32, &str)]| of.iter().map(|(id, session)| (*id, (*session).to_owned())).collect::<Vec<_>>();
        let mut held = Held { chats: vec!["a".into(), "b".into()], had: vec![] };
        // After a restart the sessions are found where they are now.
        assert!(!held.told(&told(&[(3, "a"), (4, "c")])));
        assert!(held.told(&told(&[(3, "d"), (4, "e")])));
        assert_eq!(held.chats, ["d", "b"]);
        // An agent that ended and another begun later is another
        // conversation.
        assert!(!held.told(&told(&[(4, "e")])));
        assert!(!held.told(&told(&[(3, "f"), (4, "e")])));
        assert_eq!(held.chats, ["d", "b"]);
    }
}
