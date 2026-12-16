//! A conversation goes on in its other form: as a chat, or as the agent's own
//! program in the Terminal. Either way what runs there ends, so an agent at
//! work is asked about first, and stopped as a person stops it: by one Esc.
use super::*;
use crate::app::question::{Question, Tone, Words};
use crate::app::talk::Act;

/// How long an agent has to tell that it stopped.
const STOPS: Duration = Duration::from_secs(8);

/// An agent in a Terminal told to stop, to go on as a chat.
pub(super) struct Stopping {
    route: Connection,
    id: u32,
    until: Instant,
}

impl Viewer {
    /// The agent in Terminal `id`, if it works or waits for an answer.
    fn at_work(&self, id: u32) -> Option<String> {
        let facts = self.bar.as_ref()?.terminal_facts(id).filter(|f| f.exited.is_none())?;
        matches!(facts.attention_status(), "working" | "blocked").then(|| match facts.agent() {
            "" => "The agent".into(),
            agent => crate::app::new_workspace::title(agent).to_owned(),
        })
    }

    pub(super) fn change_form(&mut self, view: View, id: u32, chat: bool) {
        let Some(agent) = self.at_work(id) else { return self.stop_for_form(view, id, chat) };
        let words = Words { card: "form question", cancel: "cancel", accept: "confirm" };
        let lines = vec![(Tone::Busy, "This stops what it does now. The conversation goes on from there.".into())];
        let accept = if chat { "Stop and Continue as Chat" } else { "Stop and Continue as Terminal" };
        self.ask(view, confirm::Matter::Form { id, chat }, Question::new(words, format!("{agent} is not done yet."), lines, accept));
    }

    /// As it was answered: the agent is stopped if it still works. A chat
    /// stops its own.
    pub(super) fn stop_for_form(&mut self, view: View, id: u32, chat: bool) {
        if !chat {
            return self.talks.act(&self.connection, id, Act::Form(false));
        }
        if self.at_work(id).is_none() {
            return self.as_chat(view, id);
        }
        // A second Esc would open Claude Code's own list of messages.
        let _ = self.requests.send((Request::Write { id, bytes: vec![0x1b] }, None));
        self.stopping = Some(Stopping { route: self.connection.clone(), id, until: Instant::now() + STOPS });
        view.waker().wake_after(STOPS + Duration::from_millis(1));
    }

    /// Goes on once the agent told that it stopped, and says so if it did not.
    pub(super) fn settle_stopping(&mut self, view: View) {
        let Some(Stopping { route, id, until }) = self.stopping.take() else { return };
        let there = self.bar.as_ref().is_some_and(|bar| bar.terminal_facts(id).is_some_and(|f| f.exited.is_none()));
        if !self.connection.same(&route) || !there {
            return;
        }
        match self.at_work(id) {
            None => self.as_chat(view, id),
            Some(agent) if Instant::now() >= until => self.opening_failed(view, &format!("{agent} did not stop. Stop it in its Terminal, then try again.")),
            Some(_) => self.stopping = Some(Stopping { route, id, until }),
        }
    }

    /// A chat that went on as a Terminal comes back; a Terminal of an agent
    /// gets a chat in its place.
    fn as_chat(&mut self, view: View, id: u32) {
        if self.bar.as_ref().is_some_and(|bar| bar.chat_of(id).is_some()) {
            self.talks.act(&self.connection, id, Act::Form(true));
        } else {
            self.start_terminal(view, Request::AsChat { id }, Some("Claude Code"));
        }
    }
}
