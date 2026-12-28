//! What reading a conversation asks of the window: the chat head's "…",
//! which holds how much of an agent's work chats show and the agent's
//! panels, and a conversation's new name.
use super::*;
use super::menu::{Menu, Offer, TalkDo};
use crate::app::talk::Read;

impl Viewer {
    /// The heads of the chats in a split, which stand as their Panes'
    /// lines: told to the Bar before it draws, so it leaves those lines to
    /// the chats and finds their crosses there. And whether the chat zoomed
    /// has a head, which says its name.
    pub(super) fn tell_chat_lines(&self, waiting: bool) {
        let Some(bar) = &self.bar else { return };
        let (talks, route, scale) = (&self.talks, &self.connection, self.glyphs.scale);
        let lines = if waiting { Vec::new() } else { talks.lines(route, bar, scale) };
        *bar.chat_lines.borrow_mut() = lines;
        let headed = |id: u32| talks.covers(route, bar, id) && talks.head_foot(route, bar, id, scale).is_some();
        bar.zoom_named.set(!waiting && bar.zoomed_pane().is_some_and(headed));
    }

    pub(super) fn reading_asks(&mut self, view: View, read: Read) {
        match read {
            Read::More(id, under) => {
                let mut menu = Menu::new();
                self.head_items(view, &mut menu, id);
                menu.end();
                self.offer_at(view, menu, Some(under));
            }
            // As T3 Code's MarkdownTable offers a table: words to paste
            // into a message, a file of values, cells of a spreadsheet.
            Read::Table(copies) => {
                let mut menu = Menu::new();
                for (name, text) in ["Copy as Markdown", "Copy as CSV", "Copy for a Spreadsheet"].into_iter().zip(copies.iter()) {
                    menu.add(name, Offer::Copy(text.clone()));
                }
                self.offer_at(view, menu, None);
            }
            // The agent's panels, from the name of the one open (parity).
            Read::Panels(id, under, panels) => {
                let mut menu = Menu::new();
                for (of, words, open) in panels {
                    menu.choose(words, open, Offer::TalkDo(id, TalkDo::Panel(of)));
                }
                self.offer_at(view, menu, Some(under));
            }
            // The name is its Terminal's: the tab, the list and the phones
            // show it too.
            Read::Rename(id, name) => {
                if self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id)) {
                    self.name_terminal(view, &self.connection.clone(), id, name);
                }
            }
        }
    }
}

impl Viewer {
    /// What the chat head's "…" offers (0.30): Find, what goes on from the
    /// chat, and what its program does to the conversation, each only
    /// where its agent can.
    fn head_items(&self, view: View, menu: &mut Menu, id: u32) {
        use crate::app::menus::Command;
        use super::menu::TalkDo;
        let route = &self.connection;
        // What has no project can go on in one.
        if self.turn_item(menu, self.connection.name(), id) {
            menu.rule();
        }
        // Find in the chat, with its key.
        menu.keyed("Find…", Offer::TalkDo(id, TalkDo::Find), Command::Find);
        if self.talks.has_answer(route, id) && !self.talks.is_side(route, id) {
            if self.talks.can(route, id, "fork") {
                menu.add("Fork from the Last Answer", Offer::Takeback(id, Command::ForkConversation));
            }
            if self.talks.can(route, id, "side") {
                menu.add("Ask on the Side", Offer::Takeback(id, Command::AskOnTheSide));
            }
            self.account_items(menu, id);
            self.computer_items(view, menu, id);
            menu.add("Continue with Another Agent…", Offer::Takeback(id, Command::ContinueConversation));
        }
        // The same conversation in the agent's own program, where it has one,
        // as the tab's menu says it.
        if let Some(bar) = &self.bar
            && self.talks.forms(route, bar, id) == Some(true)
        {
            menu.keyed("Show Terminal", Offer::Show(id, false), Command::SwitchForm);
        }
        // For another agent to read it by, as its words name it in a message.
        if let Some(bar) = &self.bar
            && bar.projects.conversations
            && self.talks.has_answer(route, id)
        {
            menu.add("Copy Link", Offer::CopyOf(route.clone(), Box::new(super::kept::Which::Open(id)), super::kept::Part::Link));
        }
        // What the agent's program does to the conversation itself.
        let (compact, clear) = (self.talks.can(route, id, "compact"), self.talks.can(route, id, "clear"));
        if compact || clear {
            menu.rule();
        }
        if compact {
            menu.add("Compact", Offer::TalkDo(id, TalkDo::Compact));
        }
        if clear {
            menu.add("New Conversation", Offer::TalkDo(id, TalkDo::Clear));
        }
        menu.rule();
        self.head_subs(menu, id);
    }

    /// The head's "…" ends with two menus beside their rows: how much of
    /// the work shows, ticked, and the agent's panels.
    fn head_subs(&self, menu: &mut Menu, id: u32) {
        let mut steps = Menu::new();
        for shows in crate::settings::Steps::ALL {
            steps.choose(shows.name(), shows == self.settings.steps, Offer::Setting("chat-steps", shows.word().into()));
        }
        menu.sub("Steps", steps);
        let panels = self.talks.panels(&self.connection, id);
        if !panels.is_empty() {
            let mut agent = Menu::new();
            for (of, words, open) in panels {
                agent.choose(words, open, Offer::TalkDo(id, TalkDo::Panel(of)));
            }
            menu.sub("Agent", agent);
        }
    }
}
