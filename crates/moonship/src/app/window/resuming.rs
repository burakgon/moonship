//! A conversation an agent keeps, found in Search, resumed on its
//! computer: in the tab that has it, or in a new one in its own folder.
use super::*;
use crate::app::conversations::{Conversation, Conversations};
use super::menu::{Menu, Offer};
use crate::app::finder::Belongs;
use crate::app::projects;

impl Viewer {
    /// Asks the computer in front for its conversations, unless it is known
    /// to have none to tell.
    pub(super) fn read_conversations(&self, view: View) -> Conversations {
        let able = self.bar.as_ref().is_none_or(|bar| !bar.projects.ready || bar.projects.conversations);
        let waker = view.waker();
        Conversations::new(self.connection.clone(), able, move || waker.wake())
    }

    /// Where the conversations of the computer in front belong: those of
    /// the project in front come first.
    pub(super) fn belongs(&self) -> Belongs {
        let Some(bar) = &self.bar else { return Belongs::default() };
        let projects = bar.projects.workspaces.iter().map(|ws| (ws.folder.clone(), ws.project.clone())).collect();
        let front = bar.focus().and_then(|id| bar.projects.workspace(bar.root(id)));
        let here = front.map(|front| {
            let mut folders: Vec<String> = bar.projects.workspaces.iter().filter(|ws| ws.root == front.root).map(|ws| ws.folder.clone()).collect();
            folders.push(front.root.clone());
            folders
        });
        Belongs { here: here.unwrap_or_default(), projects }
    }

    /// Whether the computer in front takes it as a chat, and it is asked
    /// for, or agents open so: the one rule of which agent goes on as a
    /// chat is the computer's.
    fn as_chat(&self, conversation: &Conversation, chat: Option<bool>) -> bool {
        crate::chat::resumes_as_chat(&conversation.agent) && self.program_for(&conversation.agent, chat).starts_with("chat:")
    }

    /// The tab that has it, or one where it goes on: nothing is started
    /// twice, nor one that runs elsewhere.
    pub(super) fn resume_conversation(&mut self, view: View, route: Connection, conversation: Conversation, chat: Option<bool>) {
        if !route.same(&self.connection) {
            return;
        }
        if let Some(terminal) = conversation.terminal {
            self.list_action(view, sidebar::Action::Helper { computer: route.name().to_owned(), terminal });
            return;
        }
        if conversation.elsewhere() {
            self.opening_failed(view, crate::conversations::RUNNING);
            return;
        }
        let mut args = vec!["resume".to_owned(), conversation.agent.clone(), conversation.id.clone()];
        if self.as_chat(&conversation, chat) {
            args.push("chat".into());
        }
        let tx = self.begin_opening(view, conversation.title.clone(), false);
        let waker = view.waker();
        let resuming = std::thread::Builder::new().name("resume".into()).spawn(move || {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let answer = projects::request(&route, &args).and_then(|body| {
                projects::read(&body)
                    .and_then(|v| projects::number(&body, v.get("terminal")?))
                    .ok_or_else(|| "Check this computer before resuming another conversation.".to_owned())
            });
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        if resuming.is_err() {
            self.opening_failed(view, "Could not resume the conversation.");
        }
    }

    /// What else can be done with one: go on with it as a chat, where its
    /// agent can, or in a Terminal.
    pub(super) fn resume_menu(&mut self, view: View, route: Connection, conversation: Conversation, row: Rect) {
        let mut menu = Menu::new();
        let chats = self.bar.as_ref().is_some_and(|bar| bar.projects.chat_agents.contains(&conversation.agent));
        if chats && crate::chat::resumes_as_chat(&conversation.agent) {
            menu.add("Resume as a Chat", Offer::Resume(route.clone(), conversation.clone(), true));
        }
        menu.add("Resume in a Terminal", Offer::Resume(route, conversation, false));
        self.offer_at(view, menu, Some(row));
    }
}
