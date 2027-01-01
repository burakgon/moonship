//! A conversation that goes on in its Terminal, as the agent's own program
//! there is asked to show another one (`host::opening`): gone back to before
//! a message, that undone, or a new one. Nothing of it is kept here: what
//! comes back is read anew from the agent's own record, by the driver. Here
//! is what the chat shows of it, and what becomes of a message sent
//! meanwhile, in any chat whose files are taken back too.

use super::back::{Back, Files, sent};
use super::*;
use crate::chat::checkpoint::Restored;
use crate::chat::drive::open::{self, Refusal};

/// Why a message sent while the conversation was to change did not go: it
/// was meant for what was to come, not for what stayed.
pub const STAYED: &str = "The conversation stayed as it was, so this was not sent.";

/// What waited its turn as another conversation was asked for: its ids, and
/// why it was held.
#[derive(Debug, Default)]
pub(super) struct Waited {
    ids: Vec<String>,
    held: Option<String>,
}

impl Talk {
    /// Whether the Terminal's program can be asked for another conversation
    /// now: nothing asks, runs or is on its way to it.
    pub fn at_rest(&self) -> Result<(), Refusal> {
        let phase = self.told.str("phase");
        if !self.asks().is_empty() || phase == Some("asking") {
            return Err(open::asks());
        }
        let on_its_way = |e: &Entry| e.kind == "user" && e.item.as_ref().and_then(|i| i.str("state")) == Some("sending");
        if self.running.is_some() || matches!(phase, Some("working" | "compacting")) || self.entries.iter().any(on_its_way) {
            return Err(open::works());
        }
        Ok(())
    }

    /// It is asked for another conversation: a message sent from now on
    /// waits as one on its way, for the conversation that comes. One that
    /// waits its turn already goes on waiting, whatever comes.
    pub fn changes(&mut self) {
        self.changing = Some(Waited { ids: self.queue(), held: self.held.clone() });
        self.gate = true;
    }

    /// It is over. A message sent meanwhile goes to the conversation that
    /// came, whose going back it makes final; where that did not come it was
    /// not what the message was meant for, which is not sent and says why
    /// (`Err`). What waited before waits on, and where nothing came for the
    /// reason it did. Whether one is to go now.
    pub fn changed(&mut self, came: Result<(), &str>) -> bool {
        let before = self.changing.take().unwrap_or_default();
        self.gate = false;
        let since: Vec<String> = self.queue().into_iter().filter(|id| !before.ids.contains(id)).collect();
        let Err(why) = came else {
            if self.gated.is_some() || !since.is_empty() {
                self.settle_back();
            }
            return self.gated.is_some();
        };
        // One of those sent now meanwhile waits again.
        let goes = self.gated.take().and_then(|item| item.str("id").map(str::to_owned));
        let (again, sent): (Vec<String>, Vec<String>) = goes.into_iter().partition(|id| before.ids.contains(id));
        for id in &again {
            self.user_state(id, "waiting", None);
        }
        for id in sent.iter().chain(&since) {
            self.user_state(id, "failed", Some(why));
        }
        self.held = before.held;
        false
    }

    /// The program ends with a message still waiting for it.
    pub fn not_changed(&mut self) {
        self.anew_stays(false);
        if self.changing.is_some() {
            self.changed(Err(STAYED));
        }
    }

    /// It went back to before the message of `back`: that and what came
    /// since goes, as far as the driver did not say so already, and a note
    /// has Undo. The answer: the words and files of the message, for the
    /// field of conversation `session`, which the Terminal shows now.
    pub fn went_there(&mut self, back: &Back, files: Option<&Files>, session: &str) -> J {
        self.remove(&back.gone);
        self.note_of_back(&back.message, files);
        self.goes_first = true;
        J::obj().with("text", back.message.str("text").unwrap_or_default()).with("files", J::Arr(back.message.arr("files").to_vec())).with("session", session)
    }

    /// The note of a going back to before `message` that Undo undoes, and
    /// what is kept of it until a message goes.
    pub fn note_of_back(&mut self, message: &J, files: Option<&Files>) {
        let record = self.back_record(message, files);
        self.put_back_note(&record);
        self.set_head("rewound", record);
    }

    /// The going back was undone there: its note goes, and what the files'
    /// part of it left is said.
    pub fn undid_there(&mut self, files: Option<&Restored>) {
        if let Some(note) = self.rewound().and_then(|r| r.str("note")).map(str::to_owned) {
            self.remove(&[note]);
        }
        self.set_head("rewound", J::Null);
        self.undone(files);
    }

