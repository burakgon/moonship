//! What a person reads in a chat stays where it is while the rows around it
//! change: what a press opened or folded stays under the pointer, what is at
//! the top of the view stays there, and where that folded away, what came
//! after it does. An answer in view stays whole as a newer one comes.

use super::code;
use super::feed::{self, Act, Body, Built, Row};
use super::rising::Rising;
use super::text::Laid;
use super::view::{Talk, chars_before, far, laid_of, place_after, text_top};
use std::ops::Range;
use std::time::{Duration, Instant};

/// How many pages of older items come by themselves, one after the other,
/// while the end is followed: a turn folded to one line fills no view,
/// however many of its steps came.
const PAGES: u8 = 4;

/// By how many rows from its top on a view is found again.
const IN_VIEW: usize = 24;

/// Where less than this of what a press opened were in sight, in points, the
/// view moves on: two steps of a turn.
const SIGHT: f64 = 56.;

/// What is known of the view between two layouts of its rows.
#[derive(Debug, Default)]
pub(super) struct Place {
    /// How high the feed was as it was laid out last, and where its first row
    /// began, from the feed's top: over it by as much as it is scrolled.
    room: f64,
    begins: f64,
    /// The row of what was pressed.
    pressed: Option<Held>,
    /// The first line in sight stays where it is as something in its text
    /// becomes higher or lower by itself.
    sight: bool,
    /// Something was opened or folded: whether the end is followed is seen
    /// once it is known where that is.
    opened: bool,
    /// The pages that came by themselves since the person moved the view.
    pages: u8,
    /// Where somebody read as the chat's program began anew, or as the chat
    /// went out of sight, until that is found in what is held then.
    back: Option<Back>,
    /// Since when the end is read.
    ended: Option<Instant>,
    /// Somebody goes to the beginning, which is still to come.
    to_top: bool,
    /// How often the person moved the view.
    moves: u64,
    /// The message they sent, which goes to the top of the view.
    pub(super) rising: Rising,
}

/// A row that stays where it is as the rows are laid out next.
#[derive(Debug)]
struct Held {
    id: String,
    part: u8,
    /// Where it is, from the feed's top on.
    y: f64,
    /// Where what a press on it opens begins.
    opens: Option<f64>,
    /// A line of its text that stays rather than its beginning: where it was
    /// written, and where it is.
    line: Option<(usize, f64)>,
}

/// What was in a view: its rows from the top on, by their items and how far
/// the view began in each, and the turn the first of them is in.
#[derive(Debug)]
struct Back {
    rows: Vec<(String, u8, f64)>,
    turn: Option<String>,
}

impl Place {
    /// The person moved the view.
    pub fn moved(&mut self) {
        (self.pages, self.back, self.to_top) = (0, None, false);
        self.moves += 1;
        self.rising.lets_go();
    }

    /// How often they did: they are where they were while it stays the same.
    pub fn moves(&self) -> u64 {
        self.moves
    }

    /// They go to the beginning, while more `comes`.
    pub fn go_to_top(&mut self, comes: bool) {
        self.to_top = comes;
    }

    pub fn goes_to_top(&self) -> bool {
        self.to_top
    }

    /// What they were on their way to is not to be had: they stay.
    pub fn ends_here(&mut self) {
        (self.back, self.to_top) = (None, false);
    }

    /// Whether what was pressed is to stay where it is.
    pub fn holds(&self) -> bool {
        self.pressed.is_some()
    }

    /// Whether the first line in sight is, as the rows are laid out this time,
    /// and nothing that was pressed.
    pub fn holds_sight(&mut self) -> bool {
        std::mem::take(&mut self.sight) && !self.holds()
    }

    /// For tests: the end is read for a minute.
    #[cfg(all(test, target_os = "linux"))]
    pub fn read_on(&mut self) {
        self.ended = self.ended.map(|since| since - Duration::from_secs(60));
    }

    /// Whether the end is read since `long`, and nothing is on its way back
    /// to a place.
    pub fn ended(&self, long: Duration) -> bool {
        self.back.is_none() && self.pressed.is_none() && self.ended.is_some_and(|since| since.elapsed() >= long)
    }
}

