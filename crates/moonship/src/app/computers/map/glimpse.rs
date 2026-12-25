//! A small window onto the map, for a card that speaks of one phone: its
//! computers over it and what is to change between them. It only shows; what
//! can be pressed is beside it.

use super::{FADED, NAME_LINE, PALE, blend, draw_strand, in_two, places, sign};
use crate::app::{
    card::{Paint, tint},
    curve::Curve,
    glyphs::Style,
    icons::Icon,
    look,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use crate::network::picture::Kind;
use std::fmt::Write as _;

/// How a computer stands to the phone the card speaks of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    /// They are connected once the person says so.
    New,
    /// They are, and stay so.
    Kept,
    /// They are no longer.
    Gone,
}

/// A device as it is shown here: its sign and what it is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub kind: Kind,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glimpse {
    pub phone: Shown,
    pub computers: Vec<(Shown, Tie)>,
}

/// A tile, with a name in one line, and what parts it from the next, in
/// points: two of them are as wide as a card's picture.
const WIDE: f64 = 95.;
const HIGH: f64 = 60.;
const GAP: f64 = 8.;
/// The room for a tile's name.
const NAME: f64 = WIDE - 8.;

/// One tile of the upper row: a computer, or how many more there are.
#[derive(Debug, PartialEq)]
enum Over<'a> {
    One(&'a Shown, Tie),
    More(usize, Tie),
}

impl Over<'_> {
    fn name(&self) -> String {
        match self {
            Over::One(shown, _) => shown.name.clone(),
            Over::More(count, _) => format!("{count} more"),
        }
    }
}

impl Glimpse {
    /// How wide it is with a tile for each computer, in points.
    pub fn wide(&self) -> f64 {
        self.computers.len() as f64 * (WIDE + GAP) - GAP
    }

    /// How high it stands well, in points: its two rows, and between them
    /// the room in which its lines are seen to go from one to the other.
    pub fn high(&self) -> f64 {
        2. * self.tall() + 46.
    }

    /// How high its tiles are, in points: all as the longest name wants it.
    fn tall(&self) -> f64 {
        let names = self.computers.iter().map(|(shown, _)| &shown.name).chain([&self.phone.name]);
        if names.into_iter().any(|name| in_two(name, Style::Section, NAME).len() > 1) { HIGH + NAME_LINE } else { HIGH }
    }

