//! What waits, at the conversation's end: each message in a dashed
//! outline where it will stand once it goes, over them how many and Send
//! All Now, under the next to go what can be done with it, Send Now,
//! Edit and Don't Send, and the same beside another while the pointer is
//! over it, so that nothing moves under the pointer; a message is dragged
//! to another place, and one longer than its line opens where it stands.
//! What a Helper's opener sent it is only taken back, and
//! says what it waits for. And in the field's card, the quotes that go with
//! the next message.

use super::asking::CLICK;
use super::chips::Quote;
use super::composer::{Drag, Press};
use super::feed::line_text;
use super::text;
use super::view::{Frame, Talk};
use crate::chat::js::J;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, State},
    page,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use std::collections::HashSet;
use std::time::Instant;

/// For how long a press on Stop does nothing once it took Send's place, and
/// Esc once it closed something.
pub(super) const TURNED: std::time::Duration = std::time::Duration::from_millis(700);

/// Over the first message, its line of how many and the room under it;
/// a message's bubble, the room between two; the line of what can be done
/// with one under it, and each further line that takes; the line that says
/// how many more wait, in points.
const TOP: f64 = 22.;
const HEADER: f64 = 20.;
const HEADER_GAP: f64 = 4.;
const BUBBLE: f64 = 42.;
const GAP: f64 = 8.;
const ACTS: f64 = 38.;
const ACTS_LINE: f64 = 30.;
/// A row of the two folders of one that was written for another.
const FOLDERS: f64 = 20.;
const MORE: f64 = 28.;
/// How high what can be done with a message is, as every small button, and
/// the room between two of them, in points.
const ACT: f64 = 24.;
const ACTS_APART: f64 = 6.;
/// The line under all of them that says what they wait for, and the room
/// over it.
const ENDS: f64 = 24.;
const ENDS_GAP: f64 = 14.;
/// Said there while nothing of the queue goes for the one in the field.
const FOR_IT: &str = "Waits for the one you are changing.";
/// In a chat's `can`: all that waits can go as one message (0.51).
const TOGETHER: &str = "together";
/// A quote's chip, and the widest it is.
const QUOTE: f64 = 44.;
const QUOTE_WIDEST: f64 = 340.;

/// So many messages show unless all are asked for.
pub const FEW: usize = 3;
/// The most of its line that says what a message goes with.
const WITH_MOST: f64 = 0.45;

/// A message opened where it waits shows so many rows of its words, each so
/// high; and how wide the arrow is that opens it, with the room before it.
const ROWS: usize = 8;
const ROW: f64 = 21.;
const ARROW: f64 = 13.;
const ARROW_ROOM: f64 = 21.;

/// Where the parts of what waits were drawn, in pixels, between frames.
#[derive(Debug, Default)]
pub struct Slot {
    /// What can be pressed, within the feed.
    pub hits: Vec<(Press, Rect)>,
    /// Each message's bubble with what stands under it, by its id: the
    /// pointer over it shows what can be done with it.
    regions: Vec<(String, Rect)>,
    /// Each message's bubble, by its id, for a drag.
    bubbles: Vec<(String, Rect)>,
    /// The message the pointer is over.
    pub hover: Option<String>,
    /// When others stood there than before.
    changed: Option<Instant>,
    /// Those that show more than their first line.
    open: HashSet<String>,
    /// What a message waits for, and what all of them do, where it is said.
    whys: Vec<(String, Rect, String)>,
}

/// One message, by its id, or the place of the one being changed in the
/// field.
struct Card {
    id: Option<String>,
    words: String,
    files: (usize, usize),
    /// Who changes it elsewhere.
    by: Option<String>,
}

/// How a message stands: the rows of its words, what stands beside them, and
/// how wide it is with both.
struct Shape {
    rows: Vec<String>,
    /// What goes with it besides words, how many of each; and in words what
    /// a Helper may do with it, where that is more than answer, or the
    /// model, the effort and the permissions it goes with (0.52).
    marks: Vec<(Icon, usize)>,
    with: Option<String>,
    /// It has no words of its own.
    bare: bool,
    /// It says more than its line has room for: whether all of that shows.
    long: Option<bool>,
    wide: f64,
}

impl Shape {
    fn high(&self) -> f64 {
        BUBBLE + self.rows.len().saturating_sub(1) as f64 * ROW
    }

    fn marks_wide(&self) -> f64 {
        let marks: f64 = self.marks.iter().map(|(_, n)| 14. + 3. + text::wide(Style::Note, &n.to_string()) + 8.).sum();
        marks + self.with.as_ref().map_or(0., |with| text::wide(Style::Note, with))
    }

    /// How wide what stands beside its words is, with the room before each.
    fn beside(&self) -> f64 {
        let marks = self.marks_wide();
        (if marks > 0. { 8. + marks } else { 0. }) + if self.long.is_some() { ARROW_ROOM } else { 0. }
    }

    /// Whether `acts` have room beside it in a column `column` points wide.
    fn has_beside(&self, acts: &[&str], column: f64) -> bool {
        self.wide + 10. + acts_wide(acts) <= column
    }

    /// Whether `acts` stand under it though it is not the next to go: where
    /// it is opened to be read, and they would lie over its words.
    fn acts_under(&self, acts: &[&str], column: f64) -> bool {
        self.long == Some(true) && !self.has_beside(acts, column)
    }

    /// The room its arrow keeps from what can be done with it, where that
    /// lies over its line or comes to where the pointer pressed the arrow.
    fn arrow(&self, first: bool) -> f64 {
        if self.long.is_some() && !first { 14. + ARROW + 4. } else { 0. }
    }
}

