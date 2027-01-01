//! Where everything on the map stands: the tiles of the devices, the ports
//! their lines leave them by, and the lines. It follows from the network,
//! the room and the scale alone, and is measured from the map's own corner,
//! so that it is the same wherever the page is scrolled to.
//!
//! Above stand the computers, below the phones, each row in the middle. The
//! next of a row comes to the right of those there, the one after it to
//! their left: nobody changes places with another when one comes. A row with
//! nobody in it yet shows with a pale tile where the first will stand.
//!
//! Where there are many lines, those that say the same are one: phones that
//! have all computers hang on one line that runs between the rows, and so do
//! many computers, on one from this computer over their heads.

use crate::app::{
    curve::{Curve, Point, Way},
    sidebar::Rect,
};
use crate::network::picture::{How, Id, Line, Picture};

/// The two rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    Computers,
    Phones,
}

/// What a tile is of: a device, or the first one of a row that has none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Device(Id),
    More(Row),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub what: What,
    pub rect: Rect,
}

/// A line, from the first of its ends to the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub ends: [Id; 2],
    pub how: How,
    /// Its own way: also of one that is a part of a line many share, for
    /// when it is shown by itself.
    pub way: Way,
    /// Whether it is a part of one, as long as nobody asks for it alone.
    pub shared: bool,
}

/// A line that many share: it runs across, and a short one leads from it to
/// each device that hangs on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shared {
    /// How high it runs.
    y: f64,
    /// Who hangs on it, from left to right: where the short line is, and how
    /// high it ends, under the device's tile.
    stems: Vec<(Id, f64, f64)>,
    /// How round it turns into the short ones at its two ends.
    round: f64,
}

/// What a shared line is of some of those that hang on it: the line across,
/// which turns into the short ones of the outermost two, and the short ones
/// of the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strung {
    pub across: Option<Way>,
    pub stems: Vec<(Id, Way)>,
}

impl Shared {
    /// It as far as it joins `some` of them.
    pub fn of(&self, some: impl Fn(&Id) -> bool) -> Strung {
        let those: Vec<&(Id, f64, f64)> = self.stems.iter().filter(|(id, ..)| some(id)).collect();
        let ([first, .., last], y) = (those.as_slice(), self.y) else { return Strung::default() };
        let (left, right) = (first.1, last.1);
        // Two at the same end, one over the other, are one upright line, and
        // the one across begins there.
        let alone = |x: f64| those.iter().filter(|(_, at, _)| (at - x).abs() < self.round).count() == 1;
        let (mut points, mut turned) = (Vec::new(), Vec::new());
        if alone(left) {
            points.push((left, first.2));
            turned.push(&first.0);
        }
        points.extend([(left, y), (right, y)]);
        if alone(right) {
            points.push((right, last.2));
            turned.push(&last.0);
        }
        let across = (right - left > 0.5).then(|| Way::through(&points, self.round));
        let stems = those.iter().filter(|(id, ..)| !turned.contains(&id)).map(|(id, x, end)| (id.clone(), Curve::line((*x, *end), (*x, y)).into())).collect();
        Strung { across, stems }
    }

    /// The way along it from one device to another.
    pub fn way(&self, one: &Id, other: &Id) -> Option<Way> {
        let (from, start) = self.stem(one)?;
        let (to, end) = self.stem(other)?;
        Some(Way::through(&[(from, start), (from, self.y), (to, self.y), (to, end)], self.round))
    }

    /// Where a device's short line is, and where it ends.
    fn stem(&self, of: &Id) -> Option<(f64, f64)> {
        self.stems.iter().find(|(id, ..)| id == of).map(|(_, x, end)| (*x, *end))
    }

    /// The middle of a device's short line.
    pub fn at(&self, id: &Id) -> Option<Point> {
        self.stem(id).map(|(x, end)| (x, (self.y + end) / 2.))
    }

