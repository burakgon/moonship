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