/// Where the view begins in the rows `after`, so that what was read of those
/// `before` from `top` on, in a view `room` high, is where it was. The row at
/// the top stays there. Where it folded away, or is cut before what was read
/// of it, the next one that is left does, if it was in view; else the line
/// the rest folded into is at the top.
fn kept(before: &[Row], after: &[Row], top: f64, room: f64) -> Option<f64> {
    let is = |a: &Row, b: &Row| a.id == b.id && a.part == b.part;
    let at = before.partition_point(|row| row.y + row.height <= top).min(before.len().checked_sub(1)?);
    let left = |was: &Row| after.iter().position(|now| is(now, was));
    let reaches = |was: &Row| left(was).filter(|now| was.y >= top || after[*now].height > top - was.y);
    let Some((was, now)) = before[at..].iter().find_map(|was| Some((was, reaches(was)?))) else {
        // Nothing after it is left: the line it folded into, after what is.
        let now = before[..at].iter().rev().find_map(left)?;
        return Some(after.get(now + 1).unwrap_or(&after[now]).y);
    };
    if was.y < top + room {
        return Some(after[now].y + top - was.y);
    }
    let new = |row: &&Row| !before.iter().any(|was| is(was, row));
    Some(after[..now].iter().rev().take_while(new).last().unwrap_or(&after[now]).y)
}

/// Where the line that was `y` under the start of the text `then` is in the
/// same text laid out anew as `now`.
fn line_kept(then: &Laid, now: &Laid, y: f64) -> Option<f64> {
    let n = then.lines.iter().position(|line| line.y + line.height > y)?;
    let (line, _) = place_after(now, chars_before(then, n, 0));
    Some(now.lines.get(line)?.y + y - then.lines[n].y)
}

/// How far a view `room` high moves on as a press opens something `high`
/// that begins `at`. What was pressed stays where it is; only what would open
/// under the view's end, as at the last line of a conversation, is brought
/// into sight, by half the view at most.
fn into_sight(at: f64, high: f64, room: f64) -> f64 {
    let seen = room - at;
    if high > 0. && seen < high.min(SIGHT) { high.min(room / 2.) - seen } else { 0. }
}

impl Talk {
    /// The chat's program began anew, as after an update. Where it tells the
    /// same conversation again what was opened stays so, and somebody who
    /// reads further up stays there: an id is never another item's.
    pub(super) fn stay(&mut self, other: bool) {
        let rising = std::mem::take(&mut self.place).rising;
        if other {
            self.opened = feed::Opened { shows: self.opened.shows, hides: self.opened.hides.clone(), ..Default::default() };
            self.follow = true;
            return;
        }
        self.place.rising = rising;
        self.opened.coming = None;
        self.opened.unloaded.clear();
        self.opened.rev += 1;
        self.leave_place();
    }

    /// Keeps what somebody who reads further up has in view, to stand there
    /// again once the rows are others.
    pub(super) fn leave_place(&mut self) {
        let Some((_, built)) = self.built.as_ref().filter(|_| !self.follow) else { return };
        let at = built.rows.partition_point(|row| row.y + row.height <= self.top);
        // The turn it is in, by the line that opened it: under its message.
        let over = built.rows[..built.rows.len().min(at + 1)].iter().rev().take_while(|row| !matches!(row.body, Body::Bubble { .. }));
        let turn = over.into_iter().find_map(|row| if let Some(Act::Turn(turn) | Act::Part(turn, _)) = &row.act { Some(turn.clone()) } else { None });
        let rows = built.rows[at..].iter().take(IN_VIEW).map(|row| (row.id.clone(), row.part, self.top - row.y)).collect();
        self.place.back = Some(Back { rows, turn });
    }

    /// Whether what was read before lies in pages that are still to come.
    pub(super) fn back_is_far(&self) -> bool {
        let Some(back) = &self.place.back else { return false };
        let first = back.turn.as_ref().or(back.rows.first().map(|(id, ..)| id));
        self.conv.ready && first.is_some_and(|id| far(&self.conv, id))
    }

    /// Stands again where somebody read before the chat's program began anew,
    /// once that is here; at the end where nothing of it is left.
    pub(super) fn back_to_place(&mut self, width: f64) {
        if !self.conv.ready || self.place.back.is_none() || self.back_is_far() {
            return;
        }
        let Some(back) = self.place.back.take() else { return };
        // The steps of a turn that stood open are asked for first.
        let opened = back.turn.as_ref().filter(|turn| self.stands_open(turn)).map_or_else(Vec::new, |turn| feed::together(&self.conv, turn));
        if opened.iter().filter(|turn| self.misses(turn)).count() > 0 {
            self.place.back = Some(back);
            return;
        }
        let now = &self.rows(width).rows;
        let found = back.rows.iter().find_map(|(id, part, over)| Some(now.iter().find(|row| (&row.id, row.part) == (id, *part))?.y + over));
        (self.top, self.follow) = (found.unwrap_or(self.top), found.is_none());
    }