impl Talk {
    /// How `card` stands, at most `widest` wide.
    fn shape(&self, card: &Card, widest: f64) -> Shape {
        let (files, pictures) = card.files;
        let (said, quotes) = unquoted(&card.words);
        // Quotes say where they are from, not their words, which come after
        // them.
        let marks = [(Icon::Reply, quotes), (Icon::Picture, pictures), (Icon::File, files - pictures.min(files))].into_iter().filter(|(_, n)| *n > 0).collect();
        let id = card.id.as_deref().unwrap_or_default();
        let item = self.conv.get(id);
        let edits = item.is_some_and(|item| item.str("access") == "edits").then(|| "Edits allowed".to_owned());
        // They leave its words the most of its line.
        let with = edits.or_else(|| super::goes_with::said(&item?.j).map(|with| page::cut(Style::Note, &with, (widest * WITH_MOST) as i32, 1.)));
        let first = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
        let more = said.trim().lines().count() > 1;
        let mut shape = Shape { rows: Vec::new(), marks, with, bare: first.is_empty(), long: None, wide: 0. };
        if more || text::wide(Style::Body, first) > widest - 28. - shape.beside() {
            shape.long = Some(self.slot.open.contains(id));
        }
        let room = widest - 28. - shape.beside();
        shape.rows = match () {
            () if shape.long == Some(true) => rows_of(&said, room),
            () if !first.is_empty() && more => vec![format!("{first} …")],
            () if !first.is_empty() => vec![first.to_owned()],
            () if quotes > 0 => vec!["A quote alone".to_owned()],
            () => vec!["Files alone".to_owned()],
        };
        let words = shape.rows.iter().map(|row| text::wide(Style::Body, row)).fold(0., f64::max);
        shape.wide = (words + shape.beside() + 28.).min(widest);
        shape
    }

    /// How wide a message gets in a column `column` points wide.
    fn slot_widest(&self, column: f64) -> f64 {
        widest(column, acts_wide(&self.acts(true)))
    }

    /// The words of message `id` that waits, all or their first line again.
    pub(super) fn open_waiting(&mut self, id: String) {
        if !self.slot.open.remove(&id) {
            self.slot.open.insert(id);
        }
    }

    /// Whether more than the first line of message `id` shows.
    pub(super) fn waiting_open(&self, id: &str) -> bool {
        self.slot.open.contains(id)
    }

    /// What the slot shows: the waiting messages, the place of the one
    /// being changed among them, and how many of them show.
    fn slot_cards(&self) -> (Vec<Card>, usize) {
        let files = self.queued_files();
        let place = || Card { id: None, words: String::new(), files: (0, 0), by: None };
        let mut cards: Vec<Card> = self
            .queued()
            .into_iter()
            .enumerate()
            .map(|(n, (id, words))| match self.composer.changes() {
                Some(changes) if changes == id => place(),
                _ => Card { by: self.changed_by(&id).map(str::to_owned), id: Some(id), words, files: files.get(n).copied().unwrap_or_default() },
            })
            .collect();
        if let Some(editing) = self.composer.editing.as_ref().filter(|e| e.id.is_none()) {
            let at = editing.place.min(cards.len());
            cards.insert(at, place());
        }
        let most = if self.composer.queue_open { cards.len() } else { FEW };
        let shown = cards.len().min(most);
        (cards, shown)
    }

    /// Whether the line over them says how many wait, with Send All Now:
    /// while several could go into the turn that runs at once.
    fn slot_header(&self, count: usize) -> bool {
        count >= 2 && self.working() && self.can_steer() && self.can_move()
    }

    /// Which of those shown say what can be done with them: the next to
    /// go always, under it; and another while the pointer is over it,
    /// beside it.
    fn slot_acts(&self, cards: &[Card], shown: usize) -> (Option<usize>, Option<usize>) {
        let first = (0..shown).find(|&k| cards[k].id.is_some());
        let lit = self.slot.hover.as_deref().and_then(|id| (0..shown).find(|&k| cards[k].id.as_deref() == Some(id))).filter(|k| Some(*k) != first);
        (first, lit)
    }

    /// Whether one that waits can go now: into the turn that runs, or past
    /// a held queue.
    fn can_go_now(&self) -> bool {
        self.can_move() && (self.working() && self.can_steer() || self.conv.held().is_some())
    }

    /// Whether nothing of the queue goes any more but for the one in the
    /// field: its folder is there, and nobody is asked about it.
    fn waits_for_it(&self) -> bool {
        self.composer.changes().is_some() && self.conv.state.str("held") == Some("edit")
    }

