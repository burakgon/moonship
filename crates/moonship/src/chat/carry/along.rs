//! What a person wrote in a conversation and had not sent as it went on
//! elsewhere (0.51): the messages that waited there, and what stood in its
//! field. Laid by the copy's own name before its chat is there, which takes it
//! in as it does what a chat before it left (`unsent`): the messages not sent,
//! with their words and files, for the person to send there.

use crate::chat::js::J;
use crate::chat::unsent;

/// Why a message that waited is not sent where the conversation goes on.
pub const WAITED: &str = "It waited to be sent when the conversation went on here.";

const DRAFT: &str = "draft";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Along {
    /// The messages, as the chat there shows them.
    pub waited: Vec<J>,
    /// What stood in the field.
    pub draft: Option<J>,
}

impl Along {
    /// Lays it where the first chat of the conversation `session` of `agent`
    /// finds it.
    pub fn lay(&self, agent: &str, session: &str) -> Result<(), String> {
        unsent::keep(agent, session, self.waited.clone())?;
        match &self.draft {
            Some(draft) => unsent::write(&unsent::place(DRAFT, agent, session).ok_or("this conversation has no name to keep it by")?, &draft.text()),
            None => Ok(()),
        }
    }
}

/// No conversation of that name came to be.
pub fn take_away(agent: &str, session: &str) {
    for path in ["unsent", DRAFT].into_iter().filter_map(|kind| unsent::place(kind, agent, session)) {
        let _ = std::fs::remove_file(path);
    }
}
