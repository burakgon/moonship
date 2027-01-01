//! A conversation an agent keeps, found in Search, resumed on its
//! computer: in the tab that has it, or in a new one in its own folder.
use super::*;
use crate::app::conversations::{Conversation, Conversations, THROUGH};
use super::kept::Which;
use super::menu::{Menu, Offer};
use crate::app::finder::{Belongs, Known};
use crate::app::projects;

impl Viewer {
    /// Asks a computer for its conversations: the one in front unless it is
    /// known to have none to tell. The others are known to have some.
    pub(super) fn read_conversations(&self, view: View, route: &Connection) -> Conversations {
        let able = !route.same(&self.connection) || self.bar.as_ref().is_none_or(|bar| !bar.projects.ready || bar.projects.conversations);
        let waker = view.waker();
        Conversations::new(route.clone(), able, move || waker.wake())
    }

    /// Where conversations belong, of the computer in front and of every
    /// other that answers: those of the project in front come first.
    pub(super) fn belongs(&self) -> Belongs {
        let Some(bar) = &self.bar else { return Belongs::default() };
        let front = bar.focus().and_then(|id| bar.projects.workspace(bar.root(id)));
        let here = front.map(|front| {
            let mut folders: Vec<String> = bar.projects.workspaces.iter().filter(|ws| ws.root == front.root).flat_map(|ws| bar.projects.held_in(ws).map(str::to_owned)).collect();
            folders.push(front.root.clone());
            folders
        });
        let known = |(computer, bar): (&str, &Bar)| Known {
            computer: computer.to_owned(),
            projects: bar.projects.saved().flat_map(|ws| bar.projects.held_in(ws).map(|folder| (folder.to_owned(), ws.project.clone()))).collect(),
            profiles: bar.projects.profiles.iter().flatten().map(|profile| (profile.id.clone(), profile.title.clone())).collect(),
        };
        let known = self.searched().map(known).chain(self.beyond.known.iter().cloned()).collect();
        Belongs { here: here.unwrap_or_default(), known }
    }

    /// Whether it goes on as a chat: its computer says it can, and it is
    /// asked for, or agents open so.
    fn as_chat(&self, conversation: &Conversation, chat: Option<bool>) -> bool {
        conversation.chat && self.program_for(&conversation.agent, chat).starts_with("chat:")
    }

    /// The tab that has it, or one where it goes on, on its computer, which
    /// comes in front: nothing is started twice, nor one that runs
    /// elsewhere. Whether one is on its way now.
    pub(super) fn resume_conversation(&mut self, view: View, route: Connection, conversation: Conversation, chat: Option<bool>) -> bool {
        if let Some(there) = self.window_of_conversation(&route, &conversation) {
            self.lead(view, there, route.name(), move |there, view| {
                let route = there.connection.clone();
                there.resume_conversation(view, route, conversation, chat);
            });
            return false;
        }
        if !route.same(&self.connection) && !self.activate(view, route.name(), None) {
            self.no_answer(view, route.name());
            return false;
        }
        if let Some(terminal) = conversation.terminal {
            self.list_action(view, sidebar::Action::Helper { computer: route.name().to_owned(), terminal });
            return false;
        }
        if conversation.elsewhere() {
            self.opening_failed(view, crate::conversations::RUNNING);
            return false;
        }
        let mut args = vec!["resume".to_owned(), conversation.agent.clone(), conversation.id.clone()];
        let chat = self.as_chat(&conversation, chat);
        if chat {
            args.push("chat".into());
        }
        args.extend(conversation.whose());
        // A chat in front that holds nothing gives it its place.
        let instead_of = self.gives_its_place(&conversation.folder);
        self.goes_on(&conversation);
        let asked = self.resume_by(view, route, args, conversation.title, chat);
        if let Some(empty) = instead_of.filter(|_| asked) {
            self.opening_instead_of(empty, false);
        }
        asked
    }

    /// Asks its computer to go on with a conversation as `args` say, and goes
    /// there: whether it was asked.
    pub(super) fn resume_by(&mut self, view: View, route: Connection, args: Vec<String>, title: String, chat: bool) -> bool {
        let Some(tx) = self.press_opens(view, title, false) else { return false };
        self.opening_chat(chat);
        let waker = view.waker();
        let resuming = std::thread::Builder::new().name("resume".into()).spawn(move || {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            // A computer of before is not asked whose it is: it takes the one
            // it finds first.
            let bare = args.iter().position(|word| *word == THROUGH).map_or(&args[..], |at| &args[..at]);
            let answer = match projects::request(&route, &args) {
                Err(reason) if reason == crate::projects::UNKNOWN && bare.len() < args.len() => projects::request(&route, bare),
                answer => answer,
            };
            let answer = answer.and_then(|body| {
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
        resuming.is_ok()
    }

    /// What can be done with one: to go on with it as a chat, where its
    /// agent can, or in a Terminal, or to show its tab where it is open; to
    /// copy what it is called by; and to delete it.
    pub(super) fn resume_menu(&mut self, view: View, route: Connection, conversation: Conversation, row: Rect) {
        let mut menu = Menu::new();
        if conversation.terminal.is_some() {
            menu.add("Show Its Tab", Offer::Resume(route.clone(), conversation.clone(), conversation.chat));
        } else if !conversation.elsewhere() {
            if conversation.chat {
                menu.add("Resume as a Chat", Offer::Resume(route.clone(), conversation.clone(), true));
            }
            // A chat known from its journal opens in one way.
            if !conversation.journal {
                menu.add("Resume in a Terminal", Offer::Resume(route.clone(), conversation.clone(), false));
            }
        }
        self.copy_conversation_item(&mut menu, &route, &Which::Listed(conversation.clone()), &conversation.agent);
        self.delete_conversation_item(&mut menu, &route, &conversation);
        self.offer_at(view, menu, Some(row));
    }
}