    /// What can be done with `card`: nothing with one that somebody changes
    /// elsewhere. One that was written for another folder goes by its own Send
    /// alone, whatever becomes of the others.
    fn acts_of(&self, card: &Card) -> Vec<&'static str> {
        let editable = card.id.as_deref().is_some_and(|id| self.editable(id));
        if card.by.is_some() {
            Vec::new()
        } else if self.written_for(card).is_some() {
            let goes = self.can_move() && (!self.working() || self.can_steer());
            [("Don’t Send", true), ("Edit", editable), ("Send", goes)].into_iter().filter(|(_, can)| *can).map(|(act, _)| act).collect()
        } else {
            self.acts(editable)
        }
    }

    /// The folder `card` was written for, where its agent works in another by
    /// now (0.50).
    fn written_for(&self, card: &Card) -> Option<String> {
        let folder = self.conv.get(card.id.as_deref()?)?.j.str("for")?;
        (!self.conv.folder().is_empty() && folder != self.conv.folder()).then(|| self.conv.host.short(folder))
    }

    /// Both folders of such a one in rows of their own, where they have no room
    /// beside `acts`: whoever sends it reads them before.
    fn both_folders(&self, card: &Card, acts: &[&'static str], width: f64) -> Vec<String> {
        let Some(why) = self.written_for(card).and_then(|_| self.waits_why(card)) else { return Vec::new() };
        let beside = act_lines(acts, width).last().map_or(0., |last| acts_wide(last)) + ACTS_APART;
        if beside + text::wide(Style::Message, &why) <= width { Vec::new() } else { text::wrap_words(&why, Style::Message, width) }
    }

    /// What one waits for, as far as its chat says: a person who changes it
    /// elsewhere, or files that are still on their way to it.
    fn waits_why(&self, card: &Card) -> Option<String> {
        if let Some(by) = &card.by {
            return Some(format!("Being changed on {by}"));
        }
        if let Some(was) = self.written_for(card) {
            return Some(format!("Written for {was}. It works in {} now.", self.conv.host.short(self.conv.folder())));
        }
        let item = &self.conv.get(card.id.as_deref()?)?.j;
        if let Some(why) = item.str("why") {
            return Some(why.to_owned());
        }
        let awaits = item.arr("awaits");
        let from = awaits.first().and_then(|file| file.str("from")).filter(|from| !from.is_empty());
        let names: Vec<String> = awaits.iter().filter_map(|file| file.str("name")).map(str::to_owned).collect();
        (!names.is_empty()).then(|| format!("Waits for {}{}", page::names(&names), from.map_or_else(String::new, |from| format!(" from {from}"))))
    }

    /// Whether that is said under it wherever it stands: it holds up what
    /// waits after it, or goes by itself.
    fn holds_up(&self, card: &Card) -> bool {
        card.by.is_some() || self.written_for(card).is_some() || card.id.as_deref().and_then(|id| self.conv.get(id)).is_some_and(|item| !item.j.arr("awaits").is_empty())
    }

    /// What can be done with one that waits, in words from the right: one
    /// that is not the person's is not edited.
    fn acts(&self, editable: bool) -> Vec<&'static str> {
        let now = self.can_go_now();
        [("Don’t Send", true), ("Edit", editable), ("Send Now", now)].into_iter().filter(|(_, can)| *can).map(|(act, _)| act).collect()
    }

    /// How high what waits stands at the end of a conversation `width`
    /// points wide, in points; nothing while nothing waits. The pointer
    /// over a message changes nothing of it.
    pub(super) fn slot_height(&self, width: f64) -> f64 {
        let (cards, shown) = self.slot_cards();
        if cards.is_empty() {
            return 0.;
        }
        let queued = cards.iter().filter(|c| c.id.is_some()).count();
        let (first, _) = self.slot_acts(&cards, shown);
        let more = cards.len() > shown || self.composer.queue_open && cards.len() > FEW;
        let widest = self.slot_widest(width);
        let each = cards[..shown].iter().enumerate().map(|(k, card)| {
            let Some(id) = card.id.as_deref() else { return BUBBLE };
            // Only one opened is higher than the others: it alone is laid out.
            let shape = self.waiting_open(id).then(|| self.shape(card, widest));
            let acts = self.acts_of(card);
            let under = Some(k) == first || self.holds_up(card) || shape.as_ref().is_some_and(|shape| shape.acts_under(&acts, width));
            let arrow = shape.as_ref().map_or(0., |shape| shape.arrow(Some(k) == first));
            let folders = self.both_folders(card, &acts, width - arrow).len();
            shape.map_or(BUBBLE, |shape| shape.high()) + if under { ACTS + ACTS_LINE * (act_lines(&acts, width - arrow).len() - 1) as f64 + FOLDERS * folders as f64 } else { 0. }
        });
        TOP + if self.slot_header(queued) { HEADER + HEADER_GAP } else { 0. } + each.sum::<f64>() + shown.saturating_sub(1) as f64 * GAP + if more { MORE } else { 0. } + if self.waits_for_it() { ENDS_GAP + ENDS } else { 0. }
    }

    /// Sends all that waits, now: as one message where the chat's program can
    /// (0.51), each under the one before it, so that the agent answers the
    /// whole of it once; else one after the other.
    pub(super) fn send_all(&mut self) {
        if self.can(TOGETHER) {
            if !self.asked.iter().any(|(_, asked)| asked.str("do") == Some("go")) {
                self.ask(J::obj().with("do", "go").with("as", "one"));
            }
        } else {
            for (id, _) in self.queued() {
                if !self.asked_about(&id, &["drop", "edit", "now"]) {
                    self.ask(J::obj().with("do", "now").with("id", id));
                }
            }
        }
        self.has_sent();
    }

    /// What a press on Send All Now does, for its tip.
    pub fn sends_all(&self) -> &'static str {
        if self.can(TOGETHER) { "Send all that waits now, as one message" } else { "Send every waiting message now, in their order" }
    }

    fn can_steer(&self) -> bool {
        self.conv.state.arr("can").iter().any(|c| c.as_str() == Some("steer"))
    }

    fn can_move(&self) -> bool {
        self.conv.state.arr("can").iter().any(|c| c.as_str() == Some("move"))
    }

    /// The message the pointer is over, at a pixel; whether that changed.
    pub fn slot_hover_at(&mut self, x: f64, y: f64) -> bool {
        let over = self.slot.regions.iter().find(|(_, r)| r.contains(x, y)).map(|(id, _)| id.clone());
        let changed = over != self.slot.hover;
        self.slot.hover = over;
        changed
    }

    /// Whether a press on one that waits is not for it: the second of a
    /// double click on one that went, over the one that came to its place; or
    /// where the same, or that it leaves, is asked already. Nor is a press on
    /// Stop meant that comes as it takes Send's place: the second of two on
    /// Send would stop what the first began.
    pub(super) fn not_meant(&self, press: &Press) -> bool {
        if *press == Press::Stop {
            return self.turned.is_some_and(|at| at.elapsed() < TURNED);
        }
        if matches!(press, Press::WaitOpen(_) | Press::WaitDone(_)) {
            return self.wait_not_meant();
        }
        let (Press::Queued(id) | Press::Edit(id) | Press::Unqueue(id) | Press::SendNow(id) | Press::Whole(id)) = press else { return false };
        let asked = if matches!(press, Press::SendNow(_)) { &["drop", "edit", "change", "now"][..] } else { &["drop", "edit", "change"] };
        self.slot.changed.is_some_and(|at| at.elapsed() < CLICK) || self.asked_about(id, asked)
    }

    /// Where a message dragged lands among those that wait, by its place.
    pub(super) fn slot_landing(&self, drag: &Drag) -> usize {
        landing(&self.slot.bubbles, drag)
    }

    /// What waits in words, for the control channel: each message where it
    /// stands, with its first line.
    pub(super) fn describe_slot(&self, out: &mut String) {
        use std::fmt::Write as _;
        let queued = self.queued();
        for (id, r) in &self.slot.bubbles {
            let words = queued.iter().find(|(q, _)| q == id).map(|(_, w)| w.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_owned()).unwrap_or_default();
            let _ = writeln!(out, "talk-waiting {id} {} {} {} {} {words}", r.x, r.y, r.width, r.height);
            if let Some(with) = self.conv.get(id).and_then(|item| super::goes_with::said(&item.j)) {
                let _ = writeln!(out, "talk-waiting-with {id} {with}");
            }
        }
        for (id, r, why) in &self.slot.whys {
            let _ = writeln!(out, "talk-waiting-why {id} {} {} {} {} {why}", r.x, r.y, r.width, r.height);
        }
    }

    /// Draws what waits from `top`, a pixel in the feed, under its last
    /// row; what can be pressed goes to the slot.
    pub(super) fn paint_slot(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, top: i32) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let (cards, shown) = self.slot_cards();
        let open = self.slot.open.iter().filter(|id| cards.iter().any(|card| card.id.as_ref() == Some(id))).cloned().collect();
        let mut slot = Slot { hover: self.slot.hover.clone(), changed: self.slot.changed, open, ..Slot::default() };
        if cards.is_empty() {
            self.slot = slot;
            return;
        }
        let column = frame.column;
        let right = column.x + column.width;
        let hover = self.dock_hover.clone();
        let queued = cards.iter().filter(|c| c.id.is_some()).count();
        let (first, lit) = self.slot_acts(&cards, shown);
        let mut y = top + px(TOP);
        if self.slot_header(queued) {
            let line = Rect { x: column.x, y, width: column.width, height: px(HEADER) };
            let all = "Send All Now";
            let aw = look::small_wide(all, scale);
            let b = Rect { x: right - aw, y: line.y + (line.height - px(ACT)) / 2, width: aw, height: px(ACT) };
            look::small(p, b, all, State::hover(hover == Some(Press::SendAll)), t);
            slot.hits.push((Press::SendAll, b));
            let count = format!("{queued} waiting");
            let cw = px(text::wide(Style::Message, &count));
            p.text(Rect { x: b.x - px(8.) - cw, width: cw + 2, ..line }, &count, Style::Message, Align::Start, c.tertiary);
            y += px(HEADER + HEADER_GAP);
        }
        let drag = self.composer.drag.as_ref().filter(|d| d.moved).cloned();
        if let Some(d) = drag.as_ref() {
            // Where it lands: a line between the messages, under the one
            // lifted; they stand where they stood as it was lifted.
            let at = landing(&self.slot.bubbles, d);
            let others: Vec<&Rect> = self.slot.bubbles.iter().filter(|(other, _)| *other != d.id).map(|(_, r)| r).collect();
            let line_y = match (at.checked_sub(1).and_then(|k| others.get(k)), others.get(at)) {
                (_, Some(next)) => Some(next.y - px(GAP / 2. + 1.)),
                (Some(last), None) => Some(last.y + last.height + px(GAP / 2. - 1.)),
                (None, None) => None,
            };
            if let Some(line_y) = line_y {
                p.fill(Rect { x: column.x + column.width / 4, y: line_y, width: column.width * 3 / 4, height: px(2.) }, 1., tint(t.accent(), 0xff));
            }
        }
        // What can be done with a message, in words from the right.
        let column_w = frame.width();
        let widest = self.slot_widest(column_w);
        for (k, card) in cards.iter().take(shown).enumerate() {
            if k > 0 {
                y += px(GAP);
            }
            let Some(id) = card.id.as_deref() else {
                // The place the one being changed goes back to.
                let words = &format!("Being edited in the field. {} puts it back here, Esc as it was.", super::sending::key_named(super::sending::held_in(&self.composer.editor)));
                let w = px((text::wide(Style::Body, words) + 28.).min(widest));
                let r = Rect { x: right - w, y, width: w, height: px(BUBBLE) };
                look::dashed(p, r, 16., 1., tint(t.accent(), 0xa0), tint(t.background, 0xff));
                p.text(Rect { x: r.x + px(14.), width: r.width - px(28.), ..r }, words, Style::Body, Align::Start, c.secondary);
                y += px(BUBBLE);
                continue;
            };
            let shape = self.shape(card, widest);
            let mut r = Rect { x: right - px(shape.wide), y, width: px(shape.wide), height: px(shape.high()) };
            let home = r;
            let dragged = drag.as_ref().filter(|d| d.id == id);
            let ground = if let Some(d) = dragged {
                // Lifted where the pointer takes it.
                r.y += (d.y - d.from).round() as i32;
                let face = super::view::composer_face(t);
                p.marks.push(Mark::Shadow { x: r.x, y: r.y + px(3.), width: r.width as u16, height: r.height as u16, radius: px(16.) as u16, soft: px(12.) as u16, color: [0, 0, 0, 0x30] });
                p.fill(r, 16., tint(face, 0xff));
                face
            } else {
                t.background
            };
            let on = hover == Some(Press::Queued(id.to_owned())) || dragged.is_some();
            if on {
                p.fill(r, 16., tint(c.label, 0x0c));
            }
            look::dashed(p, r, 16., 1., tint(c.label, if on { 0x80 } else { 0x55 }), tint(blend(ground, c.label, if on { 0x0c } else { 0 }), 0xff));
            let room = (r.width - px(28.) - px(shape.beside())).max(0);
            let row = |k: usize| Rect { y: r.y + px((BUBBLE - ROW) / 2. + k as f64 * ROW), height: px(ROW), ..r };
            for (k, words) in shape.rows.iter().enumerate() {
                let ww = px(text::wide(Style::Body, words)).min(room);
                p.text(Rect { x: r.x + px(14.), width: ww + 1, ..row(k) }, words, Style::Body, Align::Start, if shape.bare { c.secondary } else { c.label });
            }
            // What goes with it, at the end of its first row.
            let mut x = r.x + r.width - px(14. + shape.marks_wide()) - if shape.long.is_some() { px(ARROW_ROOM) } else { 0 };
            for (glyph, count) in &shape.marks {
                p.sized(Rect { x, width: px(14.), ..row(0) }, *glyph, 13., c.tertiary);
                x += px(14. + 3.);
                let n = count.to_string();
                p.text(Rect { x, width: px(text::wide(Style::Note, &n)) + 2, ..row(0) }, &n, Style::Note, Align::Start, c.tertiary);
                x += px(text::wide(Style::Note, &n) + 8.);
            }
            if let Some(with) = &shape.with {
                p.text(Rect { x, width: px(text::wide(Style::Note, with)) + 2, ..row(0) }, with, Style::Note, Align::Start, c.tertiary);
            }
            // The arrow stands at its foot, which stays under the pointer
            // as it opens and closes at the conversation's end.
            if let Some(open) = shape.long {
                let press = Press::Whole(id.to_owned());
                let at = Rect { x: r.x + r.width - px(14. + ARROW), width: px(ARROW), ..row(shape.rows.len().saturating_sub(1)) };
                p.sized(at, if open { Icon::Up } else { Icon::Down }, ARROW, if hover.as_ref() == Some(&press) { c.label } else { c.tertiary });
                slot.hits.push((press, Rect { x: at.x - px(8.), width: at.width + px(8. + 14.), y: at.y - px(8.), height: at.height + px(16.) }));
            }
            let why = self.waits_why(card);
            let editable = self.editable(id);
            slot.bubbles.push((id.to_owned(), home));
            y += home.height;
            let mut region = home;
            // What can be done with it: under the next to go, always; beside
            // another while the pointer is over it.
            let acts = self.acts_of(card);
            let under = Some(k) == first || self.holds_up(card) || shape.acts_under(&acts, column_w);
            let arrow = shape.arrow(Some(k) == first);
            if (under || Some(k) == lit) && dragged.is_none() {
                // Quiet while it is on its way.
                let asked = self.asked_about(id, &["drop", "edit", "now"]);
                let beside = shape.has_beside(&acts, column_w);
                // Beside it on one line; over the message itself where the
                // column is too narrow for that, on the ground, to be read,
                // and as many as go on one line there.
                let mut lines = if beside && !under { vec![acts] } else { act_lines(&acts, column_w - arrow) };
                if !under {
                    lines.truncate(1);
                }
                let mut line = Rect { x: column.x, y: if under { y + px(8.) } else { home.y + (home.height - px(ACT)) / 2 }, width: column.width, height: px(ACT) };
                if !under && !beside {
                    p.fill(Rect { x: column.x, y: line.y - px(4.), width: column.width - px(arrow), height: line.height + px(8.) }, 6., tint(t.background, 0xff));
                }
                let start = if under || !beside { right - px(arrow) } else { home.x - px(10.) };
                let (mut far, mut last) = (start, (start, line));
                for acts in &lines {
                    let mut at = start;
                    for words in acts {
                        let press = match *words {
                            "Edit" => Press::Edit(id.to_owned()),
                            "Send Now" | "Send" => Press::SendNow(id.to_owned()),
                            _ => Press::Unqueue(id.to_owned()),
                        };
                        let w = look::small_wide(words, scale);
                        let b = Rect { x: at - w, width: w, ..line };
                        look::small(p, b, words, State::hover(hover.as_ref() == Some(&press)).off(asked), t);
                        slot.hits.push((press, b));
                        at = b.x - px(ACTS_APART);
                    }
                    far = far.min(at);
                    last = (at, line);
                    line.y += px(ACTS_LINE);
                }
                // What it waits for, where its chat says, as far as it goes;
                // but two folders whole.
                let folders = if under { self.both_folders(card, &self.acts_of(card), column_w - arrow) } else { Vec::new() };
                for (n, words) in folders.iter().enumerate() {
                    let w = px(text::wide(Style::Message, words));
                    let r = Rect { x: start - w, y: last.1.y + px(ACTS_LINE + FOLDERS * n as f64), width: w + 2, height: px(20.) };
                    p.text(r, words, Style::Message, Align::Start, c.tertiary);
                    slot.whys.push((id.to_owned(), r, words.clone()));
                }
                let why = why.filter(|_| folders.is_empty());
                let (at, line) = last;
                let at = at - px(4.);
                let room = at - line.x;
                if let Some(why) = why.filter(|_| under && room > px(60.)) {
                    let why = page::cut(Style::Message, &why, room, scale);
                    let w = px(text::wide(Style::Message, &why));
                    let r = Rect { x: at - w, width: w + 2, ..line };
                    p.text(r, &why, Style::Message, Align::Start, c.tertiary);
                    slot.whys.push((id.to_owned(), r, why));
                }
                if under {
                    y += px(ACTS + ACTS_LINE * (lines.len() - 1) as f64 + FOLDERS * folders.len() as f64);
                    region.height = y - region.y;
                }
                region.x = region.x.min(far);
                region.width = right - region.x;
            }
            // After what stands over it, which is pressed before it.
            if editable {
                slot.hits.push((Press::Queued(id.to_owned()), home));
            }
            slot.regions.push((id.to_owned(), region));
        }
        // The rest, a press away; or fewer again.
        let open = self.composer.queue_open && cards.len() > FEW;
        if cards.len() > shown || open {
            let more = match cards.len() - shown {
                0 => String::new(),
                1 => "1 more waits".to_owned(),
                n => format!("{n} more wait"),
            };
            let line = Rect { x: column.x, y: y + px(8.), width: column.width, height: px(MORE - 8.) };
            let words = if self.composer.queue_open { "Show Fewer" } else { "Show All" };
            let w = look::small_wide(words, scale);
            let b = Rect { x: right - w, y: line.y + (line.height - px(ACT)) / 2, width: w, height: px(ACT) };
            look::small(p, b, words, State::hover(hover == Some(Press::MoreQueued)), t);
            slot.hits.push((Press::MoreQueued, b));
            if !more.is_empty() {
                let mw = px(text::wide(Style::Message, &more));
                p.text(Rect { x: b.x - px(8.) - mw, width: mw + 2, ..line }, &more, Style::Message, Align::Start, c.tertiary);
            }
        }
        if self.waits_for_it() {
            let y = y + if cards.len() > shown || open { px(MORE) } else { 0 } + px(ENDS_GAP);
            let line = Rect { x: column.x, y, width: column.width, height: px(ENDS) };
            p.sized(Rect { width: px(15.), ..line }, Icon::Clock, 15., c.tertiary);
            p.text(Rect { x: line.x + px(super::feed::TOLD), width: line.width - px(super::feed::TOLD), ..line }, FOR_IT, Style::Entry, Align::Start, c.secondary);
            slot.whys.push(("all".to_owned(), line, FOR_IT.to_owned()));
        }
        // Only what is in sight is pressed.
        let feed = frame.feed;
        slot.hits.retain(|(_, r)| r.y + r.height > feed.y && r.y < feed.y + feed.height);
        for (_, r) in &mut slot.hits {
            *r = clip(*r, feed);
        }
        slot.regions.iter_mut().for_each(|(_, r)| *r = clip(*r, feed));
        let stood = &self.slot.bubbles;
        if !stood.is_empty() && !stood.iter().map(|(id, _)| id).eq(slot.bubbles.iter().map(|(id, _)| id)) {
            slot.changed = Some(Instant::now());
        }
        self.slot = slot;
    }
}

