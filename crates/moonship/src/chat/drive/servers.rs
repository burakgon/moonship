//! What a chat's agent has of the person's MCP servers. Their list may change
//! while the chat goes on: it is looked at before a message, and nothing of
//! it is read again while its file is the same.

use crate::chat::js::J;
use crate::mcp_list::given::{self, Stamp};
use std::time::Duration;

/// How long a message waits for them, at most.
pub const WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct Servers {
    /// What the agent was given, in its own form of it; null for none.
    given: J,
    /// What it would be given now, and how the list was as that was found.
    now: J,
    seen: Option<Stamp>,
    /// How often a message waited in vain for those it would be given now.
    vain: u8,
}

impl Servers {
    /// Whether the agent would be given others now, as `look` finds them.
    pub fn changed(&mut self, look: impl FnOnce() -> J) -> bool {
        let stamp = given::stamp();
        if self.seen.as_ref() != Some(&stamp) {
            self.seen = Some(stamp);
            let now = look();
            if now != self.now {
                self.now = now;
                self.vain = 0;
            }
        }
        self.now != self.given
    }

    /// What it is given now.
    pub fn give(&mut self) -> &J {
        self.given = self.now.clone();
        &self.given
    }

    /// What it has of them, in its own form; null for none.
    pub fn given(&self) -> &J {
        &self.given
    }

    pub fn has_any(&self) -> bool {
        self.given != J::Null
    }

    /// A message waited too long for them: the agent begins again without
    /// them.
    pub fn in_vain(&mut self) {
        self.given = J::Null;
        self.vain += 1;
    }

    /// Whether they are worth another wait: two in vain are enough, until the
    /// list says something else.
    pub fn may_come(&self) -> bool {
        self.vain < 2
    }

    /// Another run of the agent has none yet.
    pub fn none_yet(&mut self) {
        self.given = J::Null;
        self.seen = None;
    }
}