    /// What was pressed stays where it is as it opens or folds; a text that
    /// was cut goes on where it was cut.
    pub(super) fn hold_pressed(&mut self, act: &Act) {
        let Some((_, built)) = &self.built else { return };
        let Some(at) = built.rows.iter().position(|row| row.act.as_ref() == Some(act)) else { return };
        let goes_on = matches!(act, Act::Whole(id) if self.opened.whole.contains(id));
        let text = at.checked_sub(1).map(|over| &built.rows[over]).filter(|text| goes_on && text.id == built.rows[at].id);
        let row = text.unwrap_or(&built.rows[at]);
        let opens = if text.is_some() { row.y + row.height } else { built.rows[at].y + built.rows[at].height };
        self.place.pressed = Some(Held { id: row.id.clone(), part: row.part, y: row.y + self.place.begins, opens: Some(opens + self.place.begins), line: None });
    }

    /// A block in the text of item `id` is laid out anew: its head stays where
    /// it is, and where that lies over lines further down, the first of those
    /// under it does.
    pub(super) fn hold_block(&mut self, id: &str) {
        let begins = self.place.begins;
        let row = self.built.as_ref().and_then(|(_, built)| built.rows.iter().find(|row| row.id == id && row.part == 0));
        let Some((row, laid)) = row.and_then(|row| Some((row, laid_of(row)?))) else { return };
        let top = row.y + text_top(row) + begins;
        let line = code::over(laid, -top).and_then(|(_, at)| laid.lines.iter().find(|line| line.y >= at + code::HEAD));
        let line = line.and_then(|line| Some((line.runs.first()?.src, top + line.y)));
        self.place.pressed = Some(Held { id: row.id.clone(), part: row.part, y: row.y + begins, opens: None, line });
    }

    /// Something in the text of item `id` is laid out anew: the line that was
    /// written at `src` stays where it is.
    pub(super) fn hold_line(&mut self, id: &str, src: usize) {
        let begins = self.place.begins;
        let Some((_, built)) = &self.built else { return };
        let line = |row: &Row| laid_of(row)?.lines.iter().find(|line| line.runs.first().is_some_and(|run| run.src == src)).map(|line| (row.part, row.y, row.y + text_top(row) + line.y));
        let found = built.rows.iter().filter(|row| row.id == id).find_map(line);
        if let Some((part, y, line)) = found {
            self.place.pressed = Some(Held { id: id.to_owned(), part, y: y + begins, opens: None, line: Some((src, line + begins)) });
        }
    }

    /// The same where nobody is at it: what is read stays where it is.
    pub(super) fn hold_sight(&mut self) {
        self.place.sight = true;
    }

    /// What stands under the box of step `id` stays where it is, as more of
    /// what it printed comes over it.
    pub(super) fn hold_under(&mut self, id: &str) {
        let Some((_, built)) = &self.built else { return };
        let Some(at) = built.rows.iter().position(|row| row.id == id && row.part == 1) else { return };
        if let Some(next) = built.rows.get(at + 1) {
            self.place.pressed = Some(Held { id: next.id.clone(), part: next.part, y: next.y + self.place.begins, opens: None, line: None });
        }
    }

    /// The same as what was opened before comes only now, where it is in view.
    pub(super) fn hold_opening(&mut self, act: &Act) {
        let row = self.built.as_ref().and_then(|(_, built)| built.rows.iter().find(|row| row.act.as_ref() == Some(act)));
        if row.is_some_and(|row| (0. ..self.place.room).contains(&(row.y + self.place.begins))) {
            self.hold_pressed(act);
        }
    }

    /// An answer in view as a newer one comes stays whole: only the newest is
    /// never folded for being long.
    pub(super) fn keep_whole(&mut self) {
        let Some((_, built)) = &self.built else { return };
        let Some(was) = built.newest.as_deref().filter(|was| feed::newest(&self.conv) != Some(was)) else { return };
        let in_view = |row: &Row| row.y < self.top + self.place.room && row.y + row.height > self.top;
        if built.rows.iter().any(|row| row.id == was && row.part == 0 && in_view(row)) {
            self.opened.kept.insert(was.to_owned());
        }
    }

