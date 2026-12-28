//! Where a person left off in a chat: a line, "New", over what was said while
//! another program's window was in front or the chat was not in sight. It
//! stays as they look away again, and goes as they write or answer.

use super::feed::{Body, Built, Row};
use super::model::{Conversation, Item};
use super::reading::says;
use super::view::Talk;
use crate::settings::Opens;
use std::hash::{DefaultHasher, Hash, Hasher};

/// How high the line is, and how far what is over and under it is from it.
const HIGH: f64 = 20.;
const APART: f64 = 10.;

/// By how many of the last messages and answers a place is found again once
/// the chat's program counts its items anew.
const KNOWN_BY: usize = 3;

/// The last words seen in a chat, and how long they were then.
#[derive(Debug, Clone)]
struct Place {
    id: String,
    long: usize,
    /// What the last few messages and answers up to there say.
    said: Vec<u64>,
    /// The person's messages that waited then: they go by themselves, and
    /// are no words that come later.
    waited: Vec<String>,
    /// The first item of those it is not among: only older ones have it.
    missed: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct LeftOff {
    looks: bool,
    /// The last words seen, from when somebody looked away on.
    left: Option<Place>,
    /// Somebody looks again, and what came meanwhile is not looked at yet.
    back: bool,
    /// Its line was closed or lost: what came is known once it is ready.
    waits: bool,
    /// The words the line stands after.
    after: Option<Place>,
    /// The chat is in sight, whichever window is in front.
    sight: bool,
    /// Where it is to stand, as it was opened just now.
    opens: Option<Opens>,
}

impl LeftOff {
    /// Its line opens anew, or is lost: until it is ready it is not known
    /// what came.
    pub fn waits(&mut self) {
        self.waits = true;
    }

    pub fn ready(&mut self) {
        self.waits = false;
    }
}

/// A message of the person's own, wherever they wrote it.
fn theirs(item: &Item) -> bool {
    item.kind == "user" && item.j.get("task").is_none() && matches!(item.str("by"), "" | "Terminal")
}

/// The same, once it stands in the conversation.
fn own(item: &Item) -> bool {
    theirs(item) && says(item)
}

/// One that waits to go or to be read: it moves on, to after what is said
/// meanwhile.
fn waits(item: &Item) -> bool {
    theirs(item) && (item.str("state") == "waiting" || item.j.flag("unread"))
}

fn waiting(items: &[Item]) -> impl Iterator<Item = String> {
    items.iter().filter(|item| waits(item)).map(|item| item.id.clone())
}

/// The messages and answers among `items`, by where each is and what it says.
fn spoken(items: &[Item]) -> impl DoubleEndedIterator<Item = (usize, u64)> {
    let print = |item: &Item| {
        let mut print = DefaultHasher::new();
        (&item.kind, item.str("text").trim_start().chars().take(200).collect::<String>()).hash(&mut print);
        print.finish()
    };
    items.iter().enumerate().filter(|(_, item)| item.kind != "note" && says(item)).map(move |(at, item)| (at, print(item)))
}

impl Place {
    fn at(items: &[Item], at: usize) -> Place {
        let mut said: Vec<u64> = spoken(&items[..=at]).rev().take(KNOWN_BY).map(|(_, print)| print).collect();
        said.reverse();
        Place { id: items[at].id.clone(), long: items[at].str("text").len(), said, waited: waiting(items).collect(), missed: None }
    }

    /// Where the last words of a chat are.
    fn last(items: &[Item]) -> Option<Place> {
        Some(Place::at(items, items.iter().rposition(|item| says(item) && !waits(item))?))
    }

    /// Where it is among `items` now; nowhere where it is older than those.
    fn find(&self, items: &[Item]) -> Option<usize> {
        if let Some(at) = items.iter().rposition(|item| item.id == self.id) {
            return Some(at);
        }
        let said: Vec<(usize, u64)> = spoken(items).collect();
        (1..=said.len()).rev().find_map(|n| {
            let alike = said[..n].iter().rev().zip(self.said.iter().rev()).take_while(|((_, now), then)| now == *then).count();
            (alike > 0 && alike == self.said.len() || alike > 1 && alike == n).then(|| said[n - 1].0)
        })
    }

