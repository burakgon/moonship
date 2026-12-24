//! What the Core does of putting an agent to sleep and waking it, one word
//! for each step: the rest is done by who asks (`asleep`).
use super::*;
use crate::asleep;

impl Core {
    /// `sleep-look ID [knowing KINDS]`: why the agent in a Terminal is not
    /// to be put to sleep now, or all that who asks has to look at first.
    pub(super) fn sleep_look(&mut self, _id: &str) -> Result<String, String> {
        Ok(crate::chat::js::J::obj().with("why", asleep::NOTHING_SAID).text())
    }

    /// `sleep-now ID REPORTS TYPED`: puts it to sleep, unless it told
    /// something or something was typed there since it was looked at.
    pub(super) fn sleep_now(&mut self, _id: &str, _reports: &str, _typed: &str) -> Result<String, String> {
        Err(asleep::BEGAN.into())
    }

    /// `wake-now ID`: starts it again in its conversation.
    pub(super) fn wake_now(&mut self, _id: &str) -> Result<String, String> {
        Ok(String::new())
    }

    /// `woke ID`: whether the agent that woke in a Terminal came as far as
    /// its conversation, so that its shell may follow it.
    pub(super) fn woke(&mut self, _id: &str) -> Result<String, String> {
        Ok("no".into())
    }
}