    /// Moves the view to where what was read is in the rows there are now;
    /// `same` where the column is as wide, and the text as large, as it was.
    pub(super) fn keep_place(&mut self, before: &mut Built, same: bool) {
        let Some((_, built)) = &mut self.built else { return };
        let named = |rows: &[Row], id: &str, part: u8| rows.iter().position(|row| row.id == id && row.part == part);
        if let Some(held) = self.place.pressed.take()
            && let Some(now) = named(&built.rows, &held.id, held.part)
        {
            let row = &built.rows[now];
            let line = held.line.and_then(|(src, y)| laid_of(row)?.lines.iter().rev().find(|line| line.runs.first().is_some_and(|run| run.src <= src)).map(|line| row.y + text_top(row) + line.y - y));
            (self.top, self.follow, self.place.opened) = (line.unwrap_or(row.y - held.y), false, true);
            if let Some(opens) = held.opens {
                let more = (built.height - built.foot) - (before.height - before.foot);
                let by = into_sight(opens, more, self.place.room);
                self.top += by;
                if by != 0. {
                    self.place.rising.lets_go();
                }
            }
            return;
        }
        if self.follow {
            return;
        }
        let (top, room) = (self.top, self.place.room);
        if same {
            self.top = kept(&before.rows, &built.rows, top, room).unwrap_or(top);
            return;
        }
        // Every row is as high as another now: the first that begins in the
        // view stays, or the line at its top of a text that fills it.
        let at = before.rows.partition_point(|row| row.y + row.height <= top);
        if let Some(was) = before.rows.get_mut(at).filter(|was| was.y < top && was.y + was.height >= top + room)
            && let Some(now) = named(&built.rows, &was.id, was.part)
        {
            let now = &mut built.rows[now];
            Self::ready_row(was, true, &self.conv, &mut self.cache, &self.opened);
            Self::ready_row(now, true, &self.conv, &mut self.cache, &self.opened);
            if let (Some(then), Some(laid)) = (laid_of(was), laid_of(now))
                && let Some(y) = line_kept(then, laid, top - was.y - text_top(was))
            {
                self.top = now.y + text_top(now) + y;
                return;
            }
        }
        let first = before.rows.iter().find(|row| row.y >= top).or(before.rows.last());
        if let Some((was, now)) = first.and_then(|was| Some((was, named(&built.rows, &was.id, was.part)?))) {
            self.top = built.rows[now].y + top - was.y;
        }
    }

    /// What is read as it stands now, where none of the rows before `changed`
    /// becomes another: the place of the last of those, and the rows from it
    /// on until all that is read and all that can change is in them. None
    /// where nothing over the view, or in it, does.
    pub(super) fn read_rows(&self, built: &Built, changed: &Range<usize>) -> Option<(usize, Vec<Row>)> {
        let at = built.rows.partition_point(|row| row.y + row.height <= self.top);
        if self.follow || at < changed.start {
            return None;
        }
        let over = changed.start.saturating_sub(1);
        let end = built.rows.partition_point(|row| row.y < self.top + self.place.room).max(changed.end) + 1;
        let bare = |row: &Row| Row { id: row.id.clone(), body: Body::New, act: None, ..*row };
        Some((over, built.rows[over..end.min(built.rows.len())].iter().map(bare).collect()))
    }

    /// Moves the view to where `read` is in the rows there are now.
    pub(super) fn keep_read(&mut self, (over, before): (usize, Vec<Row>)) {
        let Some((_, built)) = &self.built else { return };
        self.top = kept(&before, &built.rows[over.min(built.rows.len())..], self.top, self.place.room).unwrap_or(self.top);
    }

    /// The feed is laid out in a room `room` high.
    pub(super) fn place_in(&mut self, room: f64) {
        self.place.room = room;
    }

    /// It is known where the view stands: its first row begins `begins` under
    /// the feed's top, and the end is at `end`. That is followed again once
    /// what was opened over it folded.
    pub(super) fn placed(&mut self, begins: f64, end: f64) {
        self.place.begins = begins;
        if std::mem::take(&mut self.place.opened) {
            self.follow = end - self.top <= 1.;
            if self.follow {
                self.reading.at_end(&self.conv);
            }
        }
        self.place.ended = self.follow.then(|| self.place.ended.unwrap_or_else(Instant::now));
    }

    /// Where the first row begins, from the feed's top.
    pub(super) fn begins(&self) -> f64 {
        self.place.begins
    }

