//! A conversation in its other form: as a chat, or in its Terminal. One that
//! goes on in its Terminal only looks different. For a chat that has the
//! Terminal, what runs there ends either way, so an agent at work is asked
//! about first, and stopped as a person stops it: by one Esc. One whose
//! agent goes on through it, a turn and all, as Codex at its server does,
//! changes at once.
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

impl Stopping {
    /// Whether its Terminal goes to another window.
    pub(super) fn goes(&self, route: &Connection, goes: &crate::app::sidebar::Goes) -> bool {
        self.route.same(route) && goes.has(self.id)
    }
}

impl Viewer {
    /// The other form of the conversation in front, if it has two.
    pub(super) fn other_form(&mut self, view: View) {
        let shown = self.bar.as_ref().and_then(|bar| {
            let id = bar.selection()?;
            Some((id, self.talks.forms(&self.connection, bar, id)?))
        });
        match shown {
            Some((id, chat)) => self.show_form(view, id, !chat),
            None => self.does_not_fit(view, Command::SwitchForm),
        }
    }

    /// The conversation in Terminal `id` as a chat, or in its Terminal.
    pub(super) fn show_form(&mut self, view: View, id: u32, chat: bool) {
        let Some(bar) = &self.bar else { return };
        if self.talks.shows(&self.connection, bar, id) == Some(chat) {
            return;
        }
        if bar.chat_of(id).is_some() {
            return self.change_form(view, id, chat);
        }
        self.talks.show(view, &self.connection, bar, id, chat);
        for pane in self.panes.iter_mut().filter(|pane| pane.id == id) {
            pane.close_finding(view);
        }
        view.request_frame();
    }

    /// The agent in Terminal `id`, if it works or waits for an answer.
    fn at_work(&self, id: u32) -> Option<String> {
        let facts = self.bar.as_ref()?.terminal_facts(id).filter(|f| f.exited.is_none())?;
        matches!(facts.attention_status(), "working" | "blocked").then(|| match facts.agent() {
            "" => "The agent".into(),
            agent => crate::app::new_workspace::title(agent).to_owned(),
        })
    }

    fn change_form(&mut self, view: View, id: u32, chat: bool) {
        if self.talks.can(&self.connection, id, "terminal") {
            return self.talks.act(&self.connection, id, Act::Form(chat));
        }
        let Some(agent) = self.at_work(id) else { return self.stop_for_form(view, id, chat) };
        let words = Words { card: "form question", cancel: "cancel", accept: "confirm" };
        let lines = vec![(Tone::Busy, "This stops what it does now. The conversation goes on from there.".into())];
        let accept = if chat { "Stop and Show as Chat" } else { "Stop and Show Terminal" };
        self.ask(view, confirm::Matter::Form { id, chat }, Question::new(words, format!("{agent} is not done yet."), lines, accept));
    }

    /// As it was answered: the agent is stopped if it still works. A chat
    /// stops its own.
    pub(super) fn stop_for_form(&mut self, view: View, id: u32, chat: bool) {
        if !chat {
            return self.talks.act(&self.connection, id, Act::Form(false));
        }
        if self.at_work(id).is_none() {
            return self.talks.act(&self.connection, id, Act::Form(true));
        }
        // A second Esc would open Claude Code's own list of messages.
        let _ = self.requests.send((Request::Write { id, bytes: vec![0x1b] }, None));
        self.stopping = Some(Stopping { route: self.connection.clone(), id, until: Instant::now() + STOPS });
        view.waker().wake_after(STOPS + Duration::from_millis(1));
    }

    /// Goes on once the agent told that it stopped, and says so if it did not.
    pub(super) fn settle_stopping(&mut self, view: View) {
        // Asked whether to stop an agent that has finished meanwhile: no
        // longer asked, and its other form shows as it was asked for.
        if let Some(confirm::Asked { matter: confirm::Matter::Form { id, chat }, .. }) = &self.confirmation
            && self.at_work(*id).is_none()
        {
            let (id, chat) = (*id, *chat);
            self.confirmation = None;
            view.request_frame();
            return self.stop_for_form(view, id, chat);
        }
        let Some(Stopping { route, id, until }) = self.stopping.take() else { return };
        let there = self.bar.as_ref().is_some_and(|bar| bar.terminal_facts(id).is_some_and(|f| f.exited.is_none()));
        if !self.connection.same(&route) || !there {
            return;
        }
        match self.at_work(id) {
            None => self.talks.act(&self.connection, id, Act::Form(true)),
            Some(agent) if Instant::now() >= until => self.opening_failed(view, &format!("{agent} did not stop. Stop it in its Terminal, then try again.")),
            Some(_) => self.stopping = Some(Stopping { route, id, until }),
        }
    }
}
