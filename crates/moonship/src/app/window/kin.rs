//! What the window does for conversations that have to do with each other
//! (0.52): the first one of a copy, or a copy of one, comes in front, open or
//! closed; what was said in a copy goes into the first one's field; and all of
//! a conversation goes into a file.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::conversations::Conversation;
use crate::app::icons::Icon;
use crate::app::talk::kin::Other;
use crate::app::talk::{Fill, Quote};
use std::sync::Arc;

/// How long all of a conversation may take: its program is asked again for
/// each part, and gives the first up after ninety seconds.
const TAKES: Duration = Duration::from_secs(240);
/// How many the menu of the head brings back from.
const MOST: usize = 12;

/// One on its way into a file, with the line that says so.
pub(super) struct Exporting {
    route: Connection,
    terminal: u32,
    toast: u32,
    since: Instant,
}

/// The menu of those whose words go into the field of the chat of `id`.
pub(super) fn back(id: u32, others: &[Other]) -> Menu {
    let mut menu = Menu::new();
    for other in others.iter().take(MOST) {
        menu.add(other.called(), Offer::Bring(id, Some(Box::new(other.clone()))));
    }
    menu
}

impl Viewer {
    /// In the menu of a chat's head: its words to where it came from, and
    /// those of what came of it here.
    pub(super) fn kin_items(&self, menu: &mut Menu, id: u32) {
        if self.talks.brings(&self.connection, id) && self.talks.has_answer(&self.connection, id) {
            menu.add("Bring Back to the First Chat", Offer::Bring(id, None));
        }
        let came: Vec<Other> = self.talks.came(&self.connection, id).into_iter().filter(|other| other.how != "continue").collect();
        if !came.is_empty() {
            menu.sub("Bring Back", back(id, &came));
        }
    }

    /// One of these comes in front: its tab, or, closed, one where it goes on.
    pub(super) fn go_to_kin(&mut self, view: View, other: Other) {
        if other.gone || other.terminal.is_none() && other.session.is_empty() {
            self.tell_failure(view, &format!("“{}” is not kept any more.", other.called()));
            return;
        }
        let conversation = Conversation {
            title: other.called().to_owned(),
            agent: other.agent,
            id: other.session,
            folder: other.folder,
            branch: other.branch,
            used: 0,
            chat: true,
            running: false,
            terminal: other.terminal,
            listed: !other.profile.is_empty(),
            profile: other.profile,
            journal: false,
            went: None,
        };
        // A copy is a chat; what it came from goes on as agents open here.
        let chat = (!other.how.is_empty()).then_some(true);
        self.resume_conversation(view, self.connection.clone(), conversation, chat);
    }

    pub(super) fn bring_from(&mut self, view: View, id: u32, other: Option<&Other>) {
        if let Some(other) = other {
            self.toast(view, Some(Icon::Reply), format!("Bringing back what was said in “{}”…", other.called()), None);
        }
        let route = self.connection.clone();
        self.talks.bring(&route, id, other);
        view.request_frame();
    }

    /// What was said in the copy in `terminal` is here: into the field of the
    /// first one, which comes in front only where the person still is where
    /// they asked for it.
    pub(super) fn brought(&mut self, view: View, terminal: u32, chat: &str, quote: Quote) {
        let route = self.connection.clone();
        let Some(first) = self.talks.terminal_of_chat(&route, chat) else {
            self.talks.takeback_refused(&route, terminal, "The chat this came from is not open in this window. The line over the first message here leads to it.");
            return;
        };
        self.talks.fill(&route, first, Fill::quote(quote));
        if self.bar.as_ref().and_then(Bar::focus) == Some(terminal) {
            self.look_at(view, first);
        } else {
            let name = self.bar.as_ref().map(|bar| bar.name(first).into_owned()).unwrap_or_default();
            self.toast(view, Some(Icon::Reply), format!("It is in the field of “{name}”."), None);
        }
    }

    /// All of the chat of `id` as a file: asked for, and once it is here the
    /// system asks where it goes.
    pub(super) fn export_chat(&mut self, view: View, id: u32, page: bool) {
        let route = self.connection.clone();
        if !self.talks.export(&route, id, page) {
            return;
        }
        let toast = self.toast_meanwhile(view, Some(Icon::File), if page { "Making a page of the conversation…" } else { "Writing the conversation as Markdown…" }.to_owned());
        view.waker().wake_after(TAKES + Duration::from_millis(10));
        self.exporting.push(Exporting { route, terminal: id, toast, since: Instant::now() });
    }

    pub(super) fn exported(&mut self, view: View, id: u32, result: Result<(String, Arc<Vec<u8>>), String>) {
        // Given up meanwhile.
        let Some(at) = self.exporting.iter().position(|one| one.terminal == id) else { return };
        let one = self.exporting.remove(at);
        self.meanwhile_over(one.toast);
        match result {
            Ok((name, bytes)) => self.save_file(view, &name, bytes),
            Err(why) => self.tell_failure(view, &format!("The conversation was not saved. {why}")),
        }
        view.request_frame();
    }

    /// Those that come to no end, or whose chat was closed, are given up.
    pub(super) fn tend_exports(&mut self, view: View) {
        if self.exporting.is_empty() {
            return;
        }
        let mut exporting = std::mem::take(&mut self.exporting);
        let over = |one: &mut Exporting| one.since.elapsed() >= TAKES || self.bar_at(&one.route).is_some_and(|bar| !bar.has_terminal(one.terminal));
        let given_up: Vec<Exporting> = exporting.extract_if(.., over).collect();
        self.exporting = exporting;
        for one in given_up {
            self.meanwhile_over(one.toast);
            self.talks.export_over(&one.route, one.terminal);
            if one.since.elapsed() >= TAKES {
                self.tell_failure(view, "The conversation was not saved: it took too long.");
            }
        }
    }
}
