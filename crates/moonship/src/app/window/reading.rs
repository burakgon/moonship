//! What reading a conversation asks of the window: the menu of how much of
//! an agent's work chats show, and a conversation's new name.
use super::*;
use super::menu::{Menu, Offer};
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