/// The rows of a message opened where it waits: at most `ROWS` of its words,
/// `room` wide, the last with an ellipsis where they go on.
fn rows_of(words: &str, room: f64) -> Vec<String> {
    // Of a long one no more is laid out than can stand there.
    let enough: String = words.trim().chars().take(ROWS * 500).collect();
    let mut lines = vec![];
    text::paragraph(&text::plain(&enough), text::SAID, room, 0., 0., &mut lines);
    let mut rows: Vec<String> = lines.iter().map(line_text).collect();
    if rows.len() > ROWS || enough.len() < words.trim().len() {
        rows.truncate(ROWS);
        if let Some(last) = rows.last_mut() {
            while !last.is_empty() && text::wide(Style::Body, &format!("{last}…")) > room {
                last.pop();
            }
            last.truncate(last.trim_end_matches([' ', '.', ',']).len());
            last.push('…');
        }
    }
    rows
}

/// How wide what can be done with a message is on one line, in points.
fn acts_wide(acts: &[&str]) -> f64 {
    acts.iter().map(|words| act_wide(words) + ACTS_APART).sum::<f64>() - ACTS_APART
}

/// How wide the button for one of these is, in points.
fn act_wide(words: &str) -> f64 {
    f64::from(look::small_wide(words, 1.))
}