    /// The same, without going through all of them each time: once it is
    /// found by what was said there it is known by its item again.
    fn found(&mut self, conv: &Conversation) -> Option<usize> {
        let first = conv.items.first().map(|item| &item.id);
        if let Some(at) = conv.index_of(&self.id) {
            return Some(at);
        }
        if self.missed.as_ref() == first {
            return None;
        }
        let at = self.find(&conv.items);
        match at {
            Some(at) => self.id.clone_from(&conv.items[at].id),
            None => self.missed = first.filter(|_| conv.ready).cloned(),
        }
        at
    }

    /// Whether the person wrote `item` since.
    fn wrote(&self, item: &Item) -> bool {
        own(item) && !self.waited.contains(&item.id)
    }

    /// Whether its words went on since.
    fn grew(&self, item: &Item) -> bool {
        item.id == self.id && item.str("text").len() > self.long
    }

    /// The words the line stands after, for one who saw all up to here: these,
    /// or those they wrote elsewhere since. None where nobody said more.
    fn seen(mut self, items: &[Item]) -> Option<Place> {
        let (here, own_last) = (self.find(items), items.iter().rposition(|item| self.wrote(item)));
        self.waited.extend(waiting(items));
        // Older than all that is held: a page may bring it yet.
        let Some(at) = here.max(own_last) else { return items.iter().any(says).then_some(self) };
        if here == Some(at) && self.grew(&items[at]) {
            return Some(self);
        }
        items[at + 1..].iter().any(|item| says(item) && !own(item)).then(|| Place { waited: self.waited, ..Place::at(items, at) })
    }

    /// The row the line stands over: the first after these words and what is
    /// under them, over the turn's own line where they folded into it. No
    /// message of the person's own is new to them.
    fn over(&self, conv: &Conversation, built: &Built) -> Option<usize> {
        let known = conv.index_of(&self.id).or_else(|| self.missed.is_none().then(|| self.find(&conv.items))?);
        let item = &conv.items[known?];
        // None of its rows is over what it is in.
        let begins = built.row_of(conv, item);
        let rows = &built.rows[begins..];
        let of = |row: &Row| conv.get(&row.id);
        let first = rows.iter().position(|row| row.id == item.id);
        if first.is_some() && self.grew(item) {
            return first.map(|first| begins + first);
        }
        let under = |row: &Row| matches!(row.body, Body::Foot { .. } | Body::Summary { .. } | Body::Named { .. } | Body::Becomes { .. } | Body::Ran { .. } | Body::WhatRan { .. } | Body::Pulls { .. });
        let from = match rows.iter().rposition(|row| row.id == item.id) {
            Some(last) => last + 1,
            None => {
                let folds = |row: &Row| row.part == 0 && item.turn.as_ref() == Some(&row.id);
                rows.iter().position(folds).or_else(|| rows.iter().position(|row| of(row).is_some_and(|of| of.at > item.at)))?
            }
        };
        (from..rows.len()).find(|&at| !under(&rows[at]) && !of(&rows[at]).is_some_and(own)).map(|at| begins + at)
    }

    /// Puts the line among the rows of a column `width` wide.
    fn mark(&self, conv: &Conversation, built: &mut Built, width: f64) {
        let Some(at) = self.over(conv, built) else { return };
        let y = match built.rows[..at].last() {
            Some(over) => over.y + over.height + APART,
            None => built.rows[at].y,
        };
        let down = y + HIGH + APART - built.rows[at].y;
        for row in &mut built.rows[at..] {
            row.y += down;
        }
        built.height += down;
        built.line = Some((at, down));
        built.rows.insert(at, Row { id: "new".into(), part: 0, y, height: HIGH, x: 0., width, body: Body::New, act: None, lay: None });
    }
}

impl Talk {
    /// Whether somebody looks at the chat: it is in sight in the window in
    /// front. Whether to draw it anew.
    pub fn looked_at(&mut self, looks: bool) -> bool {
        if std::mem::replace(&mut self.left_off.looks, looks) == looks {
            return false;
        }
        if looks {
            self.left_off.back = true;
            return self.came_back();
        }
        // Gone again before it was known what came: it is new still.
        if !std::mem::take(&mut self.left_off.back) {
            self.left_off.left = Place::last(&self.conv.items);
        }
        false
    }

    /// Whether the chat is in sight. One that is opened stands where its
    /// person set chats to open, unless they left it further up: there it is
    /// as they left it.
    pub fn comes_to_sight(&mut self, is: bool, opens: Opens) {
        if std::mem::replace(&mut self.left_off.sight, is) == is {
            return;
        }
        self.left_off.opens = Some(opens).filter(|opens| is && *opens != Opens::End && self.follow);
    }

