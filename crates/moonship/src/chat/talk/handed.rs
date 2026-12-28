//! What is made of all of this conversation at once (0.52): the brief that
//! another agent gets of it, or the conversation that it began from, and the
//! file that a person keeps of it. Each is made of what was written down until
//! then, off the program's loop, and answers its request later.

use super::*;
use crate::chat::whole::Whole;
use crate::chat::{brief, export, kin};

/// How long a brief may take: that of a long conversation in a Terminal is read
/// there from its beginning first.
const LONG: Duration = Duration::from_secs(60);

impl Talk {
    /// What reads all of it, wherever it is called.
    fn all_of_it(&self) -> impl FnOnce() -> Result<Whole, String> + Send + use<> {
        let (kept, pictures) = (self.journal.so_far(), self.pictures.apart());
        move || Whole::of(kept.map_err(|e| format!("This conversation could not be read ({e})."))?, pictures)
    }

    /// `{"do":"brief"}`: of all of it, or `since` it began as a copy of another;
    /// or `of` one that began from it, which may be closed.
    pub(super) fn brief(&mut self, key: &str, request: &J) {
        if self.later.waits(key) {
            return;
        }
        let since = request.flag("since");
        let whole = self.all_of_it();
        let other = request.str("of").filter(|of| *of != self.chat).map(|chat| (self.kin_of(), chat.to_owned()));
        self.later.long("brief", key, LONG, move || {
            let whole = match other {
                Some((of, chat)) => Whole::at(&kin::one(&of, &chat).ok_or("That conversation is not there any more.")?)?,
                None => whole()?,
            };
            brief::told(&whole, since)
        });
    }

    /// `{"do":"export"}`: a part of the file, now or later.
    pub(super) fn export(&mut self, key: &str, request: &J) -> Option<Result<J, String>> {
        if self.later.waits(key) {
            return None;
        }
        let whole = self.all_of_it();
        export::ask(&mut self.later, key, request, whole)
    }
}