    /// The Terminal shows conversation `session` from here on, which is not
    /// a part of what stands before it: a message there is not gone back to.
    /// `known` is whether that was there before, as one chosen in the
    /// Terminal. The message it was asked for with, if it was with one,
    /// stands under its line already: that one's id.
    pub fn another_began(&mut self, session: &str, known: bool) -> Option<String> {
        let (message, at) = self.anew_came().unzip();
        if at.is_none() {
            // An id that begins with its time is told from another by its end.
            let timed = session.as_bytes().get(14) == Some(&b'7');
            let part = if timed { session.rsplit('-').next() } else { session.get(..8) };
            let id = format!("note-{}", part.unwrap_or(session));
            if !self.ids.contains_key(&id) {
                let of = if known { OTHER } else { NEW };
                self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("of", of).with("text", BEGAN));
            }
        }
        self.settle_back();
        self.goes_by_none();
        self.secrets_end();
        self.pages_end();
        self.sign_in_over();
        self.draft_goes_on();
        self.since = at.unwrap_or(self.next_at);
        if let Some(times) = self.times.as_mut() {
            times.gone(&[]);
        }
        message
    }

    /// Whether a message went after the note of the going back that waits,
    /// from here or typed in the Terminal: nothing is undone any more.
    pub fn followed(&self) -> bool {
        let note = self.rewound().and_then(|r| self.ids.get(r.str("note")?)).map(|&k| self.entries[k].at);
        note.is_some_and(|at| self.entries.iter().rev().take_while(|e| e.at > at).any(|e| self.went(e)))
    }

    /// Whether anything was said after turn `previous`, the last of the
    /// conversation as it was gone back in (none: before its first
    /// message). Not known where that turn is not here: taken as no.
    pub fn followed_by_more(&self, previous: Option<&str>) -> bool {
        let at = match previous {
            None => f64::NEG_INFINITY,
            Some(turn) => match self.ids.get(turn) {
                Some(&k) => self.entries[k].at,
                None => return false,
            },
        };
        self.entries.iter().rev().take_while(|e| e.at > at).any(|e| previous.is_none_or(|turn| e.turn.as_deref() != Some(turn)) && self.went(e))
    }

    /// Whether `entry` is a turn, or a message that went.
    fn went(&self, entry: &Entry) -> bool {
        entry.kind == "turn" || entry.kind == "user" && self.item(&entry.id).is_some_and(|item| sent(&item))
    }

    /// Says that a going back in this conversation was cut short, and what
    /// became of its files where they had gone back: `files` is what
    /// putting them back did, or why it could not.
    pub fn cut_short(&mut self, files: Option<Result<&Restored, &str>>) {
        let whole = open::CUT_SHORT.trim_end_matches('.');
        let text = match files {
            None => open::CUT_SHORT.to_owned(),
            Some(Err(why)) => format!("{whole}. Its files stay as the going back left them: {why}"),
            Some(Ok(restored)) => {
                let stayed: std::collections::BTreeSet<String> = restored.changed_since.iter().chain(&restored.kept_as_they_are).chain(&restored.failed).cloned().collect();
                let stayed: Vec<String> = stayed.into_iter().collect();
                match stayed.len() {
                    0 => format!("{whole}, and so are its files."),
                    1 => format!("{whole}, and so are its files, but for 1 that stays as it is: {}.", back::list(&stayed)),
                    n => format!("{whole}, and so are its files, but for {n} that stay as they are: {}.", back::list(&stayed)),
                }
            }
        };
        let id = format!("cut-{}", self.new_id());
        self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text));
    }

    /// What a copy of this conversation up to the end of the turn of item
    /// `at` begins with, as `up_to` reads one kept on the disk. The agent's
    /// own program in the Terminal took what was sent from here as typed:
    /// it knows none of it by the key it has here. What was chosen there is
    /// told and not kept.
    pub fn copied(&self, at: &str) -> Result<Copied, String> {
        self.whole(at)?;
        let bytes = self.journal.whole().map_err(|e| format!("That conversation could not be read ({e})."))?;
        let mut copied = back::copied(&bytes, at)?;
        copied.next = None;
        for option in self.told.arr("options") {
            let (Some(id @ ("model" | "effort")), Some(value)) = (option.str("id"), option.str("value")) else { continue };
            if !value.is_empty() && value != "default" {
                copied.head.set(id, value);
            }
        }
        // Where the agent keeps it, as its program there may elsewhere than
        // one of here, and where in that it ends now.
        if let Some(file) = self.told.get("file") {
            copied.head.set("file", file.clone());
        }
        Ok(copied)
    }

    /// Whether the turn of item `at` is over: what is still written of an
    /// open one is not kept yet.
    pub fn whole(&self, at: &str) -> Result<(), String> {
        let of = self.ids.get(at).map(|&k| self.entries[k].turn.as_deref().unwrap_or(at));
        if of.is_some() && of == self.running.as_deref() { Err(back::NOT_WHOLE.into()) } else { Ok(()) }
    }

    /// A part of that for the program of the chat that begins as it: the
    /// items from number `from` on, about a megabyte of them, and with the
    /// last what else a copy is (`Copied::rest`).
    pub fn copy_part(&mut self, at: &str, from: usize) -> Result<J, String> {
        let copied = match self.copying.take().filter(|(of, _)| from > 0 && of == at) {
            Some((_, copied)) => copied,
            None => self.copied(at)?,
        };
        let (mut items, mut bytes) = (Vec::new(), 0);
        for item in copied.items.iter().skip(from) {
            let item = bounded(item.clone(), ITEM_BYTES);
            let size = item.text().len();
            if !items.is_empty() && bytes + size > PAGE_BYTES {
                break;
            }
            bytes += size;
            items.push(item);
        }
        let whole = from + items.len() >= copied.items.len();
        let part = J::obj().with("items", J::Arr(items));
        if whole {
            return Ok(part.with("copy", copied.rest()));
        }
        self.copying = Some((at.to_owned(), copied));
        Ok(part)
    }
}