    /// Goes there, once it is known what was said in the chat. `waits` is how
    /// high what stands after the last row is.
    pub(super) fn opens_where_set(&mut self, width: f64, room: f64, waits: f64) {
        if self.left_off.opens.is_none() || !self.conv.ready || self.left_off.waits || self.left_off.back {
            return;
        }
        let opens = self.left_off.opens.take().filter(|_| self.follow);
        match opens {
            Some(Opens::Message) => self.place.rising.stands_where(&self.conv),
            Some(Opens::Unread) if self.left_off.after.is_some() => {
                let built = self.rows(width);
                let line = built.rows.iter().find(|row| matches!(row.body, Body::New)).map(|row| row.y);
                // What fits under its end is read there.
                if let Some(y) = line.filter(|y| built.height + waits - y > room) {
                    self.show_at(y);
                }
            }
            _ => {}
        }
    }

    /// Finds what was said while nobody looked, once that is known. Where
    /// nothing was, a line from before stays.
    pub(super) fn came_back(&mut self) -> bool {
        // Written or answered elsewhere, in its Terminal or on a phone.
        let conv = &self.conv;
        let answered = |after: &mut Place| after.found(conv).is_some_and(|at| conv.items[at + 1..].iter().any(|item| after.wrote(item)));
        let mut changed = self.left_off.looks && self.left_off.after.as_mut().is_some_and(answered);
        if changed {
            self.left_off.after = None;
        }
        if self.left_off.back && !self.left_off.waits && self.conv.ready {
            self.left_off.back = false;
            if let Some(after) = self.left_off.left.take().and_then(|left| left.seen(&self.conv.items)) {
                self.left_off.after = Some(after);
                changed = true;
            }
        }
        self.opened.rev += u64::from(changed);
        changed
    }

    /// The person wrote or answered: they have read what is there.
    pub(super) fn has_read(&mut self) {
        self.opened.rev += u64::from(self.left_off.after.take().is_some());
    }

    /// The line stands in `built`, where somebody left off.
    pub(super) fn mark_new(&self, built: &mut Built, width: f64) {
        if let Some(after) = &self.left_off.after {
            after.mark(&self.conv, built, width);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::feed::{Act, Cache, Opened, build, words};
    use super::*;
    use crate::chat::js::J;

    fn told(conv: &mut Conversation, items: &str) {
        conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{items}]}}"#)).unwrap());
    }

    /// The rows as a person reads them, with the line after `place`.
    fn rows(conv: &Conversation, opened: &Opened, place: &Place) -> Vec<String> {
        let mut built = build(conv, &mut Cache::default(), opened, 600., 0.);
        place.mark(conv, &mut built, 600.);
        let apart = built.rows.windows(2).all(|two| two[0].y == two[1].y || two[0].y + two[0].height <= two[1].y);
        assert!(apart && built.rows.last().is_some_and(|row| row.y + row.height == built.height));
        built.rows.iter().filter(|row| !matches!(row.body, Body::Foot { .. })).map(words).collect()
    }

    const FIRST: &str = r#"{"id":"u","kind":"user","at":1,"text":"Mend it","state":"sent"},{"id":"t","kind":"turn","at":2,"began":0},{"id":"a","kind":"text","turn":"t","at":3,"text":"I look."},{"id":"s","kind":"step","turn":"t","at":4,"verb":"read","title":"Read","what":"a.rs","state":"done"}"#;