    /// Who has a tile where so many fit: the last is for all that have none.
    fn over(&self, fit: usize) -> Vec<Over<'_>> {
        let all = self.computers.iter().map(|(shown, tie)| Over::One(shown, *tie));
        if self.computers.len() <= fit {
            return all.collect();
        }
        let shown = fit.saturating_sub(1);
        let rest = &self.computers[shown..];
        // Of those that have no tile, what changes is said.
        let tie = [Tie::New, Tie::Gone].into_iter().find(|tie| rest.iter().any(|(_, one)| one == tie)).unwrap_or(Tie::Kept);
        all.take(shown).chain([Over::More(rest.len(), tie)]).collect()
    }

    /// The tiles in `frame`: the upper row, and the phone under it. All are
    /// as high as the longest name wants it.
    fn lay_out(&self, frame: Rect, scale: f64) -> (Vec<(Over<'_>, Rect)>, Rect) {
        let px = |points: f64| (points * scale).round() as i32;
        let (wide, gap) = (px(WIDE), px(GAP));
        let fit = ((frame.width + gap) / (wide + gap)).max(1) as usize;
        let over = self.over(fit);
        let two = over.iter().map(Over::name).chain([self.phone.name.clone()]).any(|name| in_two(&name, Style::Section, NAME).len() > 1);
        let high = px(if two { HIGH + NAME_LINE } else { HIGH });
        let whole = over.len() as i32 * (wide + gap) - gap;
        let left = frame.x + (frame.width - whole) / 2;
        let tile = |x: i32, y: i32| Rect { x, y, width: wide, height: high };
        let row = over.into_iter().enumerate().map(|(n, one)| (one, tile(left + n as i32 * (wide + gap), frame.y))).collect();
        (row, tile(frame.x + (frame.width - wide) / 2, frame.y + frame.height - high))
    }

    pub fn draw(&self, p: &mut Paint<'_, '_>, frame: Rect, theme: &Theme) {
        let c = &theme.chrome;
        let ground = theme.plane(2);
        let (row, phone) = self.lay_out(frame, p.scale);
        let pen = places::pen(p.scale);
        let centre = |r: Rect| f64::from(r.x) + f64::from(r.width / 2);
        // Each line has a port of its own at the phone.
        let step = (9. * p.scale).min(f64::from(phone.width) * 0.7 / row.len().max(1) as f64);
        for (n, (over, r)) in row.iter().enumerate() {
            let (Over::One(_, tie) | Over::More(_, tie)) = over;
            let from = (centre(*r), f64::from(r.y + r.height));
            let to = (centre(phone) + ((n as f64 - (row.len() as f64 - 1.) / 2.) * step).round(), f64::from(phone.y));
            let bend = (to.1 - from.1) * 0.55;
            let way = Curve { from, out: (from.0, from.1 + bend), into: (to.0, to.1 - bend), to }.into();
            let (ink, dashed) = match tie {
                Tie::New => (c.status[2], true),
                Tie::Kept => (blend(ground, c.label, 0.42), false),
                Tie::Gone => (blend(ground, c.label, PALE), true),
            };
            draw_strand(p, &way, 1., dashed, pen, tint(ink, 0xff));
        }
        let mut tile = |r: Rect, icon: Icon, name: &str, faded: bool| {
            p.fill(r, 11., tint(ground, 0xff));
            look::edge(p, r, 11., theme.edge());
            let ink = if faded { blend(ground, c.label, FADED + 0.2) } else { c.label };
            p.sized(Rect { height: p.px(36.), ..r }, icon, 22., ink);
            for (n, line) in in_two(name, Style::Section, NAME).iter().enumerate() {
                p.text(Rect { x: r.x + p.px(3.), y: r.y + p.px(36. + NAME_LINE * n as f64), width: r.width - 2 * p.px(3.), height: p.px(16.) }, line, Style::Section, Align::Center, ink);
            }
        };
        for (over, r) in &row {
            let (icon, tie) = match over {
                Over::One(shown, tie) => (sign(shown.kind), tie),
                Over::More(_, tie) => (Icon::Desktop, tie),
            };
            tile(*r, icon, &over.name(), *tie == Tie::Gone);
        }
        tile(phone, sign(self.phone.kind), &self.phone.name, false);
    }

    /// Its devices and lines in words, for tests and for whoever cannot see
    /// it.
    pub fn describe(&self, frame: Rect, scale: f64) -> String {
        let (row, phone) = self.lay_out(frame, scale);
        let mut text = format!("glimpse {frame}\nglimpse-phone {phone} {} | {}\n", self.phone.kind.word(), self.phone.name);
        for (over, r) in &row {
            let (Over::One(_, tie) | Over::More(_, tie)) = over;
            let tie = match tie {
                Tie::New => "new",
                Tie::Kept => "kept",
                Tie::Gone => "gone",
            };
            let _ = writeln!(text, "glimpse-computer {r} {tie} | {}", over.name());
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glimpse(computers: usize) -> Glimpse {
        let shown = |kind, name: String| Shown { kind, name };
        let tie = |n: usize| if n == 0 { Tie::Kept } else { Tie::New };
        Glimpse { phone: shown(Kind::Phone, "iPhone 17 Pro".into()), computers: (0..computers).map(|n| (shown(Kind::Desktop, format!("pc-{n}")), tie(n))).collect() }
    }

    #[test]
    fn those_that_have_no_tile_are_counted_in_the_last_one() {
        for (computers, width, shown, more) in [(1, 200, 1, 0), (2, 200, 2, 0), (4, 200, 1, 3), (4, 444, 4, 0), (12, 444, 3, 9)] {
            for scale in [1., 1.45, 2.] {
                let glimpse = glimpse(computers);
                let frame = Rect { x: 30, y: 40, width: (f64::from(width) * scale) as i32, height: (190. * scale) as i32 };
                let (row, phone) = glimpse.lay_out(frame, scale);
                let ones = row.iter().filter(|(over, _)| matches!(over, Over::One(..))).count();
                let rest = row.iter().find_map(|(over, _)| if let Over::More(count, _) = over { Some(*count) } else { None }).unwrap_or(0);
                assert_eq!((ones, rest), (shown, more), "{computers} in {width}");
                for (at, (_, r)) in row.iter().enumerate() {
                    assert!(r.x >= frame.x && r.x + r.width <= frame.x + frame.width && r.y + r.height < phone.y);
                    assert!(row[at + 1..].iter().all(|(_, other)| other.x >= r.x + r.width));
                }
                assert!(phone.y + phone.height <= frame.y + frame.height);
            }
        }
        // A long name takes a second line, and all tiles are as high then.
        let mut long = glimpse(2);
        long.phone.name = "A phone with a rather long name".into();
        let frame = Rect { x: 0, y: 0, width: 400, height: 400 };
        let high = |glimpse: &Glimpse| {
            let (row, phone) = glimpse.lay_out(frame, 2.);
            assert!(row.iter().all(|(_, r)| r.height == phone.height && r.y + r.height + 60 < phone.y));
            phone.height
        };
        assert!(high(&long) > high(&glimpse(2)));
        // What changes is told also of those that are only counted.
        let last = |glimpse: &Glimpse| match glimpse.over(4).pop() {
            Some(Over::More(_, tie)) => Some(tie),
            _ => None,
        };
        assert_eq!(last(&glimpse(12)), Some(Tie::New));
        let mut leaves = glimpse(12);
        leaves.computers.iter_mut().for_each(|(_, tie)| *tie = Tie::Kept);
        assert_eq!(last(&leaves), Some(Tie::Kept));
        leaves.computers[11].1 = Tie::Gone;
        assert_eq!(last(&leaves), Some(Tie::Gone));
    }
}
