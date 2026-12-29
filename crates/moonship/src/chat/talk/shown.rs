//! An answer that shows pictures has them with it (0.52): from the moment
//! each is written to its end, so that a client keeps its room as the answer
//! goes on; and once it is whole also those that it names in other words. One
//! that is not there is looked for again as the turn ends: an agent says at
//! times what it makes next.

use super::*;
use crate::chat::pictures::written::{self, Said, Told};

/// How lately an answer was given whose pictures are copied: its agent may
/// write the next over them.
const LATELY: f64 = 30_000.0;

fn lately(when: Option<f64>) -> bool {
    when.is_some_and(|when| js::now_ms() - when < LATELY)
}

impl Talk {
    /// Gives an answer the pictures that it shows and names.
    pub(super) fn shows(&mut self, item: J) -> J {
        let fresh = item.flag("open") || lately(item.num(now::WROTE));
        self.shows_from(item, fresh)
    }

    fn shows_from(&mut self, mut item: J, fresh: bool) -> J {
        let own = item.remove("pictures");
        let (open, text) = (item.flag("open"), item.str("text").unwrap_or_default());
        let (true, Some(id)) = (written::begins(text.as_bytes()) || !open && text.contains('/'), item.str("id").map(str::to_owned)) else { return item };
        let mark: [u8; 8] = crate::sys::sha256(text.as_bytes())[..8].try_into().unwrap_or_default();
        // Of one that goes on nothing is looked for but what it shows.
        let mark = if open { mark.map(|byte| !byte) } else { mark };
        let before = match self.named.remove(&id) {
            Some((known, got)) if known == mark => {
                if let Some((_, pictures)) = &got {
                    Told::had(pictures.as_arr()).give(&mut item, false);
                }
                self.named.insert(id, (known, got));
                return item;
            }
            before => before.and_then(|(_, got)| got).map(|(_, pictures)| pictures).or(own),
        };
        let targets = written::targets(text, open);
        let from = self.said_from(&item, written::seeks(&targets));
        let named = if open { Vec::new() } else { pictures::named_in(text, &from.folder, from.home.as_deref()) };
        let mut told = written::told(targets, before.as_ref().map(J::as_arr).unwrap_or_default(), from);
        told.also(&named);
        if self.named.len() >= 512 {
            self.named.clear();
        }
        self.named.insert(id, (mark, (!told.pictures.is_empty()).then(|| (J::Null, J::Arr(told.pictures.clone())))));
        told.give(&mut item, fresh);
        item
    }

    /// Whether what is put now ends an answer that went on, and has yet to be
    /// given what it names beside the pictures it shows.
    pub(super) fn ends(&self, item: &J) -> bool {
        !item.flag("open") && item.str("id").and_then(|id| self.memory(id)).is_some_and(|was| was.flag("open"))
    }

    /// Where the files are looked for that an answer shows: it may be new,
    /// and `seeks` them where its agent worked, too.
    fn said_from(&self, item: &J, seeks: bool) -> Said {
        let at = item.str("id").and_then(|id| self.ids.get(id)).copied();
        let turn = item.str("turn").or_else(|| self.entries.get(at?)?.turn.as_deref()).or(self.running.as_deref());
        let around = seeks.then(|| (self.done_around(at.unwrap_or(self.entries.len()), turn, &mut HashMap::new()), self.journal.beside()));
        Said { folder: self.spoke_in(item).to_owned(), home: std::env::var("HOME").ok(), around }
    }

    /// Answer `id` has grown by `new` bytes: where that ended a picture, it
    /// is told with it.
    pub(super) fn grew(&mut self, id: &str, new: usize) {
        let Some(item) = self.memory(id).filter(|item| item.str("kind") == Some("text") && item.flag("open")) else { return };
        let text = item.str("text").unwrap_or_default();
        if !written::ended(text, new) || written::targets(text, true).len() <= item.arr("pictures").len() {
            return;
        }
        let mut item = item.clone();
        item.remove("pictures");
        self.put(item);
    }

    /// Looks again for the pictures that the answers of `turn`, which has
    /// ended, show and were not there.
    pub(super) fn made_since(&mut self, turn: &str) {
        let fresh = lately(self.memory(turn).and_then(|item| Some(item.num("began")? + item.num("ms")?)));
        let lacks = |entry: &&Entry| entry.kind == "text" && entry.turn.as_deref() == Some(turn) && entry.item.as_ref().is_some_and(|item| Told::lacks(item.arr("pictures")));
        let all: Vec<J> = self.entries.iter().filter(lacks).filter_map(|entry| entry.item.clone()).collect();
        let folder = self.folder().to_owned();
        let plays = |entry: &&Entry| entry.kind == "text" && entry.turn.as_deref() == Some(turn) && entry.item.as_ref().is_some_and(|item| item.get("media").is_none() && item.str("text").is_some_and(crate::chat::media::may));
        let later: Vec<J> = self.entries.iter().filter(plays).filter_map(|entry| entry.item.clone()).collect();
        for mut item in later {
            crate::chat::media::give(&mut item, &folder);
            if item.get("media").is_some() && !all.iter().any(|one| one.str("id") == item.str("id")) {
                self.put(item);
            }
        }
        for item in all {
            let was = item.get("pictures").cloned();
            if let Some((mark, _)) = item.str("id").and_then(|id| self.named.get_mut(id)) {
                *mark = Default::default();
            }
            let item = self.shows_from(item, fresh);
            if item.get("pictures") != was.as_ref() {
                self.put(item);
            }
        }
    }
}

#[cfg(test)]
mod tests;
