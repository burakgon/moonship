//! What is done with a conversation besides going on with it: a link to it is
//! copied, as a message names it, its ID, the command that resumes it in any
//! terminal and the path of its record, by the menu of its tab and by its row
//! in Search; and there one that is closed is deleted for good, once its person
//! said so.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::conversations::Conversation;
use crate::app::finder::look::{self, Told};
use crate::app::icons::Icon;
use crate::app::projects;
use crate::app::question::{Question, Tone, Words};
use crate::app::talk::pills::Talked;
use crate::conversations::look::{by_command, kept_apart};

/// Which one: as its computer lists it, or the one a Terminal there holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Which {
    Listed(Conversation),
    Open(u32),
}

/// What of it is copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// How a message says it, for another agent to read it by.
    Link,
    Id,
    Resume,
    Record,
}

/// What is copied, of which conversation, and where the answer comes.
type Copying = (Part, Talked, Goes, mpsc::Receiver<Result<Told, String>>);

/// Where it goes: to the clipboard, or into the message of the chat of a
/// Terminal here.
#[derive(Clone, Copy)]
enum Goes {
    Copied,
    Named(u32),
}

/// What its computer was asked.
#[derive(Default)]
pub(super) struct Kept {
    copying: Option<Copying>,
    deleting: Vec<Deleting>,
}

struct Deleting {
    route: Connection,
    conversation: Conversation,
    /// Whether all that was kept of it is gone.
    answer: mpsc::Receiver<Result<bool, String>>,
}

impl Viewer {
    /// Copy Conversation, with what there is to copy of one of this agent's.
    pub(super) fn copy_conversation_item(&self, menu: &mut Menu, route: &Connection, which: &Which, agent: &str) {
        let journal = matches!(which, Which::Listed(conversation) if conversation.journal);
        let mut parts = Menu::new();
        let mut add = |title: &str, part: Part| parts.add(title, Offer::CopyOf(route.clone(), Box::new(which.clone()), part));
        add("Link", Part::Link);
        add("ID", Part::Id);
        if by_command(agent) && !journal {
            add("Resume Command", Part::Resume);
        }
        if kept_apart(agent) || journal {
            add("Path of Its Record", Part::Record);
        }
        menu.sub("Copy Conversation", parts);
    }

    /// Copies it once its computer said it.
    pub(super) fn copy_of(&mut self, view: View, route: Connection, which: Which, part: Part) {
        let (name, agent) = match &which {
            Which::Listed(conversation) => (conversation.title.clone(), conversation.agent.clone()),
            Which::Open(id) => {
                let Some(bar) = self.bar_at(&route) else { return };
                let agent = bar.agent_in(*id).map(|agent| agent.chat_name().to_owned());
                (bar.name(*id).into_owned(), agent.unwrap_or_default())
            }
        };
        let mut link = Talked { name, on: route.remote().then(|| route.name().to_owned()), agent, session: String::new() };
        if let (Which::Listed(conversation), Part::Id | Part::Link) = (&which, part) {
            link.session.clone_from(&conversation.id);
            return self.copy_and_say(view, &if part == Part::Id { link.session } else { link.words() });
        }
        self.ask_of(view, route, which, part, link, Goes::Copied);
    }

    /// Names the conversation of Terminal `id` of a computer in the message of
    /// the chat of `target`, once its computer said which one it is.
    pub(super) fn name_once_told(&mut self, view: View, route: Connection, id: u32, link: Talked, target: u32) {
        self.ask_of(view, route, Which::Open(id), Part::Link, link, Goes::Named(target));
    }

    fn ask_of(&mut self, view: View, route: Connection, which: Which, part: Part, link: Talked, goes: Goes) {
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let asking = std::thread::Builder::new().name("conversation".into()).spawn(move || {
            let told = match &which {
                Which::Listed(conversation) => look::ask_of(&route, conversation),
                Which::Open(id) => look::ask(&route, &[&id.to_string()]),
            };
            if tx.send(told).is_ok() {
                waker.wake();
            }
        });
        match asking {
            Ok(_) => self.kept.copying = Some((part, link, goes, rx)),
            Err(_) => self.tell_failure(view, look::UNREAD),
        }
    }

    /// Delete…, for one that nobody has open: else why not.
    pub(super) fn delete_conversation_item(&self, menu: &mut Menu, route: &Connection, conversation: &Conversation) {
        // One of an agent that keeps all in one file cannot be taken out.
        if !kept_apart(&conversation.agent) && !conversation.journal {
            return;
        }
        let why = match (conversation.terminal, conversation.elsewhere()) {
            (Some(_), _) => Some("It is open in a tab"),
            (None, true) => Some("It is running outside Moonship"),
            (None, false) => None,
        };
        menu.rule();
        menu.add("Delete…", if why.is_none() { Offer::DeleteConversation(route.clone(), conversation.clone()) } else { Offer::Off });
        match why {
            Some(why) => {
                menu.off();
                menu.line(why);
            }
            None => menu.danger(),
        }
    }

