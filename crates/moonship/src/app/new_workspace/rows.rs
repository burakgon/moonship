//! The repositories of a project that has several, in the card of a new
//! branch's details: in the place of Start From each has a row with its tick,
//! its name and the branch it starts from there, and one that no branch can
//! start in says why under its name. More than six scroll in the card. Under
//! them stands what adds another, and what becomes of the files beside them
//! where the project's folder has no Git of its own.
use super::card::wrapped;
use super::several::Several;
use super::*;
use crate::app::{look as the, page::cut, theme::scale as size};

/// A row and what parts two of them, a line of what is said under a name or
/// under all of them, and how many rows are in sight, in points.
const ROW: f64 = 30.;
const GAP: f64 = 4.;
const LINE: f64 = 17.;
const MOST: f64 = 6.;
/// What parts a name from its tick and from its select, and the least room
/// of a name, where it needs that much.
const AFTER_TICK: f64 = 8.;
const AFTER_NAME: f64 = 10.;
const NAME: f64 = 110.;
/// The bar at the card's edge that says how far they are scrolled: how far
/// it is from them, how wide, and the least it is high.
const BAR: [f64; 3] = [10., 3., 24.];

/// A row, in pixels.
pub(super) struct Row {
    /// Its tick, and that with its name: a press on either turns it.
    square: Rect,
    pub tick: Rect,
    name: Rect,
    /// Where it starts, for one that is ticked.
    pub from: Option<Rect>,
    /// Why no branch can start there, in its lines.
    why: Vec<(Rect, String)>,
}

/// All of them, in pixels.
pub(super) struct Rows {
    /// As much of them as is in sight, how much further they go, and the bar
    /// that says so where they do.
    pub shown: Rect,
    pub most: i32,
    pub bar: Option<Rect>,
    pub each: Vec<Row>,
    /// "Add Repository…" under them.
    pub add: Rect,
    /// What becomes of the files beside them, in its lines.
    beside: Vec<(Rect, String)>,
}

/// What the link under them says.
pub(super) const ADD: &str = "Add Repository…";

impl Rows {
    /// Lays them out from `at` down, as wide as that; `scrolled` is how far,
    /// in points. With how high it all is.
    pub fn lay(several: &Several, at: Rect, scrolled: f64, scale: f64) -> (Self, i32) {
        let px = |n: f64| (n * scale).round() as i32;
        let side = px(size::CHECK);
        let after = side + px(AFTER_TICK);
        // The selects stand in one column at the end, as wide as the widest
        // needs, but for the room the names need.
        let wide = |words: &str| (Style::Quiet.wide(words) * scale).ceil() as i32 + 1;
        let names = several.ones.iter().filter(|one| one.ticked).map(|one| wide(&one.short)).max().unwrap_or(0);
        let left = (at.width - after - px(AFTER_NAME)).max(0);
        let select = several.taking().map(|one| the::select_wide(&one.select_says(), scale)).max().unwrap_or(0);
        let select = select.min(left - names.min(px(NAME)).min(left / 2)).max(0);
        let (mut each, mut y) = (Vec::new(), 0);
        for one in &several.ones {
            let row = Rect { y, height: px(ROW), ..at };
            let square = Rect { x: row.x, y: row.y + (row.height - side) / 2, width: side, height: side };
            let from = one.ticked.then(|| Rect { x: row.x + row.width - select, width: select, ..row });
            let end = from.map_or(row.x + row.width, |from| from.x - px(AFTER_NAME));
            let name = Rect { x: row.x + after, width: (end - row.x - after).max(0), ..row };
            y += row.height;
            let mut why = Vec::new();
            for line in one.why.iter().flat_map(|why| wrapped(Style::Quiet, why, at.width - after, scale)) {
                // Close under the name.
                why.push((Rect { x: name.x, y: y - px(5.), width: at.width - after + 1, height: px(LINE) }, line));
                y += px(LINE);
            }
            each.push(Row { square, tick: Rect { width: name.x + name.width - row.x, ..row }, name, from, why });
            y += px(GAP);
        }
        let whole = (y - px(GAP)).max(0);
        let high = whole.min(px(MOST * (ROW + GAP) - GAP));
        let most = whole - high;
        let by = crate::between(px(scrolled), 0, most);
        let shift = at.y - by;
        let bar = (most > 0).then(|| {
            let [from, width, least] = BAR.map(px);
            let height = (high * high / whole).max(least);
            Rect { x: at.x + at.width + from, y: at.y + (high - height) * by / most, width, height }
        });
        let down = |r: &mut Rect| r.y += shift;
        for row in &mut each {
            [&mut row.square, &mut row.tick, &mut row.name].into_iter().chain(&mut row.from).for_each(down);
            row.why.iter_mut().for_each(|(r, _)| down(r));
        }
        let mut foot = at.y + high;
        let mut line = |words_high: f64| {
            let r = Rect { y: foot, height: px(words_high), ..at };
            foot += r.height;
            r
        };
        let add = line(ROW);
        let add = Rect { width: (wide(ADD) + px(2.)).min(at.width), ..add };
        let beside = several.beside().iter().flat_map(|says| wrapped(Style::Quiet, says, at.width, scale)).map(|says| (line(LINE), says)).collect();
        (Self { shown: Rect { height: high, ..at }, most, bar, each, add, beside }, foot - at.y)
    }

