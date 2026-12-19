//! The Phones block of Settings › Computers and Phones, as the window keeps
//! it: read while it shows, and Revoke asked about before it is done.
use super::*;
use crate::app::question::{Question, Tone, Words};

impl Viewer {
    /// Before each frame: the paired phones read again while the list
    /// shows, and a failure to take one's access back said.
    pub(super) fn tend_phones(&mut self, view: View) {
        let Some(card) = &mut self.computers else { return };
        if let Some(why) = card.tend_phones(view) {
            self.opening_failed(view, &why);
        }
    }

    /// Revoke on a phone's row: asked first, as Direct's own window does.
    pub(super) fn ask_to_revoke(&mut self, view: View, phone: crate::phones::Paired) {
        let here = if cfg!(target_os = "linux") { "this computer" } else { "this Mac" };
        let lines = vec![
            (Tone::Plain, format!("The phone with the key {} can no longer open terminals or files on {here}.", phone.key())),
            (Tone::Plain, "If it is connected now, it is disconnected. To use it again, pair it again.".to_owned()),
        ];
        let words = Words { card: "revoke-phone card", cancel: "cancel", accept: "revoke" };
        let question = Question::new(words, "Revoke this phone's access?".to_owned(), lines, "Revoke");
        self.ask(view, confirm::Matter::RevokePhone(phone), question);
    }

    pub(super) fn phone_revoked(&mut self, view: View, phone: crate::phones::Paired) {
        if let Some(card) = &mut self.computers {
            card.revoke(view, phone);
        } else {
            // Settings went while the question stood: done all the same.
            let _ = std::thread::Builder::new().name("phones".into()).spawn(move || {
                if let Some(folder) = crate::phones::folder() {
                    let _ = crate::phones::revoke(&folder, &phone.pin);
                }
            });
        }
        view.request_frame();
    }
}