/// How wide a message that waits gets in a column, in points: beside another
/// than the next stands what can be done with it, `acts` wide, unless that
/// left the message less than half of the column. It stands over it then.
fn widest(column: f64, acts: f64) -> f64 {
    let beside = column - acts - 12.;
    if beside < column * 0.45 { column * 0.8 } else { beside.min(column * 0.8) }
}

/// What can be done with a message that waits, in the lines its words take
/// in a column `width` points wide: from the right, the first line first.
fn act_lines(acts: &[&'static str], width: f64) -> Vec<Vec<&'static str>> {
    let mut lines: Vec<Vec<&str>> = vec![];
    let mut used = 0.;
    for &words in acts {
        let wide = act_wide(words);
        if lines.is_empty() || used + wide > width {
            lines.push(vec![]);
            used = 0.;
        }
        used += wide + ACTS_APART;
        if let Some(line) = lines.last_mut() {
            line.push(words);
        }
    }
    if lines.is_empty() {
        lines.push(vec![]);
    }
    lines
}

/// Where a message dragged lands among the bubbles of those that wait:
/// after each other whose middle its own middle passed.
fn landing(bubbles: &[(String, Rect)], drag: &Drag) -> usize {
    let Some((_, home)) = bubbles.iter().find(|(id, _)| *id == drag.id) else { return 0 };
    let middle = f64::from(home.y) + f64::from(home.height) / 2. + drag.y - drag.from;
    bubbles.iter().filter(|(id, _)| *id != drag.id).filter(|(_, r)| f64::from(r.y) + f64::from(r.height) / 2. < middle).count()
}

/// The part of `r` within `within`.
fn clip(r: Rect, within: Rect) -> Rect {
    let (top, bottom) = (r.y.max(within.y), (r.y + r.height).min(within.y + within.height));
    Rect { y: top, height: (bottom - top).max(0), ..r }
}

/// `a` with `amount` of `b` in it, out of 255.
fn blend(a: [u8; 3], b: [u8; 3], amount: u8) -> [u8; 3] {
    std::array::from_fn(|i| ((u16::from(a[i]) * u16::from(255 - amount) + u16::from(b[i]) * u16::from(amount)) / 255) as u8)
}

/// How wide a quote's chip is, in points: as its source and first line
/// need, at most 340.
fn quote_width(quote: &Quote) -> f64 {
    let lines = super::chips::pasted_lines(quote.lines());
    (14. + Style::Entry.wide(&quote.from).max(Style::Note.wide(&quote.first()) + 8. + Style::Note.wide(&lines)) + 30.).clamp(120., QUOTE_WIDEST)
}

/// Which quotes share each row in `room` points.
fn quote_rows(quotes: &[(usize, &Quote)], room: f64) -> Vec<std::ops::Range<usize>> {
    let mut rows = vec![];
    let (mut start, mut used) = (0, 0.);
    for (n, (_, quote)) in quotes.iter().enumerate() {
        let w = quote_width(quote).min(room);
        if n > start && used + 7. + w > room {
            rows.push(start..n);
            (start, used) = (n, 0.);
        }
        used += if n > start { 7. } else { 0. } + w;
    }
    if start < quotes.len() {
        rows.push(start..quotes.len());
    }
    rows
}

/// How high the quotes over a field are, in points; none take nothing. With
/// each comes where it is among all that go with the message.
pub fn quotes_height(quotes: &[(usize, &Quote)]) -> f64 {
    // Laid out for the column's least; a wider one has fewer rows, which
    // the field takes.
    let rows = quote_rows(quotes, super::view::COLUMN - 24.).len() as f64;
    if rows == 0. { 0. } else { rows * QUOTE + (rows - 1.) * 8. }
}

/// Draws the quotes from `x` and `y` in `width` pixels: what can be
/// pressed, and how high they are, in pixels.
pub fn paint_quotes(p: &mut Paint<'_, '_>, t: &Theme, quotes: &[(usize, &Quote)], x: i32, y: i32, width: i32, hover: Option<&Press>) -> (Vec<(Press, Rect)>, i32) {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let c = &t.chrome;
    let mut hits = vec![];
    let rows = quote_rows(quotes, super::view::COLUMN - 24.);
    let mut top = y;
    for range in &rows {
        let mut at = x;
        for &(n, quote) in &quotes[range.clone()] {
            let w = px(quote_width(quote)).min(x + width - at);
            let r = Rect { x: at, y: top, width: w, height: px(QUOTE) };
            let lit = crate::app::look::lit(r, hover == Some(&Press::Quoted(n)));
            p.fill(r, 11., tint(c.label, if lit { 0x1c } else { 0x14 }));
            // A quote's bar, as a quoted block has.
            p.fill(Rect { x: r.x + px(8.), y: r.y + px(9.), width: px(3.), height: r.height - px(18.) }, 1.5, tint(t.accent(), 0xff));
            let words = Rect { x: r.x + px(18.), y: r.y + px(7.), width: r.width - px(18. + 22.), height: px(18.) };
            p.text(words, &quote.from, Style::Entry, Align::Start, c.label);
            let lines = super::chips::pasted_lines(quote.lines());
            let lw = px(text::wide(Style::Note, &lines));
            let line = Rect { y: words.y + px(18.), height: px(14.), ..words };
            p.text(Rect { width: line.width - lw - px(8.), ..line }, &quote.first(), if quote.code.is_some() { Style::Mono } else { Style::Note }, Align::Start, c.tertiary);
            p.text(Rect { x: line.x + line.width - lw, width: lw + 2, ..line }, &lines, Style::Note, Align::Start, c.tertiary);
            let x_box = crate::app::attached::unfile(r, scale);
            p.fill(x_box, 8.5, tint(c.label, 0xff));
            p.sized(x_box, Icon::Close, 11., t.background);
            hits.push((Press::Unquote(n), x_box));
            hits.push((Press::Quoted(n), r));
            at += w + px(7.);
        }
        top += px(QUOTE + 8.);
    }
    (hits, (top - y - px(8.)).max(0))
}

/// A message's words without the quotes it begins with, as the field sends
/// them (a block of lines each begun with ">"), and how many quotes there
/// were.
pub fn unquoted(words: &str) -> (String, usize) {
    let (mut quotes, mut quoting, mut rest) = (0, false, Vec::new());
    let mut lines = words.lines().peekable();
    while let Some(line) = lines.peek() {
        if line.starts_with('>') {
            quotes += usize::from(!quoting);
            quoting = true;
        } else if line.trim().is_empty() {
            quoting = false;
        } else {
            break;
        }
        lines.next();
    }
    rest.extend(lines);
    (rest.join("\n"), quotes)
}

#[cfg(all(test, target_os = "linux"))]
mod held {
    use super::super::asking::tests::heard::{chat, hears};
    use super::*;

    fn waiting(id: &str, more: &str) -> String {
        format!(r#"{{"set":[{{"id":"{id}","kind":"user","at":1,"text":"Message {id}","state":"waiting"{more}}}]}}"#)
    }

    /// What waits for its repository can be changed and taken back, and is
    /// not held up as one that a person holds is: nothing is offered that
    /// could not go.
    #[test]
    fn what_waits_for_its_repository_is_changed_or_taken_back_and_does_not_go_before() {
        let mut talk = chat();
        hears(&mut talk, &[waiting("w1", ""), r#"{"state":{"can":["change","move","stop"],"held":"clone","queue":["w1"],"phase":"idle","clone":{"address":"github.com/ada/gum","folder":"/home/ada/gum","percent":4}}}"#.into()]);
        let (cards, _) = talk.slot_cards();
        assert_eq!(talk.acts_of(&cards[0]), ["Don’t Send", "Edit"]);
        assert!(!talk.waits_for_it() && talk.conv.held().is_none());
        // Held by a person it can go.
        hears(&mut talk, &[r#"{"state":{"can":["change","move","stop"],"held":"stopped","queue":["w1"],"phase":"idle"}}"#.into()]);
        assert_eq!(talk.acts_of(&cards[0]), ["Don’t Send", "Edit", "Send Now"]);
    }

    /// Changed elsewhere it says by whom, and offers nothing that would take
    /// it out of their hands.
    #[test]
    fn a_message_changed_elsewhere_says_where_and_is_left_alone() {
        let mut talk = chat();
        hears(&mut talk, &[waiting("w1", r#","changing":{"by":"iPhone"}"#), waiting("w2", r#","awaits":[{"name":"photo.jpg","from":"iPhone"},{"name":"plan.pdf","from":"iPhone"}]"#), r#"{"state":{"can":["change","move"],"held":"edit","queue":["w1","w2"]}}"#.into()]);
        let (cards, _) = talk.slot_cards();
        assert_eq!((talk.waits_why(&cards[0]).as_deref(), talk.acts_of(&cards[0]).len(), talk.holds_up(&cards[0])), (Some("Being changed on iPhone"), 0, true));
        assert!(!talk.editable("w1") && talk.last_editable().as_deref() == Some("w2"));
        assert_eq!((talk.waits_why(&cards[1]).as_deref(), talk.holds_up(&cards[1])), (Some("Waits for photo.jpg and plan.pdf from iPhone"), true));
        // The line that the rest waits is for whoever changes it here.
        assert!(!talk.waits_for_it());
    }

    /// One that was written for another folder than its agent works in by now
    /// says both, and goes by its own Send alone: to the folder of now.
    #[test]
    fn a_message_for_another_folder_says_both_and_has_a_send_of_its_own() {
        let mut talk = chat();
        talk.conv.stands(super::super::model::Host { home: "/home/ada".into(), ..Default::default() });
        let state = |more: &str| format!(r#"{{"state":{{"can":["change","move","stop"],"folder":"/home/ada/Developer/orbit","queue":["w1","w2"],"phase":"idle"{more}}}}}"#);
        hears(&mut talk, &[waiting("w1", r#","for":"/home/ada""#), waiting("w2", ""), state(r#","held":"folder""#)]);
        let (cards, _) = talk.slot_cards();
        assert_eq!(talk.waits_why(&cards[0]).as_deref(), Some("Written for ~. It works in ~/Developer/orbit now."));
        assert_eq!((talk.acts_of(&cards[0]), talk.holds_up(&cards[0])), (vec!["Don’t Send", "Edit", "Send"], true));
        // The one behind it is not held for that by itself.
        assert_eq!((talk.waits_why(&cards[1]), talk.acts_of(&cards[1])), (None, vec!["Don’t Send", "Edit"]));
        // Both stand whole, in rows of their own where there is no room
        // beside what can be done with it.
        let acts = talk.acts_of(&cards[0]);
        assert!(talk.both_folders(&cards[0], &acts, 700.).is_empty());
        let rows = talk.both_folders(&cards[0], &acts, 330.);
        assert_eq!(rows.join(" "), "Written for ~. It works in ~/Developer/orbit now.");
        assert_eq!(talk.slot_height(330.) - talk.slot_height(700.), FOLDERS * rows.len() as f64);
        talk.dock_press(Press::SendNow("w1".into()));
        let asked = &talk.asked.last().unwrap().1;
        assert_eq!((asked.str("do"), asked.str("id"), asked.str("in")), (Some("now"), Some("w1"), Some("/home/ada/Developer/orbit")));
        // Back in the folder it was written for, it is one as the others.
        hears(&mut talk, &[state("").replace("/home/ada/Developer/orbit", "/home/ada")]);
        assert_eq!(talk.waits_why(&cards[0]), None);
    }

    /// While one is changed here its place stands among the others, and once
    /// all else is ready the end says what they wait for.
    #[test]
    fn what_waits_for_the_one_that_is_changed_says_so() {
        let mut talk = chat();
        hears(&mut talk, &[waiting("w1", ""), waiting("w2", ""), r#"{"state":{"can":["change","move"],"held":"clone","queue":["w1","w2"]}}"#.into()]);
        talk.dock_press(Press::Edit("w1".into()));
        assert_eq!((talk.composer.text(), talk.composer.changes()), ("Message w1", Some("w1")));
        assert_eq!(talk.asked.last().unwrap().1.str("do"), Some("change"));
        let (cards, _) = talk.slot_cards();
        assert_eq!(cards.iter().map(|card| card.id.as_deref()).collect::<Vec<_>>(), [None, Some("w2")]);
        let before = talk.slot_height(600.);
        assert!(!talk.waits_for_it());
        hears(&mut talk, &[r#"{"state":{"can":["change","move"],"held":"edit","queue":["w1","w2"]}}"#.into()]);
        assert!(talk.waits_for_it());
        assert_eq!(talk.slot_height(600.) - before, ENDS_GAP + ENDS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long message opens to eight rows, and says that it goes on.
    #[test]
    fn a_message_that_waits_opens_to_no_more_than_eight_rows() {
        assert_eq!(rows_of("Then the changelog\n\nand the numbers\n", 400.), ["Then the changelog", "", "and the numbers"]);
        for words in ["one line of words\n".repeat(9), "words ".repeat(3000)] {
            let rows = rows_of(&words, 300.);
            assert!(rows.len() == ROWS && rows[ROWS - 1].ends_with('…') && rows.iter().all(|row| text::wide(Style::Body, row) <= 301.), "{rows:?}");
        }
    }

    #[test]
    fn what_can_be_done_with_a_message_goes_on_under_itself_in_a_narrow_column() {
        // Nor is the message cut for them where they stand over it.
        assert_eq!([widest(1000., 100.), widest(500., 200.), widest(260., 200.)], [800., 288., 208.]);
        let all = ["Don’t Send", "Edit", "Send Now"];
        assert_eq!(act_lines(&all, 400.), [all.to_vec()]);
        assert_eq!(act_lines(&all, 160.), [vec!["Don’t Send", "Edit"], vec!["Send Now"]]);
        for width in (90..400).step_by(9).map(f64::from) {
            let lines = act_lines(&all, width);
            assert_eq!(lines.concat(), all, "{width}");
            for line in &lines {
                assert!(acts_wide(line) <= width, "{width}: {line:?}");
            }
        }
    }

    /// All that waits goes as one message where the chat's program makes one
    /// of it, asked for once however often it is pressed; else one by one.
    #[cfg(target_os = "linux")]
    #[test]
    fn all_that_waits_is_sent_as_one_message_where_the_program_can() {
        use super::super::asking::tests::heard::{chat, hears};
        let sent = |can: &str| {
            let mut talk = chat();
            let waits = |id: &str| format!(r#"{{"id":"{id}","kind":"user","text":"Look at {id}","state":"waiting"}}"#);
            hears(&mut talk, &[format!(r#"{{"set":[{},{}]}}"#, waits("w1"), waits("w2")), format!(r#"{{"state":{{"can":{can},"queue":["w1","w2"]}}}}"#)]);
            talk.send_all();
            talk.send_all();
            let asked: Vec<String> = talk.asked.iter().map(|(_, asked)| format!("{} {}", asked.str("do").unwrap_or_default(), asked.str("as").or(asked.str("id")).unwrap_or_default())).collect();
            (asked, talk.sends_all())
        };
        assert_eq!(sent(r#"["queue","steer","together"]"#), (vec!["go one".to_owned()], "Send all that waits now, as one message"));
        assert_eq!(sent(r#"["queue","steer"]"#), (vec!["now w1".to_owned(), "now w2".to_owned()], "Send every waiting message now, in their order"));
    }

    #[test]
    fn a_message_dragged_lands_where_its_middle_is_and_never_past_the_others() {
        // Three bubbles 40 pixels high from 100, the first with its line of
        // what can be done under it.
        let bubbles: Vec<(String, Rect)> = [("a", 100), ("b", 176), ("c", 232)].iter().map(|(id, y)| ((*id).to_owned(), Rect { x: 0, y: *y, width: 200, height: 40 })).collect();
        let drag = |id: &str, by: f64| Drag { id: id.to_owned(), from: 300., y: 300. + by, moved: true };
        // Where it was, and a little either way.
        assert_eq!(landing(&bubbles, &drag("a", 0.)), 0);
        assert_eq!(landing(&bubbles, &drag("a", 70.)), 0);
        // Past the middle of the next, and of the last.
        assert_eq!(landing(&bubbles, &drag("a", 80.)), 1);
        assert_eq!(landing(&bubbles, &drag("a", 5000.)), 2);
        // The last up, over the first, and over the second only.
        assert_eq!(landing(&bubbles, &drag("c", -5000.)), 0);
        assert_eq!(landing(&bubbles, &drag("c", -60.)), 1);
        // One no longer there lands first.
        assert_eq!(landing(&bubbles, &drag("gone", 0.)), 0);
    }
}