    /// The part at a pixel.
    pub fn at(&self, x: f64, y: f64) -> Option<Part> {
        if self.add.contains(x, y) {
            return Some(Part::AddRepository);
        }
        if !self.shown.contains(x, y) {
            return None;
        }
        self.each.iter().enumerate().find_map(|(n, row)| {
            let from = row.from.is_some_and(|r| r.contains(x, y));
            if from { Some(Part::FromOf(n)) } else { row.tick.contains(x, y).then_some(Part::Tick(n)) }
        })
    }

    /// Its parts the keys go through, in order.
    pub fn parts(&self) -> impl Iterator<Item = Part> {
        let each = self.each.iter().enumerate().flat_map(|(n, row)| [Some(Part::Tick(n)), row.from.map(|_| Part::FromOf(n))]);
        each.flatten().chain([Part::AddRepository])
    }

    /// How much further down they have to scroll for the row `n` to be in
    /// sight, in pixels: up where it is less than nought.
    pub fn off(&self, n: usize) -> i32 {
        let Some(row) = self.each.get(n) else { return 0 };
        let foot = row.why.last().map_or(row.tick.y + row.tick.height, |(r, _)| r.y + r.height);
        (row.tick.y - self.shown.y).min(0) + (foot - self.shown.y - self.shown.height).max(0)
    }
}

impl NewWorkspace {
    /// Draws them; `area` is what the page goes on to draw in.
    pub(super) fn draw_rows(&self, p: &mut Paint<'_, '_>, theme: &Theme, rows: &Rows, area: Rect, keys: bool) {
        let c = &theme.chrome;
        let Some(several) = &self.several else { return };
        let state = |part: Part| the::State::hover(self.hover == Some(part)).focused(keys && self.focus == part);
        // Room round them for the ring of what has the keys.
        let around = p.px(3.);
        let clip = Rect { x: rows.shown.x - around, y: rows.shown.y - around, width: rows.shown.width + 2 * around, height: rows.shown.height + 2 * around };
        p.marks.push(Mark::Clip(Some(clip.within(area))));
        for (n, (row, one)) in rows.each.iter().zip(&several.ones).enumerate() {
            let tick = state(Part::Tick(n));
            the::check(p, row.square, one.ticked, tick.off(several.stays(n).is_some()), theme);
            let ink = if one.ticked { c.label } else { c.secondary };
            let name = cut(Style::Quiet, &one.short, row.name.width, p.scale);
            p.text(Rect { width: row.name.width + 1, ..row.name }, &name, Style::Quiet, Align::Start, ink);
            if let Some(from) = row.from {
                let part = Part::FromOf(n);
                let open = several.open == Some(n) && self.branches.is_some();
                the::select(p, from, &one.select_says(), state(part).focused(open || keys && self.focus == part), theme);
            }
            for (r, line) in &row.why {
                p.text(*r, line, Style::Quiet, Align::Start, c.secondary);
            }
        }
        p.marks.push(Mark::Clip(Some(area)));
        if let Some(bar) = rows.bar {
            p.fill(bar, 1.5, tint(c.secondary, 0x6e));
        }
        if keys && self.focus == Part::AddRepository {
            the::ring(p, rows.add, size::CONTROL, theme);
        }
        p.text(rows.add, ADD, Style::Title, Align::Start, if self.hover == Some(Part::AddRepository) { c.label } else { the::link_ink(theme) });
        for (r, line) in &rows.beside {
            p.text(*r, line, Style::Quiet, Align::Start, c.secondary);
        }
    }

