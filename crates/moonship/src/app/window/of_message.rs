//! A message's menu in the window (0.29): a right click on what the person
//! said, on an answer or on a note of a chat offers what can be done with
//! the link or the file under the pointer, what the message's row offers,
//! then "Repeat This…", a scheduled task with its words. That is left out
//! where it cannot be done, as the row leaves out Edit from Here and Fork
//! from Here where they cannot.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::talk::{Does, Hit, Want};
use crate::app::talk::films::Part;
use crate::app::talk::pulls::{self, numbers};
use crate::app::question::{Question, Tone, Words};
use crate::app::talk::under::{Message, Of, PlanFile};

/// The word of the one that is not the row's.
const REPEAT: &str = "repeat-as-task";
const NEW_WORK: &str = "new-work-with";
const LINK: &str = "copy-as-link";

impl Viewer {
    /// The menu of message `item` of the chat of `terminal`, where the
    /// pointer is: first what can be done with the link or the file it is
    /// over.
    pub(super) fn message_menu(&mut self, view: View, terminal: u32, item: Option<&str>, over: Option<Hit>) {
        let mut menu = Menu::new();
        match over {
            Some(Hit::Link(uri)) => {
                // One of several files: which, as a press asks.
                let several = self.talks.several(&self.connection, terminal, &uri);
                if several.is_empty() {
                    // Its page here first, where it leads to a pull request.
                    let pull = self.talks.pull_at(&self.connection, terminal, &uri);
                    if let Some((page, _)) = &pull {
                        menu.add("Open Pull Request", Offer::Said(terminal, page.clone()));
                    }
                    self.link_items(&mut menu, terminal, numbers::of(&uri).unwrap_or(&uri).to_owned());
                    if let Some((_, url)) = &pull {
                        self.keeps_item(&mut menu, terminal, url);
                    }
                }
                for (name, file) in several {
                    menu.add(format!("Open {name}"), Offer::Said(terminal, file));
                }
            }
            Some(Hit::File(path, line)) => {
                if let Some((whole, opens)) = self.talks.file_named(&self.connection, terminal, &path) {
                    if opens {
                        menu.add("Open File", Offer::Said(terminal, Hit::File(path.clone(), line)));
                    }
                    if self.talks.opens_in_files(&self.connection, terminal, &path) {
                        menu.add("Open in Files", Offer::Said(terminal, Hit::InFiles(path.clone(), line)));
                    }
                    // What the last turn that changed it did to it.
                    if let Some((turn, n)) = self.talks.changed_last(&self.connection, terminal, &whole) {
                        menu.add("Show in Changes", Offer::Said(terminal, Hit::Act(Does::FileThere(turn, n))));
                    }
                    if !self.connection.remote() && whole.starts_with('/') {
                        menu.add(super::menu::REVEAL, Offer::ShowFile(whole.clone()));
                    }
                    menu.rule();
                    let short = self.talks.path_within(&self.connection, terminal, &whole);
                    menu.add("Copy Path", Offer::Copy(whole));
                    if let Some(short) = short {
                        menu.add("Copy Relative Path", Offer::Copy(short));
                    }
                }
            }
            Some(hit) if pulls::of(&hit).is_some() => {
                let url = pulls::of(&hit).unwrap_or_default();
                menu.add("Open Pull Request", Offer::Said(terminal, pulls::press(url, pulls::Does::Open)));
                for (words, does) in self.talks.ways_of(&self.connection, terminal, url) {
                    menu.add(words, Offer::Said(terminal, pulls::press(url, does)));
                }
                menu.rule();
                self.link_items(&mut menu, terminal, url.to_owned());
                self.keeps_item(&mut menu, terminal, url);
            }
            // A file under a turn: what a press does, the file as it is now,
            // and what the turn changed in it where all of that is read.
            Some(Hit::Act(Does::File(turn, n) | Does::FileThere(turn, n))) => {
                if let Some((path, there)) = self.talks.file_of_turn(&self.connection, terminal, &turn, n) {
                    if there && let Some((whole, opens)) = self.talks.file_named(&self.connection, terminal, &path) {
                        if opens {
                            menu.add("Open File", Offer::Said(terminal, Hit::File(path.clone(), 1)));
                        }
                        if self.talks.opens_in_files(&self.connection, terminal, &path) {
                            menu.add("Open in Files", Offer::Said(terminal, Hit::InFiles(path, 1)));
                        }
                        menu.add("Copy Path", Offer::Copy(whole));
                    }
                    menu.add("Show in Changes", Offer::Said(terminal, Hit::Act(Does::FileThere(turn, n))));
                }
            }
            Some(Hit::Load(address)) => {
                menu.add("Load Image", Offer::Said(terminal, Hit::Load(address.clone())));
                self.link_items(&mut menu, terminal, address);
            }
            // A film or a sound: elsewhere, and where its file is.
            Some(Hit::Film(id, n, _)) => {
                menu.add("Open in Player", Offer::Said(terminal, Hit::Film(id.clone(), n, Part::Open)));
                if let Some(path) = self.talks.film_at(&self.connection, terminal, &id, n) {
                    if !self.connection.remote() {
                        menu.add(super::menu::REVEAL, Offer::ShowFile(path.clone()));
                    }
                    menu.rule();
                    let short = self.talks.path_within(&self.connection, terminal, &path);
                    menu.add("Copy Path", Offer::Copy(path));
                    if let Some(short) = short {
                        menu.add("Copy Relative Path", Offer::Copy(short));
                    }
                }
            }
            Some(Hit::Picture(id, n)) => {
                for (words, key) in self.talks.picture_offers(&self.connection, terminal, &id, n) {
                    menu.add(words, Offer::Pick(terminal, key));
                }
            }
            _ => {}
        }
        if let Some(message) = item.and_then(|item| self.talks.message(&self.connection, terminal, item)) {
            menu.rule();
            if let Some((words, key)) = self.talks.quote_of(&self.connection, terminal, &message.item) {
                menu.add(words, Offer::Pick(terminal, key));
            }
            self.message_items(&mut menu, terminal, &message);
        }
        if let Some((kind, what)) = item.and_then(|item| self.talks.kind_of(&self.connection, terminal, item)) {
            if let Some(what) = what {
                menu.add("Copy", Offer::Copy(what));
            }
            menu.rule();
            menu.add(format!("Hide {} in Chats", kind.name()), Offer::Setting("chat-hides", self.settings.hides.turned(kind).value()));
        }
        self.offer_at(view, menu, None);
    }