    #[test]
    fn a_line_stands_over_what_was_said_while_nobody_looked() {
        let mut conv = Conversation::default();
        told(&mut conv, FIRST);
        let left = Place::last(&conv.items).unwrap();
        // A step more is no news.
        told(&mut conv, r#"{"id":"s2","kind":"step","turn":"t","at":5,"verb":"read","title":"Read","what":"b.rs","state":"done"}"#);
        assert!(left.clone().seen(&conv.items).is_none());
        told(&mut conv, r#"{"id":"b","kind":"text","turn":"t","at":6,"text":"Found it."}"#);
        let after = left.clone().seen(&conv.items).unwrap();
        assert_eq!(rows(&conv, &Opened::default(), &after), ["Mend it", "I look.", "New", "Read 2 files", "Found it."]);
        // The turn ends, and what was seen folds into its line: it is over
        // that. Opened, it is where it was.
        told(&mut conv, r#"{"id":"t","kind":"turn","at":2,"began":0,"ms":60000,"end":"done"}"#);
        assert_eq!(rows(&conv, &Opened::default(), &after), ["Mend it", "New", "Worked for 1 m · 2 steps", "Found it."]);
        let mut opened = Opened::default();
        opened.toggle(&Act::Turn("t".into()));
        assert_eq!(rows(&conv, &opened, &after), ["Mend it", "Worked for 1 m · 2 steps", "I look.", "New", "Read a.rs", "Read b.rs", "Found it."]);
        // What the person wrote on a phone is not new to them, nor is what
        // stands before it.
        told(&mut conv, r#"{"id":"u2","kind":"user","at":7,"text":"Thanks","state":"sent"}"#);
        assert!(left.clone().seen(&conv.items).is_none());
        told(&mut conv, r#"{"id":"c","kind":"text","at":8,"text":"Gladly."}"#);
        assert_eq!(rows(&conv, &Opened::default(), &left.seen(&conv.items).unwrap()).last_chunk::<3>().unwrap(), &["Thanks", "New", "Gladly."]);
    }

    /// A message that waited as they looked away goes by itself, after the
    /// answer that came meanwhile: that is new all the same, also once
    /// another goes while the line stands.
    #[test]
    fn a_message_that_waited_and_went_hides_nothing_that_was_said() {
        let mut conv = Conversation::default();
        told(&mut conv, FIRST);
        let waits = |id: &str, at: u32| format!(r#"{{"id":"{id}","kind":"user","at":{at},"text":"Then this","state":"waiting"}}"#);
        told(&mut conv, &format!("{},{}", waits("w1", 5), waits("w2", 6).replace(r#""waiting""#, r#""sending","unread":true"#)));
        let left = Place::last(&conv.items).unwrap();
        assert_eq!((left.id.as_str(), left.waited.len()), ("a", 2));
        told(&mut conv, r#"{"id":"t","kind":"turn","at":2,"began":0,"ms":60000,"end":"done"},{"id":"b","kind":"text","turn":"t","at":7,"text":"Mended."},{"id":"w1","kind":"user","at":8,"text":"Then this","state":"sent"}"#);
        let after = left.seen(&conv.items).unwrap();
        assert_eq!(rows(&conv, &Opened::default(), &after)[..3], ["Mend it", "New", "Worked for 1 m · 1 step"]);
        told(&mut conv, r#"{"id":"w2","kind":"user","at":9,"text":"Then this","state":"sent"}"#);
        assert!(!conv.items.iter().any(|item| after.wrote(item) && item.id != "u"));
        // One they wrote elsewhere since says that they have read it.
        told(&mut conv, r#"{"id":"u3","kind":"user","at":10,"text":"Thanks","state":"sent"}"#);
        assert!(conv.items.iter().any(|item| after.wrote(item) && item.id == "u3"));
    }

    /// One that streams on, and a program that counts its items anew.
    #[test]
    fn words_that_went_on_are_new_and_a_place_is_found_by_what_was_said_there() {
        let mut conv = Conversation::default();
        told(&mut conv, FIRST);
        let left = Place::last(&conv.items).unwrap();
        told(&mut conv, r#"{"id":"a","kind":"text","turn":"t","at":3,"text":"I look. It is"}"#);
        let after = left.clone().seen(&conv.items).unwrap();
        assert_eq!(rows(&conv, &Opened::default(), &after)[..3], ["Mend it", "New", "I look. It is"]);

        let again = FIRST.replace(r#"{"id":""#, r#"{"id":"2-"#).replace(r#""turn":""#, r#""turn":"2-"#);
        let mut conv = Conversation::default();
        // Only its last items at first: the place is not among them yet.
        let more = r#"{"id":"2-b","kind":"text","turn":"2-t","at":6,"text":"Found it."},{"id":"2-c","kind":"text","turn":"2-t","at":7,"text":"Mended."}"#;
        told(&mut conv, more);
        let after = left.clone().seen(&conv.items).unwrap();
        assert_eq!(rows(&conv, &Opened::default(), &after), ["Found it.", "Mended."]);
        told(&mut conv, &again);
        assert_eq!(rows(&conv, &Opened::default(), &after), ["Mend it", "I look.", "New", "Read a.rs", "Found it.", "Mended."]);
        assert_eq!(rows(&conv, &Opened::default(), &left.seen(&conv.items).unwrap())[2], "New");
    }
}