    pub(super) fn ask_to_delete_conversation(&mut self, view: View, route: Connection, conversation: Conversation) {
        let trash = match route.name() {
            "local" => "the Trash".to_owned(),
            name => format!("the Trash of {name}"),
        };
        let agent = crate::conversations::title(&conversation.agent);
        let lines = vec![
            (Tone::Plain, format!("What {agent} and Moonship keep of it goes to {trash}.")),
            (Tone::Plain, "The files it changed stay as they are.".to_owned()),
        ];
        let words = Words { card: "conversation card", cancel: "cancel", accept: "confirm" };
        let question = Question::new(words, format!("Delete “{}”?", conversation.title), lines, "Delete");
        self.ask(view, confirm::Matter::DeleteConversation(route, conversation), question);
    }

    pub(super) fn delete_conversation(&mut self, view: View, route: Connection, conversation: Conversation) {
        let (tx, answer) = mpsc::channel();
        let waker = view.waker();
        let (to, one) = (route.clone(), conversation.clone());
        let deleting = std::thread::Builder::new().name("delete-conversation".into()).spawn(move || {
            // Whose it is goes along always: a computer of before, which does
            // not know that, would delete another account's.
            let whose = one.whose();
            let args: Vec<&str> = ["conversation-delete", &one.agent, &one.id].into_iter().chain(whose.iter().map(String::as_str)).collect();
            let answer = projects::request(&to, &args);
            let done = answer.map(|body| crate::chat::js::J::parse(&body).is_none_or(|told| told.arr("left").is_empty())).map_err(|why| match (why.as_str(), to.name()) {
                (crate::projects::UNKNOWN, "local") => "Update Moonship on this computer to delete its conversations.".to_owned(),
                (crate::projects::UNKNOWN, name) => format!("Update Moonship on {name} to delete its conversations."),
                _ => why,
            });
            if tx.send(done).is_ok() {
                waker.wake();
            }
        });
        match deleting {
            Ok(_) => self.kept.deleting.push(Deleting { route, conversation, answer }),
            Err(_) => self.tell_failure(view, NOT_DELETED),
        }
    }

    /// Takes what the computers answered.
    pub(super) fn tend_kept(&mut self, view: View) {
        if let Some((part, _, goes, answer)) = &self.kept.copying {
            let (part, goes, told) = (*part, *goes, answer.try_recv());
            if !matches!(told, Err(mpsc::TryRecvError::Empty)) {
                let link = self.kept.copying.take().map(|(_, link, ..)| link);
                let words = told.unwrap_or_else(|_| Err(look::UNREAD.into())).and_then(|told| part.of(&told));
                match words.map(|words| link.filter(|_| part == Part::Link).map(|link| Talked { session: words.clone(), ..link }.words()).unwrap_or(words)) {
                    Ok(words) => match goes {
                        Goes::Copied => self.copy_and_say(view, &words),
                        Goes::Named(target) => {
                            self.talks.name_in(&self.connection, target, &words);
                            view.request_frame();
                        }
                    },
                    Err(why) => self.tell_failure(view, &why),
                }
            }
        }
        let mut done = Vec::new();
        self.kept.deleting.retain_mut(|deleting| {
            let answer = match deleting.answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err(NOT_DELETED.to_owned()),
                Ok(answer) => answer,
            };
            done.push((deleting.route.clone(), std::mem::take(&mut deleting.conversation), answer));
            false
        });
        for (route, conversation, answer) in done {
            match answer {
                Ok(all) => {
                    self.conversation_gone(&route, &conversation);
                    let title = &conversation.title;
                    if all {
                        self.toast(view, Some(Icon::Trash), format!("Deleted “{title}”"), None);
                    } else {
                        self.toast_failed(view, format!("“{title}” is deleted, but not all that was kept beside it"));
                    }
                }
                Err(why) => self.tell_failure(view, &why),
            }
        }
    }

    /// One is not there any more: no list offers it.
    fn conversation_gone(&mut self, route: &Connection, conversation: &Conversation) {
        if let Some(finder) = &mut self.finding {
            finder.gone(route, conversation);
        }
        if let Some(card) = &mut self.starting.card {
            card.conversation_gone(route, conversation);
        }
        self.talks.conversation_gone(route, conversation);
    }
}

const NOT_DELETED: &str = "The conversation could not be deleted.";

impl Part {
    /// This part of what its computer told: why there is none, else.
    fn of(self, told: &Told) -> Result<String, String> {
        let (words, none) = match self {
            // What it is read by.
            Part::Link => (&told.id, "Nothing was said in this conversation yet."),
            Part::Id => (&told.id, "This conversation has no ID yet."),
            Part::Resume => (&told.resume, "No command resumes this conversation."),
            Part::Record => (&told.record, "This conversation has no file of its own."),
        };
        if words.is_empty() { Err(none.into()) } else { Ok(words.clone()) }
    }
}
