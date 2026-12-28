//! What this conversation has to do with others (0.52), as its program tells
//! it: all of it as a client asks (`chat::kin`), and unasked in the STATE only
//! how many came from it and that something of them changed, so that whoever
//! shows them asks again then and not before. One that came from another says
//! to that, where it is open, that it is there, what it is called and that it
//! ends.

use super::*;
use crate::chat::kin::{self, Of};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Debug, Default)]
pub(super) struct Kin {
    /// The conversation of its agent's for which it was looked: another may go
    /// on in this chat. None while nobody was here to see it.
    of: Option<String>,
    looking: Option<Receiver<J>>,
    /// Something was heard since that look began: of one that ends, which.
    again: Option<Option<String>>,
    /// How many came from it, by how they did.
    came: J,
    changes: u64,
    /// The name that the conversation this came from was told last.
    told: Option<String>,
}

/// How long the conversation this came from may take to hear that this ends.
const HEARS: Duration = Duration::from_millis(400);

impl Talk {
    pub(super) fn kin_of(&self) -> Of {
        let said = |key: &str| self.head.str(key).unwrap_or_default().to_owned();
        Of { chat: self.chat.clone(), agent: said("agent"), session: said("session"), from: self.head.get("from").filter(|from| matches!(from, J::Obj(_))).cloned() }
    }

    /// `kin`, answered later by its `key`.
    pub(super) fn kin(&mut self, key: &str) {
        if !self.later.waits(key) {
            let of = self.kin_of();
            self.later.job("kin", key, false, move || Ok(kin::told(&of)));
        }
    }

    /// A client is here to see it: whether anything came from this conversation
    /// is looked up once.
    pub(super) fn looks_for_kin(&mut self) {
        if !self.helper && self.kin.of.is_none() {
            self.looks_again_for_kin(None);
        }
    }

    /// And anew for each other one that goes on here since.
    pub(super) fn kin_goes_on(&mut self) {
        if self.kin.of.as_deref().is_some_and(|of| of != self.head.str("session").unwrap_or_default()) {
            self.looks_again_for_kin(None);
        }
    }

    /// One that began from this says so, that it is called otherwise, or that
    /// it `ends`.
    pub(super) fn looks_again_for_kin(&mut self, ends: Option<String>) {
        // What a test has is in no folder.
        if cfg!(test) {
            return;
        }
        if self.kin.looking.is_some() {
            self.kin.again = Some(ends.or_else(|| self.kin.again.take().flatten()));
            return;
        }
        let of = self.kin_of();
        self.kin.of = Some(of.session.clone());
        let (tell, looking) = mpsc::channel();
        if std::thread::Builder::new().name("chat-kin".into()).spawn(move || tell.send(kin::counts(&of, ends.as_deref()))).is_ok() {
            self.kin.looking = Some(looking);
        }
    }

    /// What was looked up is there.
    pub(super) fn kin_tick(&mut self) {
        let Some(looking) = &self.kin.looking else { return };
        match looking.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {}
            Ok(came) => {
                self.kin.changes += u64::from([&came, &self.kin.came].iter().any(|came| !came.members().is_empty()));
                self.kin.came = came;
            }
        }
        self.kin.looking = None;
        if let Some(ends) = self.kin.again.take() {
            self.looks_again_for_kin(ends);
        }
    }

    pub(super) fn kin_wake(&self) -> Option<Instant> {
        self.kin.looking.as_ref().map(|_| Instant::now() + Duration::from_millis(20))
    }

    /// `{"side":2,"fork":1,"rev":7}`: how many came from it, by how they did,
    /// and a number that is another one whenever something of them changed.
    /// None where none did.
    pub(super) fn kin_state(&self) -> Option<J> {
        (!self.kin.came.members().is_empty()).then(|| self.kin.came.clone().with("rev", self.kin.changes))
    }

    /// The conversation that this came from, where it is one.
    fn came_from(&self) -> Option<&str> {
        self.head.get("from").and_then(|from| from.str("chat")).filter(|chat| !chat.is_empty())
    }

    /// Tells that one, as this opens and whenever it is called otherwise.
    pub(super) fn tells_kin(&mut self) {
        let title = self.head.str("title").unwrap_or_default();
        if self.kin.told.as_deref() == Some(title) {
            return;
        }
        if let Some(from) = self.came_from() {
            crate::chat::copy::tell(from, &self.chat, false);
        }
        self.kin.told = Some(title.to_owned());
    }

    /// And that it ends, as the last that its program does.
    pub fn leaves_kin(&self) {
        if let Some(told) = self.came_from().and_then(|from| crate::chat::copy::tell(from, &self.chat, true)) {
            let _ = told.recv_timeout(HEARS);
        }
    }

    /// Whether this is a side question, beside another conversation.
    fn beside_another(&self) -> bool {
        self.head.get("from").and_then(|from| from.str("as")) == Some("side")
    }

    /// The name a side question gets once something was said in it: the words
    /// that were said, of its own and not of the conversation beside it.
    pub(super) fn named_aside(&mut self) {
        if !self.beside_another() || self.head.str("title") != Some(kin::SIDE) {
            return;
        }
        let own = self.entries.iter().rposition(|entry| kin::began_at(&entry.id)).map_or(0, |at| at + 1);
        let said = self.entries[own..].iter().filter(|entry| entry.kind == "user").find_map(|entry| crate::conversations::titled(self.item(&entry.id)?.str("text")?));
        if let Some(said) = said {
            self.chosen("title", &J::Str(kin::aside(&said)));
        }
    }
}