    /// Whether the pull request at `url` is one of the chat's, to be changed.
    fn keeps_item(&self, menu: &mut Menu, terminal: u32, url: &str) {
        if let Some((words, does)) = self.talks.keeps(&self.connection, terminal, url) {
            menu.add(words, Offer::Said(terminal, pulls::press(url, does)));
        }
    }

    fn message_items(&self, menu: &mut Menu, terminal: u32, message: &Message) {
        for action in &message.actions {
            menu.add(action.title(), Offer::Message(terminal, message.item.clone(), action.id.clone()));
        }
        let has = !message.words.trim().is_empty();
        if has && message.of != Of::Note {
            menu.rule();
            menu.add("New Work with This…", Offer::Message(terminal, message.item.clone(), NEW_WORK.into()));
        }
        if message.of == Of::Said && self.repeats(message) {
            menu.add("Repeat This…", Offer::Message(terminal, message.item.clone(), REPEAT.into()));
        }
        if message.of == Of::Said && has && message.words.chars().count() <= crate::app::new_workspace::linked::MOST {
            menu.add("Copy as a Link", Offer::Message(terminal, message.item.clone(), LINK.into()));
        }
        if message.of == Of::Answer && let Some(title) = self.reads_item(terminal, &message.item) {
            menu.add(title, Offer::Message(terminal, message.item.clone(), super::aloud::ALOUD.into()));
        }
    }

    /// What came of saving a plan in the project (0.53).
    pub(super) fn plan_file(&mut self, view: View, terminal: u32, came: PlanFile) {
        match came {
            PlanFile::Saved(name, folder) => self.toast(view, Some(crate::app::icons::Icon::File), format!("Saved as {name} in {folder}."), None),
            PlanFile::Failed(why) => self.toast_failed(view, why),
            PlanFile::There { item, name, folder } => {
                let words = Words { card: "plan question", cancel: "cancel", accept: "replace" };
                let line = format!("There is a {name} in {folder} already, with something else in it. The plan takes its place, and what it says now is gone.");
                let mut question = Question::new(words, format!("Replace {name}?"), vec![(Tone::Plain, line)], "Replace");
                question.hesitate();
                self.set_aside();
                self.ask(view, super::confirm::Matter::PlanOver { route: self.connection.clone(), terminal, item }, question);
                self.place();
            }
        }
        view.request_frame();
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
            super::aloud::ALOUD => self.read_item(view, terminal, item),
            NEW_WORK => self.new_work_with(view, terminal, item),
            LINK => self.copy_as_link(view, terminal, item),
            // The row's own: as a press on it, and what that asks of the
            // window. Its actions ask nothing else of it.
            _ => {
                for want in self.talks.press_on(&route, terminal, item, action) {
                    match want {
                        Want::Clipboard(text) => {
                            let _ = view.set_pasteboard_text(&text);
                        }
                        Want::Words(copied) => {
                            let _ = copied.put(view);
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
