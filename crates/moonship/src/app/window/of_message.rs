//! A message's menu in the window (0.29): a right click on what the person
//! said, on an answer or on a note of a chat offers what can be done with
//! the link or the file under the pointer, what the message's row offers,
//! then "Repeat This…", a scheduled task with its words, and "Make
//! an Issue of This…", an issue of the project in front with them. Each is
//! left out where it cannot be done there, as the row leaves out Edit from
//! Here and Fork from Here where they cannot.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::talk::{Hit, Want};
use crate::app::talk::under::{Message, Of};

/// The words of the two that are not the row's.
const REPEAT: &str = "repeat-as-task";
const ISSUE: &str = "make-issue";

/// How long an issue's title made of a message is, at most, in characters.
const TITLE: usize = 80;

impl Viewer {
    /// The menu of message `item` of the chat of `terminal`, where the
    /// pointer is: first what can be done with the link or the file it is
    /// over.
    pub(super) fn message_menu(&mut self, view: View, terminal: u32, item: Option<&str>, over: Option<Hit>) {
        let mut menu = Menu::new();
        match over {
            Some(Hit::Link(uri)) => {
                menu.add("Open Link", Offer::Said(terminal, Hit::Link(uri.clone())));
                menu.add("Copy Link", Offer::Copy(uri));
            }
            Some(Hit::File(path, line)) => {
                if let Some((whole, opens)) = self.talks.file_named(&self.connection, terminal, &path) {
                    if opens {
                        menu.add("Open File", Offer::Said(terminal, Hit::File(path, line)));
                    }
                    menu.add("Copy Path", Offer::Copy(whole));
                }
            }
            _ => {}
        }
        if let Some(message) = item.and_then(|item| self.talks.message(&self.connection, terminal, item)) {
            menu.rule();
            self.message_items(&mut menu, terminal, &message);
        }
        self.offer_at(view, menu, None);
    }

    fn message_items(&self, menu: &mut Menu, terminal: u32, message: &Message) {
        for action in &message.actions {
            menu.add(action.title(), Offer::Message(terminal, message.item.clone(), action.id.clone()));
        }
        let repeat = message.of == Of::Said && self.repeats(message);
        let issue = !message.words.trim().is_empty() && self.shipping.repo().is_some();
        if repeat || issue {
            menu.rule();
        }
        if repeat {
            menu.add("Repeat This…", Offer::Message(terminal, message.item.clone(), REPEAT.into()));
        }
        if issue {
            menu.add("Make an Issue of This…", Offer::Message(terminal, message.item.clone(), ISSUE.into()));
        }
    }

    /// What was chosen in a message's menu.
    pub(super) fn message_action(&mut self, view: View, terminal: u32, item: &str, action: &str) {
        let route = self.connection.clone();
        match action {
            REPEAT => {
                let Some(message) = self.talks.message(&route, terminal, item) else { return };
                let profile = self.bar.as_ref().and_then(|bar| bar.profile_of(terminal)).map_or_else(|| message.agent.clone(), |profile| profile.id.clone());
                let from = crate::app::tasks_page::Repeat { computer: route.name().to_owned(), words: message.words, profile, agent: message.agent, terminal };
                self.repeat_as_task(view, from);
            }
            ISSUE => {
                let Some(message) = self.talks.message(&route, terminal, item) else { return };
                let (title, body) = issue_words(&message.words);
                self.make_issue_of(view, title, body);
            }
            // The row's own: as a press on it, and what that asks of the
            // window. Its actions ask nothing else of it.
            _ => {
                for want in self.talks.press_on(&route, terminal, item, action) {
                    match want {
                        Want::Clipboard(text) => {
                            let _ = view.set_pasteboard_text(&text);
                        }
                        Want::Takeback(ask) => self.takeback(view, ask),
                        _ => {}
                    }
                }
            }
        }
        view.request_frame();
    }

    /// Whether what the person said can be a scheduled task's words: it has
    /// words, and its agent is one the computer in front starts as a chat,
    /// as a task's run is.
    fn repeats(&self, message: &Message) -> bool {
        let Some(bar) = &self.bar else { return false };
        !message.words.trim().is_empty() && bar.projects.chat_agents.contains(&message.agent)
    }
}

/// An issue's title and words made of a message's: its first line that has
/// words, without the marks Markdown begins a line with, cut at a word
/// within `TITLE` characters; and all of its words.
fn issue_words(words: &str) -> (String, String) {
    let first = words.lines().map(|line| line.trim().trim_start_matches(['#', '>', '-', '*', ' ']).trim()).find(|line| !line.is_empty()).unwrap_or_default();
    let mut title: String = first.chars().filter(|c| !c.is_control()).collect();
    if title.chars().count() > TITLE {
        let cut: String = title.chars().take(TITLE).collect();
        let at = cut.rfind(' ').filter(|at| *at >= TITLE / 2).unwrap_or(cut.len());
        title = format!("{}…", cut.get(..at).unwrap_or(&cut).trim_end());
    }
    (title, words.trim().to_owned())
}