    /// Whether another page of older items is asked for by itself, the view
    /// being at the first of those held or, where it is `filled`, not.
    pub(super) fn another_page(&mut self, filled: bool) -> bool {
        if filled {
            self.place.pages = 0;
            return false;
        }
        let more = !self.follow || self.place.pages < PAGES;
        self.place.pages += u8::from(more && self.follow);
        more
    }
}

#[cfg(test)]
mod tests {
    use super::super::feed::Body;
    use super::super::text::{Ink, markdown};
    use super::*;

    /// Rows one under the other, each by its name and how high it is.
    fn rows(of: &[(&str, f64)]) -> Vec<Row> {
        let mut y = 0.;
        let row = |&(id, height): &(&str, f64)| {
            let row = Row { id: id.into(), part: 0, y, height, x: 0., width: 400., body: Body::Foot { actions: Vec::new() }, act: None, lay: None };
            y += height;
            row
        };
        of.iter().map(row).collect()
    }

    #[test]
    fn what_is_read_stays_as_what_is_around_it_grows_folds_and_goes() {
        let before = rows(&[("u", 40.), ("s1", 28.), ("s2", 28.), ("s3", 28.), ("x", 300.), ("s4", 28.)]);
        // Where the row `id` is in the view, of a view that began at `top`.
        let at = |after: &[(&str, f64)], top: f64, id: &str| {
            let after = rows(after);
            let now = kept(&before, &after, top, 200.).unwrap();
            after.iter().find(|row| row.id == id).unwrap().y - now
        };
        // Older ones come over it, and the text that is read grows under it.
        let more = [("u0", 90.), ("u", 40.), ("s1", 28.), ("s2", 28.), ("s3", 28.), ("x", 700.), ("s4", 28.)];
        assert_eq!((at(&more, 60., "s1"), at(&more, 200., "x")), (-20., -76.));
        // It is cut before what is read of it: what stands under it stays.
        let cut = [("u", 40.), ("s1", 28.), ("s2", 28.), ("s3", 28.), ("x", 60.), ("s4", 28.)];
        assert_eq!(at(&cut, 300., "s4"), 124.);
        // The turn ends as its second step is read, and the steps fold into a
        // line: the answer, which was in view, is where it was.
        let folded = [("u", 40.), ("t", 28.), ("x", 300.), ("foot", 28.)];
        assert_eq!(at(&folded, 70., "x"), 54.);
        // An answer that was further down is not: the line is at the top.
        let long = rows(&[("u", 40.), ("s1", 28.), ("s2", 28.), ("s3", 900.), ("x", 300.)]);
        let after = rows(&[("u", 40.), ("t", 28.), ("p", 60.), ("x", 300.)]);
        assert_eq!(kept(&long, &after, 70., 200.), Some(40.));
        // So it is where nothing came after what was read.
        let stopped = rows(&[("u", 40.), ("t", 28.)]);
        assert_eq!(kept(&before[..4], &stopped, 70., 200.), Some(40.));
        assert_eq!(kept(&before, &rows(&[]), 70., 200.), None);
        assert_eq!(kept(&[], &before, 0., 200.), None);
    }

    #[test]
    fn what_a_press_opens_under_the_end_of_the_view_comes_into_sight() {
        // The last line of a conversation, at the view's end: all of what it
        // opens, and of much the half of a view.
        assert_eq!((into_sight(540., 120., 540.), into_sight(540., 900., 540.)), (120., 270.));
        // Some of it is in sight, or all: nothing moves under the pointer.
        assert_eq!((into_sight(440., 900., 540.), into_sight(500., 40., 540.)), (0., 0.));
        // Nor does it where something folds.
        assert_eq!(into_sight(540., -120., 540.), 0.);
    }

    /// The panel opens beside an answer that is longer than the feed is high.
    #[test]
    fn the_line_that_is_read_stays_as_the_column_gets_another_width() {
        let words: Vec<String> = (0..400).map(|n| format!("word{n}")).collect();
        let [wide, narrow] = [720., 380.].map(|width| markdown(&words.join(" "), false, width, Ink::Label));
        let first = |laid: &Laid, y: f64| laid.lines.iter().find(|line| line.y + line.height > y).map(feed::line_text).unwrap();
        for y in [0., wide.lines[7].y + 3., wide.lines[20].y] {
            let said = first(&wide, y);
            let now = line_kept(&wide, &narrow, y).unwrap();
            assert!(first(&narrow, now).contains(said.split(' ').next().unwrap()), "{said:?} at {now}");
        }
    }
}
