//! What waits, at the conversation's end: each message in a dashed
//! outline where it will stand once it goes, over them how many and Send
//! All Now, under the next to go what can be done with it, Send Now,
//! Edit and Don't Send, and the same beside another while the pointer is
//! over it, so that nothing moves under the pointer; a message is dragged
//! to another place. What a Helper's opener sent it is only taken back, and
//! says what it waits for. And in the field's card, the quotes that go with
//! the next message.

use super::asking::CLICK;
use super::chips::Quote;
use super::composer::{Drag, Press};
use super::text;
use super::view::{Frame, Talk};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    page,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use std::time::Instant;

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
const ACTS_LINE: f64 = 26.;
const MORE: f64 = 28.;
/// Between two of the words under a message, in points.
const ACTS_APART: f64 = 16.;
/// A quote's chip, and the widest it is.
const QUOTE: f64 = 44.;
const QUOTE_WIDEST: f64 = 340.;

/// So many messages show unless all are asked for.
pub const FEW: usize = 3;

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
}

/// One message, by its id, or the place of the one being changed in the
/// field.
struct Card {
    id: Option<String>,
    words: String,
    files: (usize, usize),
}

impl Talk {
    /// What the slot shows: the waiting messages, the place of the one
    /// being changed among them, and how many of them show.
    fn slot_cards(&self) -> (Vec<Card>, usize) {
        let files = self.queued_files();
        let mut cards: Vec<Card> = self.queued().into_iter().enumerate().map(|(n, (id, words))| Card { id: Some(id), words, files: files.get(n).copied().unwrap_or_default() }).collect();
        if let Some(editing) = self.composer.editing.as_ref().filter(|e| e.id.is_none()) {
            let at = editing.place.min(cards.len());
            cards.insert(at, Card { id: None, words: String::new(), files: (0, 0) });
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
        self.can_move() && (self.working() && self.can_steer() || self.conv.state.str("held").is_some())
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
        TOP + if self.slot_header(queued) { HEADER + HEADER_GAP } else { 0. }
            + shown as f64 * BUBBLE
            + shown.saturating_sub(1) as f64 * GAP
            + first.and_then(|k| cards[k].id.as_deref()).map_or(0., |id| ACTS + ACTS_LINE * (act_lines(&self.acts(self.editable(id)), width).len() - 1) as f64)
            + if more { MORE } else { 0. }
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
    /// where the same, or that it leaves, is asked already.
    pub(super) fn not_meant(&self, press: &Press) -> bool {
        let (Press::Queued(id) | Press::Edit(id) | Press::Unqueue(id) | Press::SendNow(id)) = press else { return false };
        let asked = if matches!(press, Press::SendNow(_)) { &["drop", "edit", "now"][..] } else { &["drop", "edit"] };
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
        }
    }

    /// Draws what waits from `top`, a pixel in the feed, under its last
    /// row; what can be pressed goes to the slot.
    pub(super) fn paint_slot(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, top: i32) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let (cards, shown) = self.slot_cards();
        let mut slot = Slot { hover: self.slot.hover.clone(), changed: self.slot.changed, ..Slot::default() };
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
            let aw = px(text::wide(Style::Message, all));
            let b = Rect { x: right - aw - px(6.), y: line.y - px(3.), width: aw + px(12.), height: line.height + px(6.) };
            let on = hover == Some(Press::SendAll);
            if on {
                p.fill(b, 6., tint(c.label, 0x10));
            }
            p.text(Rect { x: b.x + px(6.), width: aw + 2, ..line }, all, Style::Message, Align::Start, if on { c.label } else { c.secondary });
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
        let column_w = f64::from(column.width) / scale;
        let acts_w = |acts: &[&str]| acts.iter().map(|w| text::wide(Style::Message, w) + ACTS_APART).sum::<f64>() - ACTS_APART + 8.;
        let widest = widest(column_w, acts_w(&self.acts(true)));
        for (k, card) in cards.iter().take(shown).enumerate() {
            if k > 0 {
                y += px(GAP);
            }
            let Some(id) = card.id.as_deref() else {
                // The place the one being changed goes back to.
                let words = &format!("Being edited in the field. {} puts it back here, Esc as it was.", super::sending::send_key());
                let w = px((text::wide(Style::Body, words) + 28.).min(widest));
                let r = Rect { x: right - w, y, width: w, height: px(BUBBLE) };
                dashed(p, r, tint(t.accent(), 0xa0), tint(t.background, 0xff));
                p.text(Rect { x: r.x + px(14.), width: r.width - px(28.), ..r }, words, Style::Body, Align::Start, c.secondary);
                y += px(BUBBLE);
                continue;
            };
            // What goes with it besides words: quotes say where they are
            // from, not their words, which come after them.
            let (files, pictures) = card.files;
            let (said, quotes) = unquoted(&card.words);
            let mut marks = vec![];
            if quotes > 0 {
                marks.push((Icon::Reply, quotes));
            }
            if pictures > 0 {
                marks.push((Icon::Picture, pictures));
            }
            if files > pictures {
                marks.push((Icon::File, files - pictures));
            }
            // What a Helper may do with it, where that is more than answer.
            let item = self.conv.get(id);
            let edits = item.is_some_and(|item| item.str("access") == "edits").then_some("Edits allowed");
            let marks_w = marks.iter().map(|(_, n)| 14. + 3. + text::wide(Style::Note, &n.to_string()) + 8.).sum::<f64>() + edits.map_or(0., |edits| text::wide(Style::Note, edits));
            let marked = marks_w > 0.;
            let first_line = said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
            let words = match () {
                () if !first_line.is_empty() && said.trim().lines().count() > 1 => format!("{first_line} …"),
                () if !first_line.is_empty() => first_line.to_owned(),
                () if quotes > 0 => "A quote alone".to_owned(),
                () => "Files alone".to_owned(),
            };
            let wide = (text::wide(Style::Body, &words) + if marked { 8. + marks_w } else { 0. } + 28.).min(widest);
            let mut r = Rect { x: right - px(wide), y, width: px(wide), height: px(BUBBLE) };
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
            dashed(p, r, tint(c.label, if on { 0x80 } else { 0x55 }), tint(blend(ground, c.label, if on { 0x0c } else { 0 }), 0xff));
            let room = r.width - px(28.) - if marked { px(8. + marks_w) } else { 0 };
            let ww = px(text::wide(Style::Body, &words)).min(room.max(0));
            p.text(Rect { x: r.x + px(14.), width: ww + 1, ..r }, &words, Style::Body, Align::Start, if first_line.is_empty() { c.secondary } else { c.label });
            let mut x = r.x + px(14.) + ww + px(8.);
            for (glyph, count) in marks {
                p.sized(Rect { x, width: px(14.), ..r }, glyph, 13., c.tertiary);
                x += px(14. + 3.);
                let n = count.to_string();
                p.text(Rect { x, width: px(text::wide(Style::Note, &n)) + 2, ..r }, &n, Style::Note, Align::Start, c.tertiary);
                x += px(text::wide(Style::Note, &n) + 8.);
            }
            if let Some(edits) = edits {
                p.text(Rect { x, width: px(text::wide(Style::Note, edits)) + 2, ..r }, edits, Style::Note, Align::Start, c.tertiary);
            }
            let why = item.and_then(|item| item.j.str("why")).map(str::to_owned);
            let editable = self.editable(id);
            slot.bubbles.push((id.to_owned(), home));
            y += px(BUBBLE);
            let mut region = home;
            // What can be done with it: under the next to go, always; beside
            // another while the pointer is over it.
            let under = Some(k) == first;
            if (under || Some(k) == lit) && dragged.is_none() {
                let acts = self.acts(editable);
                // Quiet while it is on its way.
                let asked = self.asked_about(id, &["drop", "edit", "now"]);
                let beside = home.x - px(10.) - px(acts_w(&acts)) >= column.x;
                // Beside it on one line; over the message itself where the
                // column is too narrow for that, on the ground, to be read,
                // and as many as go on one line there.
                let mut lines = if beside && !under { vec![acts] } else { act_lines(&acts, column_w) };
                if !under {
                    lines.truncate(1);
                }
                let mut line = if under { Rect { x: column.x, y: y + px(9.), width: column.width, height: px(20.) } } else { Rect { x: column.x, y: home.y + (home.height - px(20.)) / 2, width: column.width, height: px(20.) } };
                if !under && !beside {
                    p.fill(Rect { x: column.x, y: line.y - px(4.), width: column.width, height: line.height + px(8.) }, 6., tint(t.background, 0xff));
                }
                let start = if under || !beside { right - px(2.) } else { home.x - px(10.) };
                let (mut far, mut last) = (start, (start, line));
                for acts in &lines {
                    let mut at = start;
                    for words in acts {
                        let press = match *words {
                            "Edit" => Press::Edit(id.to_owned()),
                            "Send Now" => Press::SendNow(id.to_owned()),
                            _ => Press::Unqueue(id.to_owned()),
                        };
                        let w = px(text::wide(Style::Message, words));
                        let b = Rect { x: at - w - px(6.), y: line.y - px(3.), width: w + px(12.), height: line.height + px(6.) };
                        let on = hover.as_ref() == Some(&press) && !asked;
                        if on {
                            p.fill(b, 6., tint(c.label, 0x10));
                        }
                        p.text(Rect { x: b.x + px(6.), width: w + 2, ..line }, words, Style::Message, Align::Start, if on { c.label } else if asked { c.tertiary } else { c.secondary });
                        slot.hits.push((press, b));
                        at = b.x + px(6.) - px(ACTS_APART);
                    }
                    far = far.min(at);
                    last = (at, line);
                    line.y += px(ACTS_LINE);
                }
                // What it waits for, where its chat says, as far as it goes.
                let (at, line) = last;
                let room = at - line.x;
                if let Some(why) = why.filter(|_| under && room > px(60.)) {
                    let why = page::cut(Style::Message, &why, room, scale);
                    let w = px(text::wide(Style::Message, &why));
                    p.text(Rect { x: at - w, width: w + 2, ..line }, &why, Style::Message, Align::Start, c.tertiary);
                }
                if under {
                    y += px(ACTS + ACTS_LINE * (lines.len() - 1) as f64);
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
            let w = px(text::wide(Style::Message, words));
            let b = Rect { x: right - w - px(6.), y: line.y - px(3.), width: w + px(12.), height: line.height + px(6.) };
            let on = hover == Some(Press::MoreQueued);
            if on {
                p.fill(b, 6., tint(c.label, 0x10));
            }
            p.text(Rect { x: b.x + px(6.), width: w + 2, ..line }, words, Style::Message, Align::Start, if on { c.label } else { c.secondary });
            slot.hits.push((Press::MoreQueued, b));
            if !more.is_empty() {
                let mw = px(text::wide(Style::Message, &more));
                p.text(Rect { x: b.x - px(8.) - mw, width: mw + 2, ..line }, &more, Style::Message, Align::Start, c.tertiary);
            }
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
        let wide = text::wide(Style::Message, words);
        if lines.is_empty() || used + wide + 8. > width {
            lines.push(vec![]);
            used = 0.;
        }
        used += wide + ACTS_APART;
        if let Some(line) = lines.last_mut() {
            line.push(words);
        }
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

/// A rounded outline in dashes, its ends as round as it is high: the
/// outline whole, then cut every so often in the colour of its ground.
fn dashed(p: &mut Paint<'_, '_>, r: Rect, ink: [u8; 4], ground: [u8; 4]) {
    let scale = p.scale;
    let line = p.px(1.).max(1);
    let radius = (16. * scale).min(f64::from(r.height) / 2.).min(f64::from(r.width) / 2.);
    p.marks.push(Mark::Edge { x: r.x, y: r.y, width: r.width as u16, height: r.height as u16, radius: radius.round() as u16, line: line as u16, color: ink });
    let mid = f64::from(line) / 2.;
    let (x, y, w, h) = (f64::from(r.x), f64::from(r.y), f64::from(r.width), f64::from(r.height));
    let round = radius - mid;
    let (across, down) = ((w - 2. * radius).max(0.), (h - 2. * radius).max(0.));
    let arc = std::f64::consts::FRAC_PI_2 * round;
    let whole = 2. * across + 2. * down + 4. * arc;
    let (dash, gap) = (4. * scale, 2.5 * scale);
    let count = (whole / (dash + gap)).round().max(1.);
    let step = whole / count;
    // A point along the outline's middle, from the top's left end, going
    // round to the right.
    let at = |mut d: f64| -> (f64, f64) {
        let corner = |cx: f64, cy: f64, from: f64, d: f64| {
            let a = from + d / round.max(0.5);
            (cx + round * a.cos(), cy + round * a.sin())
        };
        let half_pi = std::f64::consts::FRAC_PI_2;
        let pi = std::f64::consts::PI;
        if d < across {
            return (x + radius + d, y + mid);
        }
        d -= across;
        if d < arc {
            return corner(x + w - radius, y + radius, -half_pi, d);
        }
        d -= arc;
        if d < down {
            return (x + w - mid, y + radius + d);
        }
        d -= down;
        if d < arc {
            return corner(x + w - radius, y + h - radius, 0., d);
        }
        d -= arc;
        if d < across {
            return (x + w - radius - d, y + h - mid);
        }
        d -= across;
        if d < arc {
            return corner(x + radius, y + h - radius, half_pi, d);
        }
        d -= arc;
        if d < down {
            return (x + mid, y + h - radius - d);
        }
        d -= down;
        corner(x + radius, y + radius, pi, d.min(arc))
    };
    let side = gap.round().max(2.) as i32;
    for n in 0..count as usize {
        let (gx, gy) = at(n as f64 * step + dash + gap / 2.);
        p.fill(Rect { x: (gx - f64::from(side) / 2.).round() as i32, y: (gy - f64::from(side) / 2.).round() as i32, width: side, height: side }, 0., ground);
    }
}

/// How wide a quote's chip is, in points: as its source and first line
/// need, at most 340.
fn quote_width(quote: &Quote) -> f64 {
    let lines = super::chips::pasted_lines(quote.lines());
    (14. + Style::Entry.wide(&quote.from).max(Style::Note.wide(&quote.first()) + 8. + Style::Note.wide(&lines)) + 30.).clamp(120., QUOTE_WIDEST)
}

/// Which quotes share each row in `room` points.
fn quote_rows(quotes: &[Quote], room: f64) -> Vec<std::ops::Range<usize>> {
    let mut rows = vec![];
    let (mut start, mut used) = (0, 0.);
    for (n, quote) in quotes.iter().enumerate() {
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

/// How high the quotes over a field are, in points; none take nothing.
pub fn quotes_height(quotes: &[Quote]) -> f64 {
    // Laid out for the column's least; a wider one has fewer rows, which
    // the field takes.
    let rows = quote_rows(quotes, super::view::COLUMN - 24.).len() as f64;
    if rows == 0. { 0. } else { rows * QUOTE + (rows - 1.) * 8. }
}

/// Draws the quotes from `x` and `y` in `width` pixels: what can be
/// pressed, and how high they are, in pixels.
pub fn paint_quotes(p: &mut Paint<'_, '_>, t: &Theme, quotes: &[Quote], x: i32, y: i32, width: i32, hover: Option<&Press>) -> (Vec<(Press, Rect)>, i32) {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let c = &t.chrome;
    let mut hits = vec![];
    let rows = quote_rows(quotes, super::view::COLUMN - 24.);
    let mut top = y;
    for range in &rows {
        let mut at = x;
        for n in range.clone() {
            let Some(quote) = quotes.get(n) else { continue };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_done_with_a_message_goes_on_under_itself_in_a_narrow_column() {
        // Nor is the message cut for them where they stand over it.
        assert_eq!([widest(1000., 100.), widest(500., 200.), widest(260., 200.)], [800., 288., 208.]);
        let all = ["Don’t Send", "Edit", "Send Now"];
        assert_eq!(act_lines(&all, 400.), [all.to_vec()]);
        assert_eq!(act_lines(&all, 150.), [vec!["Don’t Send", "Edit"], vec!["Send Now"]]);
        for width in (80..400).step_by(9).map(f64::from) {
            let lines = act_lines(&all, width);
            assert_eq!(lines.concat(), all, "{width}");
            for line in &lines {
                let used = line.iter().map(|words| text::wide(Style::Message, words)).sum::<f64>() + ACTS_APART * (line.len() - 1) as f64;
                assert!(used + 8. <= width, "{width}: {line:?}");
            }
        }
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