    pub(super) fn describe_rows(&self, out: &mut String, rows: &Rows) {
        let Some(several) = &self.several else { return };
        let focus = |part: Part| if self.focus == part { " focus" } else { "" };
        for (n, (row, one)) in rows.each.iter().zip(&several.ones).enumerate() {
            // One that is scrolled out of sight is nowhere to be pressed.
            if !rows.shown.contains(f64::from(row.square.x), f64::from(row.square.y + row.square.height / 2)) {
                continue;
            }
            let fixed = if several.stays(n).is_some() { " fixed" } else { "" };
            let _ = writeln!(out, "new-tick {n} {}{} {}{fixed} {}", row.tick, focus(Part::Tick(n)), if one.ticked { "on" } else { "off" }, one.name());
            if let Some(r) = row.from {
                let _ = writeln!(out, "new-from-of {n} {r}{} {}", focus(Part::FromOf(n)), one.select_says());
            }
            for (r, line) in &row.why {
                let _ = writeln!(out, "new-tick-why {n} {r} {line}");
            }
        }
        if rows.most > 0 {
            let _ = writeln!(out, "new-ticks page {} {} more", rows.shown, rows.most);
        }
        let _ = writeln!(out, "button new-add {}{} {ADD}", rows.add, focus(Part::AddRepository));
        for (r, line) in &rows.beside {
            let _ = writeln!(out, "new-beside page {r} {line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::several::tests::with_more;
    use super::*;

    /// Each has its tick at the left and where it starts at the right, in one
    /// column, whatever the names are and however little room there is; what
    /// one says stands under its name, over the next.
    #[test]
    fn the_rows_stand_in_columns_and_nothing_overlaps() {
        for names in [&[][..], &["customer-notifications-service", "İstanbul-şubesi-uygulaması"][..], &["ui", "docs", "jobs", "mail", "maps"][..]] {
            let each = with_more(names);
            for (width, scale) in [220, 300, 420, 560].into_iter().flat_map(|width| [1., 1.5, 2.].map(|scale| (width, scale))) {
                let at = Rect { x: 40, y: 300, width: (f64::from(width) * scale) as i32, height: 0 };
                let (rows, high) = Rows::lay(&each, at, 0., scale);
                assert_eq!(rows.each.len(), names.len() + 3);
                let inside = |r: &Rect| r.x >= at.x && r.x + r.width <= at.x + at.width + 1 && r.y >= at.y;
                let mut foot = at.y;
                for (row, one) in rows.each.iter().zip(&each.ones) {
                    assert!(row.tick.y >= foot && inside(&row.tick) && row.square.x == at.x && row.square.y > row.tick.y, "{width} at {scale}");
                    assert!(row.name.width > 0 && row.square.x + row.square.width < row.name.x, "{width} at {scale}");
                    assert_eq!(row.from.is_some(), one.ticked);
                    foot = row.tick.y + row.tick.height;
                    if let Some(from) = row.from {
                        assert!(inside(&from) && row.name.x + row.name.width < from.x && from.x + from.width == at.x + at.width, "{width} at {scale}");
                        assert_eq!(from.x, rows.each[0].from.unwrap().x, "one column, {width} at {scale}");
                    }
                    for (line, _) in &row.why {
                        assert!(inside(line) && line.x == row.name.x && line.y + line.height > foot, "{width} at {scale}");
                        foot = line.y + line.height;
                    }
                }
                assert!(rows.add.y >= rows.shown.y + rows.shown.height && rows.add.y + rows.add.height <= at.y + high, "{width} at {scale}");
            }
        }
    }

    /// Six are in sight. The keys go through all of them, and the one they
    /// come to is scrolled into sight; one that is out of it takes no press.
    #[test]
    fn more_than_six_scroll_and_the_one_gone_to_comes_into_sight() {
        let each = with_more(&["ui", "docs", "jobs", "mail", "maps", "ops"]);
        let at = Rect { x: 0, y: 100, width: 420, height: 0 };
        let (top, _) = Rows::lay(&each, at, 0., 1.);
        assert!(top.most > 0 && top.shown.height == (MOST * (ROW + GAP) - GAP) as i32);
        let parts: Vec<Part> = top.parts().collect();
        assert_eq!(parts[..4], [Part::Tick(0), Part::FromOf(0), Part::Tick(1), Part::FromOf(1)]);
        assert_eq!((parts[4], parts.last()), (Part::Tick(2), Some(&Part::AddRepository)));
        let last = each.ones.len() - 1;
        assert_eq!((top.off(0), top.off(last)), (0, top.most));
        let middle = |r: Rect| (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2));
        let (x, y) = middle(top.each[last].square);
        assert_ne!(top.at(x, y), Some(Part::Tick(last)));
        // At the edge of the card a bar says that there are more, and how far
        // they are scrolled.
        let bar = top.bar.unwrap();
        assert!(bar.x > at.x + at.width && bar.y == top.shown.y && bar.height < top.shown.height);
        let (down, _) = Rows::lay(&each, at, f64::from(top.off(last)), 1.);
        let end = down.bar.unwrap();
        assert_eq!((end.height, end.y + end.height), (bar.height, down.shown.y + down.shown.height));
        let (x, y) = middle(down.each[last].square);
        assert_eq!((down.off(last), down.at(x, y)), (0, Some(Part::Tick(last))));
        assert!(down.off(0) < 0);
        // Few of them have no more room than they take.
        let (few, _) = Rows::lay(&with_more(&[]), at, 50., 1.);
        assert_eq!((few.most, few.bar.is_none(), few.each[0].tick.y), (0, true, at.y));
    }
}