    /// Whose short line is nearest to a point, and how far that is.
    pub fn near(&self, (x, y): Point) -> Option<(&Id, f64)> {
        let far = |at: f64, end: f64| (x - at).hypot((y - crate::between(y, end.min(self.y), end.max(self.y))).abs());
        self.stems.iter().map(|(id, at, end)| (id, far(*at, *end))).min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// The map laid out, in pixels from its own corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub width: i32,
    pub height: i32,
    /// Those of the upper row, then those of the lower one, each as they are
    /// told; the pale one of a row comes last in it, where it has one.
    pub tiles: Vec<Tile>,
    /// Where each row is from top to bottom: its top and how high it is.
    pub rows: [(i32, i32); 2],
    pub wires: Vec<Wire>,
    /// The line over the computers, from this one to the others, and the one
    /// under them, for the phones: where there are so many.
    pub over: Option<Shared>,
    pub under: Option<Shared>,
    /// Where a line could be and is not: shown while one of its ends is
    /// chosen.
    pub loose: Vec<([Id; 2], Way)>,
    /// From this computer to where the first other one will stand, and the
    /// first phone.
    pub invites: Vec<Way>,
    /// How far each row goes on past its left and past its right end, where
    /// not all of it is seen.
    pub hidden: [(f64, f64); 2],
    /// How far each is scrolled, as far as it can be.
    pub scrolled: [f64; 2],
    /// Whether the tiles are the smaller ones, of a row with many.
    pub small: bool,
}

/// How wide a line is, in points.
pub const PEN: f64 = 2.;

/// The room kept at both ends of a row.
const MARGIN: f64 = 16.;

/// How far a line goes on under the tile it comes to: its round end is not
/// seen.
const UNDER: f64 = 4.;

/// How many lines between phones and computers are read one by one: with
/// more, those of phones that have all computers are one.
const READ: usize = 8;

/// How many computers have an arch each from this one: with more, one line
/// leads to all of them.
const ARCHES: usize = 4;

/// What the tiles and the room about them measure, in points: the room over
/// the upper row is that of the lines between computers.
struct Sizes {
    wide: f64,
    high: f64,
    gap: f64,
    over: f64,
    between: f64,
}

/// How high the map is, in points, in a window as most are and in a low one.
pub fn high(low: bool) -> f64 {
    if low { 284. } else { 336. }
}

impl Sizes {
    /// The smaller tiles are as high as the others, as a long name takes two
    /// lines in them; only in a low window the lines need that room more.
    fn of(small: bool, low: bool) -> Sizes {
        let (wide, tall, gap) = match (small, low) {
            (true, true) => (90., 78., 8.),
            (true, false) => (90., 92., 8.),
            (false, _) => (128., 92., 14.),
        };
        let (over, foot) = if low { (46., 8.) } else { (44., 12.) };
        Sizes { wide, high: tall, gap, over, between: high(low) - over - foot - 2. * tall }
    }

    fn pitch(&self) -> f64 {
        self.wide + self.gap
    }

