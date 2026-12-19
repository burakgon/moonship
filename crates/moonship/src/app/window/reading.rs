//! What reading a conversation asks of the window: the menu of how much of
//! an agent's work chats show, and a conversation's new name.
use super::*;
use super::menu::{Menu, Offer, TalkDo};
use crate::app::talk::Read;

impl Viewer {
    pub(super) fn reading_asks(&mut self, view: View, read: Read) {
        match read {
            Read::Steps(under) => {
                let mut menu = Menu::new();
                for steps in crate::settings::Steps::ALL {
                    menu.choose(steps.name(), steps == self.settings.steps, Offer::Setting("chat-steps", steps.word().into()));
                }
                self.offer_at(view, menu, Some(under));
            }
            Read::More(id, under) => {
                let mut menu = Menu::new();
                self.head_items(&mut menu, id);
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
            // The agent's panels the line folded into More (parity, 0.30).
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
    }
}
