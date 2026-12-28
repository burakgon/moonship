//! What the Core knows of a conversation that its agent does not tell in it,
//! for the program that shows it as a chat: what the person is to do
//! elsewhere (`moonship signal open --says`).
use super::*;
use crate::chat::js::J;

impl Core {
    /// Answers `Request::Around`: all of it as JSON, how one signal stands,
    /// or that the person did what one waits for. That is a person's to say,
    /// as the chat's own program does for them, and the agent's of its own.
    pub(super) fn around(&mut self, client: RawFd, id: u32, words: &[String]) -> Reply {
        if !self.live(id) {
            return Reply::Failed { reason: format!("no terminal {id}") };
        }
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let text = match words.as_slice() {
            [] => J::obj().with("waits", self.layout.questions.waits(id)).text(),
            ["stands", name] => self.layout.questions.told(id, name).to_owned(),
            ["done", name] => {
                let who = self.who_asks(client);
                if !who.person() && who.terminal() != Some(id) {
                    return Reply::Failed { reason: "this signal belongs to another Terminal".into() };
                }
                if self.layout.questions.done(id, name) {
                    self.questions_changed(id);
                }
                String::new()
            }
            _ => return Reply::Failed { reason: "ask for nothing, stands ID or done ID".into() },
        };
        Reply::Text { text }
    }

    /// What Terminal `id` asks beside its Status is other than it was: its
    /// row, the layout kept for a Handoff, and its chat, where one is shown,
    /// say so.
    pub(super) fn questions_changed(&mut self, id: u32) {
        if self.layout.questions.count(id) == 0 {
            self.layout.questions_ended(id);
        }
        self.changed.insert(id);
        self.keep_layout_now();
        crate::chat::stirs(id);
    }

    /// The conversation in Terminal `id` is over: what a person gave its
    /// agent beside it goes. One that sleeps goes on when it wakes.
    pub(super) fn conversation_over(&self, id: u32) {
        if self.terminals.get(&id).is_none_or(|t| t.asleep().is_none())
            && let Some(runtime) = crate::chat::secrets::runtime()
        {
            crate::chat::secrets::ends(&runtime, id);
        }
    }
}