    /// Whether so many beside each other fit in `room`, both in points.
    fn fits(&self, count: usize, room: f64) -> bool {
        count as f64 * self.pitch() - self.gap <= room - 2. * MARGIN
    }
}

/// Where the `n`th of a row stands, in tiles from the first: the second to
/// its right, the third to its left.
fn slot(n: usize) -> i32 {
    let far = n.div_ceil(2) as i32;
    if n % 2 == 1 { far } else { -far }
}

/// How far a row is moved from where its first tile is in the middle, all in
/// pixels, and how far it goes on past both ends, where it does. One that
/// fits stands in the middle as a whole; one that does not has its first
/// there, and is moved as far as it was `scrolled`.
fn moved((first, last): (f64, f64), half: f64, scrolled: f64) -> (f64, Option<(f64, f64)>) {
    if last - first <= 2. * half {
        return (-(first + last) / 2., None);
    }
    let to = crate::between(scrolled, half - last, -half - first);
    (to, Some((-half - first - to, to - (half - last))))
}

/// How far from the middle of its edge a tile's lines leave it, for the tile
/// at `own` and `others` from left to right, all in pixels. Each has a port
/// of its own, also one that is not connected, so that no line moves when
/// another comes. One right across has the middle, and its line is straight;
/// where there is none they stand evenly about it. They are `most` apart, or
/// as much nearer as it takes to stay within `half` of the edge.
fn ports(own: f64, others: &[f64], half: f64, most: f64) -> Vec<f64> {
    let last = others.len() as f64 - 1.;
    let across = others.iter().position(|other| (other - own).abs() < 1.).map_or(last / 2., |at| at as f64);
    let side = across.max(last - across);
    let step = if side <= 0. { 0. } else { most.min(half / side) };
    (0..others.len()).map(|at| (at as f64 - across) * step).collect()
}

/// The same where the middle is taken by the line that many share: the
/// others have the ports to its two sides.
fn beside(own: f64, others: &[f64], half: f64, most: f64) -> Vec<f64> {
    let left = others.partition_point(|other| *other < own);
    let step = most.min(half / left.max(others.len() - left).max(1) as f64);
    (0..others.len()).map(|at| (at as f64 - left as f64 + if at < left { 0. } else { 1. }) * step).collect()
}

/// The ports of the lines over the upper row, on the edge of the tile that
/// stands at `own`: a line to a nearer one is under one to a farther, so the
/// nearest leave outermost. They stand about the edge's middle.
fn arches(own: i32, others: &[i32], half: f64, most: f64) -> Vec<f64> {
    let mut order: Vec<usize> = (0..others.len()).collect();
    order.sort_by_key(|&at| if others[at] < own { (0, own - others[at]) } else { (1, own - others[at]) });
    let step = if others.len() < 2 { 0. } else { most.min(2. * half / (others.len() - 1) as f64) };
    let mut ports = vec![0.; others.len()];
    for (place, at) in order.into_iter().enumerate() {
        ports[at] = (place as f64 - (others.len() as f64 - 1.) / 2.) * step;
    }
    ports
}

/// The pen, in whole pixels.
pub fn pen(scale: f64) -> f64 {
    (PEN * scale).round().max(1.)
}

/// Where a pen's middle must be for both its edges to be on whole pixels.
fn crisp(x: f64, pen: f64) -> f64 {
    if pen % 2. == 0. { x.round() } else { (x - 0.5).round() + 0.5 }
}

/// Lays the map out in `width` pixels, `low` where the window is.
pub fn lay_out(picture: &Picture, width: i32, low: bool, scroll: [f64; 2], scale: f64) -> Stage {
    let px = |points: f64| (points * scale).round();
    let computers: Vec<&Id> = picture.computers().map(|device| &device.id).collect();
    let phones: Vec<&Id> = picture.phones().map(|device| &device.id).collect();
    let room = f64::from(width) / scale;
    // Beside a computer that is alone stands the pale one, and the one of
    // its own is in the middle for all that.
    let alone = computers.len() == 1;
    let most = phones.len().max(if alone { 3 } else { computers.len() });
    let small = low || !Sizes::of(false, false).fits(most, room);
    let sizes = Sizes::of(small, low);
    let (wide, tall, pitch) = (px(sizes.wide), px(sizes.high), px(sizes.pitch()));
    let half = (f64::from(width) / 2. - px(MARGIN)).max(wide / 2.);
    let above = px(sizes.over);
    let below = above + tall + px(sizes.between);
    let pen = pen(scale);

    let ends = |count: usize| {
        let slots = (0..count.max(1)).map(slot);
        let (least, most) = (slots.clone().min().unwrap_or(0), slots.max().unwrap_or(0));
        (f64::from(least) * pitch - wide / 2., f64::from(most) * pitch + wide / 2.)
    };
    let (upper, upper_hides) = moved(ends(computers.len()), half, scroll[0]);
    let (lower, lower_hides) = moved(ends(phones.len()), half, scroll[1]);
    let scrolled = [upper_hides.map_or(0., |_| upper), lower_hides.map_or(0., |_| lower)];
    let tile = |by: f64, top: f64, n: usize| Rect { x: (f64::from(width) / 2. + by + f64::from(slot(n)) * pitch - wide / 2.).round() as i32, y: top as i32, width: wide as i32, height: tall as i32 };
    let middle = |tile: Rect| crisp(f64::from(tile.x) + wide / 2., pen);

    let up: Vec<Rect> = (0..computers.len()).map(|n| tile(upper, above, n)).collect();
    let down: Vec<Rect> = (0..phones.len()).map(|n| tile(lower, below, n)).collect();
    let of = |ids: &[&Id], rects: &[Rect]| ids.iter().zip(rects).map(|(id, rect)| Tile { what: What::Device((*id).clone()), rect: *rect }).collect::<Vec<_>>();
    let mut tiles = of(&computers, &up);
    // Where the first other computer and the first phone will stand. What
    // could not be read is not told as if there were none.
    let next_computer = (alone && sizes.fits(3, room)).then(|| tile(upper, above, 1));
    let next_phone = (phones.is_empty() && !computers.is_empty() && picture.unread.is_none()).then(|| tile(lower, below, 0));
    tiles.extend(next_computer.map(|rect| Tile { what: What::More(Row::Computers), rect }));
    tiles.extend(of(&phones, &down));
    tiles.extend(next_phone.map(|rect| Tile { what: What::More(Row::Phones), rect }));

    // The lines. No port is on a tile's round corner.
    let edge = wide / 2. - px(14.);
    let (step, round) = (px(11.), px(10.));
    // The places of a row from left to right, and who of it stands there.
    let by_place = |rects: &[Rect]| {
        let mut all: Vec<(f64, usize)> = rects.iter().enumerate().map(|(n, rect)| (middle(*rect), n)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all
    };
    let port = |own: f64, others: &[(f64, usize)], to: usize, ports: fn(f64, &[f64], f64, f64) -> Vec<f64>| {
        let at = others.iter().position(|one| one.1 == to)?;
        let places: Vec<f64> = others.iter().map(|one| one.0).collect();
        Some(crisp(own + ports(own, &places, edge, step)[at], pen))
    };
    let (up_order, down_order) = (by_place(&up), by_place(&down));

    // Whose lines to the computers are one.
    let all = |phone: &&Id| computers.iter().all(|computer| picture.line(phone, computer).is_some_and(Line::connected));
    let hang: Vec<usize> = (0..phones.len()).filter(|&n| all(&phones[n])).collect();
    let foot = above + tall;
    let strung = |mut stems: Vec<(Id, f64, f64)>, y: f64| {
        stems.sort_by(|a, b| a.1.total_cmp(&b.1));
        Shared { y: crisp(y, pen), stems, round }
    };
    let under = (hang.len() * computers.len() > READ).then(|| {
        let computers = computers.iter().zip(&up).map(|(id, rect)| ((*id).clone(), middle(*rect), foot - px(UNDER)));
        let phones = hang.iter().map(|&n| (phones[n].clone(), middle(down[n]), below + px(UNDER)));
        // Nearer to the computers: their many short lines are the shorter.
        strung(computers.chain(phones).collect(), foot + ((below - foot) * 0.34).round())
    });
    let over = (computers.len() > ARCHES + 1).then(|| strung(computers.iter().zip(&up).map(|(id, rect)| ((*id).clone(), middle(*rect), above + px(UNDER))).collect(), above - px(20.)));

    // From the foot of a computer to the head of a phone.
    let own_order: Vec<(f64, usize)> = down_order.iter().filter(|one| !hang.contains(&one.1)).copied().collect();
    let falls = |from: f64, to: f64| {
        // The farther it goes to the side, the longer it stays upright at
        // its ends, or it would lie down on the tiles.
        let bend = (below - foot) * (0.5 + 0.14 * ((to - from).abs() / px(420.)).min(1.));
        Curve { from: (from, foot - px(UNDER)), out: (from, foot + bend), into: (to, below - bend), to: (to, below + px(UNDER)) }
    };
    let down_from = |computer: usize, phone: usize| -> Option<Curve> {
        let from = middle(up[computer]);
        let from = if under.is_some() && !hang.contains(&phone) { port(from, &own_order, phone, beside)? } else { port(from, &down_order, phone, ports)? };
        Some(falls(from, port(middle(down[phone]), &up_order, computer, ports)?))
    };
    // From the head of this computer over those between to the head of
    // another. One goes so much higher than a nearer one that it is over it
    // from its port on, however many there are of them.
    let farthest = (1..computers.len()).map(|n| slot(n).abs()).max().unwrap_or(1);
    let rises = |from: f64, to: f64, tiles: i32| {
        let far = |tiles: i32| f64::from(tiles).powf(0.75);
        let high = (px(18. + UNDER) * far(tiles)).min((above - px(6. - UNDER)) * far(tiles) / far(farthest));
        let foot = above + px(UNDER);
        let head = foot - high * 4. / 3.;
        Curve { from: (from, foot), out: (from, head), into: (to, head), to: (to, foot) }
    };
    let up_from = |other: usize| -> Option<Curve> {
        let others: Vec<i32> = (1..computers.len()).map(slot).collect();
        let from = crisp(middle(up[0]) + arches(0, &others, edge, px(12.)).get(other.checked_sub(1)?)?, pen);
        Some(rises(from, middle(*up.get(other)?), slot(other).abs()))
    };
    // A line between two, from the first to the second, and whether it is a
    // part of one that many share.
    let find = |ids: &[&Id], id: &Id| ids.iter().position(|one| *one == id);
    let way = |one: &Id, other: &Id| -> Option<(Way, bool)> {
        match (find(&computers, one), find(&computers, other), find(&phones, one), find(&phones, other)) {
            (Some(computer), _, _, Some(phone)) => Some((down_from(computer, phone)?.into(), under.is_some() && hang.contains(&phone))),
            (_, Some(computer), Some(phone), _) => Some((down_from(computer, phone)?.back().into(), under.is_some() && hang.contains(&phone))),
            (Some(first), Some(second), ..) => match &over {
                Some(over) => Some((over.way(one, other)?, true)),
                None if first == 0 => Some((up_from(second)?.into(), false)),
                None if second == 0 => Some((up_from(first)?.back().into(), false)),
                None => None,
            },
            _ => None,
        }
    };
    let mut wires: Vec<Wire> = picture
        .lines
        .iter()
        .filter_map(|line| {
            let [one, other] = &line.ends;
            let (way, shared) = way(one, other)?;
            Some(Wire { ends: line.ends.clone(), how: line.how, way, shared: shared && line.connected() })
        })
        .collect();
    let loose = picture
        .missing()
        .into_iter()
        .filter(|[one, other]| picture.line(one, other).is_none())
        .filter_map(|[one, other]| Some(([one.clone(), other.clone()], way(one, other)?.0)))
        .collect();
    // In the order of their devices, however they are told.
    wires.sort_by_key(|wire| wire.ends.each_ref().map(|id| picture.devices.iter().position(|device| device.id == *id)));
    let mut invites = Vec::new();
    if let (Some(here), Some(next)) = (up.first(), next_computer) {
        invites.push(rises(middle(*here), middle(next), 1).into());
    }
    if let (Some(here), Some(next)) = (up.first(), next_phone) {
        invites.push(falls(middle(*here), middle(next)).into());
    }
    let rows = [above, below].map(|top| (top as i32, tall as i32));
    Stage { width, height: px(high(low)) as i32, tiles, rows, wires, over, under, loose, invites, hidden: [upper_hides.unwrap_or_default(), lower_hides.unwrap_or_default()], scrolled, small }
}

impl Stage {
    pub fn tile(&self, what: &What) -> Option<Rect> {
        self.tiles.iter().find(|tile| tile.what == *what).map(|tile| tile.rect)
    }

    pub fn device(&self, id: &Id) -> Option<Rect> {
        self.tiles.iter().find(|tile| matches!(&tile.what, What::Device(one) if one == id)).map(|tile| tile.rect)
    }

    /// Where a row is from top to bottom.
    pub fn row(&self, row: Row) -> (i32, i32) {
        self.rows[usize::from(row == Row::Phones)]
    }

    /// Whether a tile is of the upper row.
    pub fn upper(&self, what: &What) -> bool {
        self.tile(what).is_some_and(|rect| rect.y == self.rows[0].0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::made_up;
    use super::*;

    /// The full window's page and narrow ones, at one, at two and at a
    /// fraction of pixels to a point.
    const ROOMS: [(f64, bool); 4] = [(908., false), (620., false), (420., false), (320., true)];
    const SCALES: [f64; 3] = [1., 1.45, 2.];

    fn each(with: impl Fn(&Picture, &Stage, f64)) {
        for word in ["1+0", "1+1", "2+1", "4+2", "half", "5+3", "some", "6+4", "9+3", "12+6"] {
            let picture = made_up::named(word).unwrap();
            for (room, low) in ROOMS {
                for scale in SCALES {
                    with(&picture, &lay_out(&picture, (room * scale) as i32, low, [0.; 2], scale), scale);
                }
            }
        }
    }

    fn of(computers: usize, phones: usize) -> Stage {
        lay_out(&made_up::everything(computers, phones), 1816, false, [0.; 2], 2.)
    }

    #[test]
    fn each_row_stands_in_the_middle_and_nobody_changes_places_when_another_comes() {
        assert_eq!((0..7).map(slot).collect::<Vec<_>>(), [0, 1, -1, 2, -2, 3, -3]);
        let row = |stage: &Stage, row: Row| {
            let top = stage.row(row).0;
            let mut tiles: Vec<(i32, i32, Id)> = stage.tiles.iter().filter(|tile| tile.rect.y == top).filter_map(|tile| if let What::Device(id) = &tile.what { Some((tile.rect.x, tile.rect.width, id.clone())) } else { None }).collect();
            tiles.sort_by_key(|tile| tile.0);
            tiles
        };
        let mut before: [Vec<Id>; 2] = [vec![], vec![]];
        for n in 1..=6 {
            let stage = of(n, n);
            for (at, which) in [Row::Computers, Row::Phones].into_iter().enumerate() {
                let tiles = row(&stage, which);
                let (first, last) = (&tiles[0], &tiles[n - 1]);
                assert!((first.0 + last.0 + last.1 - 1816).abs() <= 2, "{n} {which:?}: {tiles:?}");
                let ids: Vec<Id> = tiles.into_iter().map(|tile| tile.2).collect();
                let stayed: Vec<Id> = ids.iter().filter(|id| before[at].contains(id)).cloned().collect();
                assert_eq!(stayed, before[at], "{n} {which:?}");
                before[at] = ids;
            }
        }
    }

    #[test]
    fn a_pale_tile_stands_only_where_there_is_none_of_its_kind() {
        let pale = |stage: &Stage| stage.tiles.iter().filter_map(|tile| if let What::More(row) = tile.what { Some(row) } else { None }).collect::<Vec<_>>();
        assert_eq!(pale(&of(1, 0)), [Row::Computers, Row::Phones]);
        assert_eq!(pale(&of(1, 1)), [Row::Computers]);
        assert_eq!(pale(&of(4, 0)), [Row::Phones]);
        assert_eq!(pale(&of(4, 2)), []);
        // The one computer there is stands in the middle for all that, over
        // where the first phone will be, and its line there is straight.
        let first = of(1, 0);
        let here = first.device(&Id::Here).unwrap();
        assert_eq!((here.x * 2 + here.width, first.invites.len()), (1816, 2));
        assert_eq!(first.tile(&What::More(Row::Phones)).unwrap().x, here.x);
        assert_eq!(of(1, 1).device(&made_up::phone(0)).unwrap().x, here.x);
        // Phones that could not be read are not none.
        assert_eq!(pale(&lay_out(&made_up::named("unread").unwrap(), 1816, false, [0.; 2], 2.)), []);
    }

    #[test]
    fn no_two_tiles_meet_and_all_are_seen_or_scrolled_to() {
        each(|_, stage, scale| {
            for (n, tile) in stage.tiles.iter().enumerate() {
                for other in &stage.tiles[n + 1..] {
                    let (a, b) = (tile.rect, other.rect);
                    let apart = (8. * scale) as i32;
                    assert!(a.y != b.y || a.x + a.width + apart <= b.x || b.x + b.width + apart <= a.x, "{a:?} {b:?}");
                }
                assert!(tile.rect.y >= 0 && tile.rect.y + tile.rect.height <= stage.height);
            }
            for ((left, right), (top, _)) in stage.hidden.iter().zip(stage.rows) {
                let of_row = || stage.tiles.iter().filter(|tile| tile.rect.y == top);
                let (first, last) = (of_row().map(|t| t.rect.x).min().unwrap(), of_row().map(|t| t.rect.x + t.rect.width).max().unwrap());
                let margin = (MARGIN * scale).round();
                // What is past an end is as much as the row can be moved.
                assert!((f64::from(first) + left - margin).abs() <= 1.5 || *left == 0. && f64::from(first) >= margin - 1., "{first} {left}");
                assert!((f64::from(last) - right - (f64::from(stage.width) - margin)).abs() <= 1.5 || *right == 0. && f64::from(last) <= f64::from(stage.width) - margin + 1., "{last} {right}");
            }
        });
        // Nine computers are all seen in a window as it opens.
        assert_eq!(of(9, 3).hidden, [(0., 0.); 2]);
        // A row that fits stands where it would had it never been scrolled.
        let few = made_up::everything(4, 2);
        assert_eq!(lay_out(&few, 1816, false, [300., -200.], 2.), lay_out(&few, 1816, false, [0.; 2], 2.));
        // Scrolled as far as it goes, and farther, the last of a long row is
        // seen whole.
        let many = made_up::everything(12, 6);
        for (to, sign) in [(1e6, 1.), (-1e6, -1.)] {
            let stage = lay_out(&many, 1816, false, [to, to], 2.);
            let end = stage.tiles[..12].iter().map(|tile| if sign > 0. { tile.rect.x } else { 1816 - tile.rect.x - tile.rect.width }).min().unwrap();
            assert_eq!(end, 32, "{to}");
            assert_eq!(stage.scrolled[1], 0., "the phones all fit");
        }
    }

    #[test]
    fn no_two_lines_touch_at_a_tile() {
        each(|picture, stage, scale| {
            let pen = pen(scale);
            let mut ends: Vec<(i32, i32, f64)> = Vec::new();
            let mut add = |id: &Id, (x, y): Point| {
                let tile = stage.device(id).unwrap();
                // It comes to its tile's edge, clear of the corners.
                let corner = 14. * scale;
                assert!(x - pen / 2. >= f64::from(tile.x) + corner - 1. && x + pen / 2. <= f64::from(tile.x + tile.width) - corner + 1., "{x} at {tile:?}");
                let edge = if y < f64::from(tile.y + tile.height / 2) { tile.y } else { tile.y + tile.height };
                ends.push((tile.x, edge, x));
            };
            for wire in stage.wires.iter().filter(|wire| !wire.shared) {
                let parts = wire.way.parts();
                add(&wire.ends[0], parts[0].from);
                add(&wire.ends[1], parts[parts.len() - 1].to);
            }
            for shared in [&stage.over, &stage.under].into_iter().flatten() {
                for (id, x, y) in &shared.stems {
                    add(id, (*x, *y));
                }
            }
            ends.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
            for pair in ends.windows(2).filter(|pair| (pair[0].0, pair[0].1) == (pair[1].0, pair[1].1)) {
                assert!(pair[1].2 - pair[0].2 >= pen + 1., "{pair:?} with {} at {scale}", picture.devices.len());
            }
        });
    }

    #[test]
    fn a_line_stays_where_it_is_when_another_comes_or_goes() {
        let all = made_up::everything(4, 2);
        let whole = lay_out(&all, 1816, false, [0.; 2], 2.);
        for gone in 0..all.lines.len() {
            let mut fewer = all.clone();
            fewer.lines.remove(gone);
            let stage = lay_out(&fewer, 1816, false, [0.; 2], 2.);
            for wire in &stage.wires {
                let before = whole.wires.iter().find(|one| one.ends == wire.ends).unwrap();
                assert_eq!(before.way, wire.way, "{:?} without {:?}", wire.ends, all.lines[gone].ends);
            }
        }
    }

    #[test]
    fn the_lines_between_computers_go_over_the_row_and_never_meet() {
        each(|_, stage, scale| {
            let over: Vec<&Wire> = stage.wires.iter().filter(|wire| !wire.shared && wire.ends.iter().all(|id| !matches!(id, Id::Phone(_)))).collect();
            let top = f64::from(stage.rows[0].0);
            for (n, wire) in over.iter().enumerate() {
                let one = wire.way.parts()[0];
                let ((_, head), _) = one.bounds();
                assert!(head >= 4. * scale && head < top - 5. * scale, "{head} over {top}");
                for other in &over[n + 1..] {
                    for step in 0..=60 {
                        let on = one.at(f64::from(step) / 60.);
                        assert!(other.way.off(on) > pen(scale) + 0.4, "{:?} meets {:?} at {on:?}, {} pixels wide at {scale}", wire.ends, other.ends, stage.width);
                    }
                }
            }
        });
    }

    #[test]
    fn phones_that_have_all_computers_share_one_line_from_nine_lines_on() {
        let shares = |word: &str| {
            let stage = lay_out(&made_up::named(word).unwrap(), 1816, false, [0.; 2], 2.);
            (stage.under.as_ref().map(|line| line.stems.len()), stage.wires.iter().filter(|wire| !wire.shared && matches!(wire.ends[0], Id::Phone(_))).count(), stage.over.is_some())
        };
        // Four computers and two phones are read one by one.
        assert_eq!(shares("4+2"), (None, 8, false));
        assert_eq!(shares("3+3"), (Some(6), 0, false));
        assert_eq!(shares("5+3"), (Some(8), 0, false));
        assert_eq!(shares("9+3"), (Some(12), 0, true));
        assert_eq!(shares("12+6"), (Some(18), 0, true));
        // The phone that has only some of nine keeps lines of its own.
        assert_eq!(shares("some"), (Some(11), 3, true));
        assert_eq!((shares("5+1").2, shares("6+1").2), (false, true));
    }

    #[test]
    fn a_shared_line_joins_only_those_it_is_asked_of() {
        let stage = lay_out(&made_up::named("9+3").unwrap(), 1816, false, [0.; 2], 2.);
        let under = stage.under.as_ref().unwrap();
        let whole = under.of(|_| true);
        // The one across turns into the short ones of the two outermost, and
        // each of the others has its own, down to it.
        let across = whole.across.unwrap();
        assert_eq!((across.parts().len(), whole.stems.len()), (5, 10));
        for (id, stem) in &whole.stems {
            let (part, tile) = (stem.parts()[0], stage.device(id).unwrap());
            assert!(part.from.0 == part.to.0 && part.to.1 == under.y, "{id:?}");
            assert!((part.from.0 - f64::from(tile.x) - f64::from(tile.width) / 2.).abs() < 1.);
        }
        // Of a phone and the computer right over it there is only the
        // upright line.
        let (phone, here) = (made_up::phone(0), Id::Here);
        let two = under.of(|id| *id == phone || *id == here);
        assert_eq!((two.across, two.stems.len()), (None, 2));
        // One across begins at that upright line where it goes on to another.
        let studio = Id::Computer("studio".into());
        let three = under.of(|id| *id == phone || *id == here || *id == studio);
        assert_eq!((three.across.unwrap().parts().len(), three.stems.len()), (3, 2));
        assert_eq!(under.of(|id| *id == phone), Strung::default());
        // Its way from one to another is along it.
        let way = under.way(&phone, &studio).unwrap();
        assert!(way.parts().len() == 5 && way.off(((way.parts()[0].from.0 + way.parts()[4].to.0) / 2., under.y)) < 1e-3);
        assert_eq!(under.near((way.parts()[4].to.0 + 3., under.y - 20.)).map(|(id, far)| (id.clone(), far)), Some((studio, 3.)));
    }
}
