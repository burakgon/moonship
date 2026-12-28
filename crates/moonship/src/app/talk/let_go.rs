//! What a chat lets go of, for it to be as light however long it goes on:
//! once its end is read, what was said long ago; and out of sight all but the
//! last of it. That comes again with its pages, as somebody goes back to it.

use super::model::Item;
use super::view::{Frame, Talk};
use crate::chat::js::J;
use std::time::Duration;

/// How many items stay at least as the end is read, and as many more there
/// are before any go.
const KEPT: usize = 300;
/// How far over the view what goes ends at least, in views: a page is asked
/// for nearer than that.
const APART: f64 = 4.;
/// How long the end is read by then: somebody who only looks at it on their
/// way finds the rest where it was.
const READ: Duration = Duration::from_secs(3);
/// What stays of a chat that is out of sight, in bytes, about.
const SMALL: usize = 256 << 10;

impl Talk {
    /// Whether somebody is at something in what is held, beside reading it.
    fn in_hand(&self) -> bool {
        self.selection.is_some() || self.selecting() || self.find.is_some() || self.looking.is_some() || self.marking.is_some() || self.panel.is_some() || self.reading.bring.is_some()
    }

    /// Lets go of what lies far over the end once that is read, but for what
    /// is chosen, looked for or on its way.
    pub(super) fn lets_go(&mut self, frame: &Frame) {
        let held = self.conv.items.len();
        let asks = |(_, request): &(String, J)| matches!(request.str("do"), Some("page" | "item"));
        if held < self.kept + KEPT || !self.follow || !self.place.ended(READ) || self.in_hand() || self.asked.iter().any(asks) {
            return;
        }
        let Some((_, built)) = &self.built else { return };
        let over = self.top - APART * frame.height();
        let mut told = 0;
        let enough = |item: &Item| {
            told += 1;
            told >= KEPT && built.rows.get(built.row_of(&self.conv, item)).is_some_and(|row| row.y <= over)
        };
        let from = self.conv.kept_from(false, enough).filter(|from| *from >= KEPT);
        self.keeps_from(from);
    }

    fn keeps_from(&mut self, from: Option<usize>) {
        if let Some(from) = from {
            self.messages.let_go(&self.conv, from);
            self.conv.let_go(from);
            self.pages.places.keep(&self.conv);
        }
        self.kept = self.conv.items.len();
    }

    /// Out of sight for a while: what was said last stays, and for somebody
    /// who reads further up all from there on; and nothing of how it is drawn.
    pub fn slims(&mut self) {
        if self.in_hand() {
            return;
        }
        let in_view = |(_, built): &(_, super::feed::Built)| built.rows[built.rows.partition_point(|row| row.y + row.height <= self.top)..].iter().find_map(|row| Some(self.conv.get(&row.id)?.at));
        let seen = self.built.as_ref().filter(|_| !self.follow).and_then(in_view);
        self.leave_place();
        let mut weight = 0;
        let enough = |item: &Item| {
            weight += item.j.weight();
            seen.map_or(weight >= SMALL, |seen| item.at <= seen)
        };
        let from = self.conv.kept_from(seen.is_none(), enough);
        self.keeps_from(from);
        (self.built, self.cache) = (None, Default::default());
        self.pictures.rests();
        self.pages.places.rests();
        if self.composer.menu.is_none() {
            self.files = None;
        }
    }
}
