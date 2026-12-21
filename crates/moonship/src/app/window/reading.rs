//! What reading a conversation asks of the window: the chat head's "…",
//! which holds how much of an agent's work chats show and the agent's
//! panels, and a conversation's new name.
use super::*;
use super::menu::{Menu, Offer, TalkDo};
use crate::app::talk::Read;

impl Viewer {
    pub(super) fn reading_asks(&mut self, view: View, read: Read) {
        match read {
            Read::More(id, under) => {
                let mut menu = Menu::new();
                self.head_items(&mut menu, id);
                let under = self.right_under(&menu, under);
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
                    let _ = self.requests.send((Request::Rename { id, name }, None));
                }
            }
        }
    }
}

impl Viewer {
    /// What the chat head's "…" offers (0.30): Find, what goes on from the
    /// chat, and what its program does to the conversation, each only
    /// where its agent can.
    fn head_items(&self, menu: &mut Menu, id: u32) {
        use crate::app::menus::Command;
        use super::menu::TalkDo;
        let route = &self.connection;
        // Find in the chat, with its key.
        menu.command("Find…", Offer::TalkDo(id, TalkDo::Find), "f", super::menu::COMMAND);
        if self.talks.has_answer(route, id) && !self.talks.is_side(route, id) {
            if self.talks.can(route, id, "fork") {
                menu.add("Fork from the Last Answer", Offer::Takeback(id, Command::ForkConversation));
            }
            if self.talks.can(route, id, "side") {
                menu.add("Ask on the Side", Offer::Takeback(id, Command::AskOnTheSide));
            }
            menu.add("Continue with Another Agent…", Offer::Takeback(id, Command::ContinueConversation));
        }
        // The same conversation in the agent's own program, where it has one.
        if let Some(bar) = &self.bar
            && self.talks.forms(route, bar, id) == Some(true)
        {
            menu.add("Continue in a Terminal", Offer::Show(id, false));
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

    /// Where a menu goes so that it ends where its button ends, as the
    /// chat head's "…" at the column's right end has it: the place it is
    /// put under, moved left by what the menu is wider.
    fn right_under(&self, menu: &Menu, under: Rect) -> Rect {
        let wide = crate::app::popup::Popup::new(menu.lines(), crate::app::popup::Anchor::Under(under)).lay_out(self.size, self.glyphs.scale).rect.width;
        Rect { x: under.x + under.width - wide.max(under.width), ..under }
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

impl Viewer {
    /// Where the find card of a Pane begins: at its top, or in a chat under
    /// its head, so that it never covers the head's controls.
    pub(super) fn find_at(&self, pane: &Pane) -> (usize, usize) {
        let Some(bar) = self.bar.as_ref().filter(|_| pane.talk) else { return pane.at };
        match self.talks.head_foot(&self.connection, bar, pane.id, self.glyphs.scale).and_then(|y| usize::try_from(y).ok()) {
            Some(y) if y > pane.at.1 => (pane.at.0, y),
            _ => pane.at,
        }
    }
}
