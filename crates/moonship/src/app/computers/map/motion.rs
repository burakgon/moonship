//! How the map comes from what it showed to what it is to show: a new line
//! grows from one device to the other, one that goes fades, who has to make
//! room comes to the new place, and what is chosen comes forward. It ends
//! within a quarter of a second, and until something changes nothing moves
//! and no frame is drawn. Where the system is asked for less motion all of
//! it is there at once.

use super::places::{Row, What};
use crate::{app::curve::Way, app::sidebar::Rect, network::picture::Id};
use std::time::{Duration, Instant};

/// How long a line takes to grow and a device to come to its place, and how
/// long one takes to fade.
pub const GROW: Duration = Duration::from_millis(240);
pub const FADE: Duration = Duration::from_millis(160);

/// A tile as it is at a moment: where, how much of it is there, and how far
/// it is chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub what: What,
    pub rect: Rect,
    pub there: f64,
}

/// What a line on the map is, by which it is known in the next picture. A
/// dashed one and a whole one between the same two are not the same: the one
/// goes as the other comes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// Between two alone, and whether it is dashed.
    Line([Id; 2], bool),
    /// Where one could be and is not.
    Loose([Id; 2]),
    /// Of the line that many share, over the computers or under them: the
    /// one across, or the short one of a device.
    Shared(Row, Part, Option<Id>),
}

/// Which part of what hangs on a shared line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// Everything that is connected.
    All,
    /// What is connected now, with that device.
    Used(Id),
    Making,
}

impl Key {
    pub fn dashed(&self) -> bool {
        matches!(self, Key::Line(_, true) | Key::Loose(_) | Key::Shared(_, Part::Making, _))
    }

    /// The devices it is of.
    fn devices(&mut self) -> Vec<&mut Id> {
        match self {
            Key::Line(ends, _) | Key::Loose(ends) => ends.iter_mut().collect(),
            Key::Shared(_, part, stem) => {
                let whose = if let Part::Used(id) = part { Some(id) } else { None };
                whose.into_iter().chain(stem).collect()
            }
        }
    }

    /// The two it is between, where it is a line of their own.
    pub fn ends(&self) -> Option<&[Id; 2]> {
        if let Key::Line(ends, _) = self { Some(ends) } else { None }
    }
}

/// A line at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Strand {
    pub key: Key,
    /// From the end it grows from.
    pub way: Way,
    /// How much of it there is, from its start.
    pub grown: f64,
    /// Red, green, blue and how much of them, each as a byte would be.
    pub ink: [f64; 4],
    /// How strong the light round one that is chosen is, from 0 to 1.
    pub light: f64,
    /// What is drawn over what: the higher the later.
    pub layer: u8,
}

/// All that moves on the map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub pieces: Vec<Piece>,
    pub strands: Vec<Strand>,
    /// How far the badges are there.
    pub badges: f64,
    /// Whether there is a bar under the map, 1, or a sentence alone, 0.
    pub bar: f64,
}

impl Shown {
    /// All of it in its place, and nothing to be seen of it yet.
    fn faint(&self) -> Shown {
        let mut faint = self.clone();
        faint.badges = 0.;
        faint.pieces.iter_mut().for_each(|piece| piece.there = 0.);
        for strand in &mut faint.strands {
            strand.ink[3] = 0.;
            strand.light = 0.;
        }
        faint
    }
}

#[derive(Debug, Default)]
pub struct Motion {
    from: Shown,
    to: Shown,
    /// The lines that grow: those between two that were not connected
    /// before. All others that come show themselves as a whole.
    grow: Vec<[Id; 2]>,
    /// When it began. None: it is there.
    since: Option<Instant>,
}

/// How far something is that began then and takes so long: quick at first,
/// and slower as it comes to its end.
fn along(since: Instant, long: Duration, now: Instant) -> f64 {
    let t = (now.saturating_duration_since(since).as_secs_f64() / long.as_secs_f64()).min(1.);
    1. - (1. - t).powi(3)
}

fn between(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Shown {
    fn devices(&mut self) -> Vec<&mut Id> {
        let tiles = self.pieces.iter_mut().filter_map(|piece| if let What::Device(id) = &mut piece.what { Some(id) } else { None });
        tiles.chain(self.strands.iter_mut().flat_map(|strand| strand.key.devices())).collect()
    }
}

impl Motion {
    /// Every device it shows, for one that goes by another id from now on.
    pub fn devices(&mut self) -> Vec<&mut Id> {
        self.from.devices().into_iter().chain(self.to.devices()).chain(self.grow.iter_mut().flatten()).collect()
    }

    /// Has the map show `to` from now on: at once where it is `still`, as
    /// for a person who wants no motion, or for a row under the wheel. The
    /// lines between two that are `new` to each other grow; but the one that
    /// was `drawn` by hand is there. Whether any of it is new.
    pub fn show(&mut self, mut to: Shown, new: Vec<[Id; 2]>, drawn: Option<&[Id; 2]>, still: bool, now: Instant) -> bool {
        // In the order they lie over each other, also once all is at rest.
        to.strands.sort_by_key(|strand| strand.layer);
        if to == self.to {
            return false;
        }
        // Whatever is on its way goes on from where it is. The first there is
        // at all comes as a whole: its lines do not grow one by one.
        self.from = match still {
            true => to.clone(),
            false if self.to.pieces.is_empty() => to.faint(),
            false => self.at(now).0,
        };
        if let Some([one, other]) = drawn {
            let by_hand = |strand: &&Strand| strand.key.ends().is_some_and(|ends| ends.contains(one) && ends.contains(other));
            if let Some(strand) = to.strands.iter().find(by_hand).filter(|strand| !self.from.strands.iter().any(|before| before.key.ends() == strand.key.ends())) {
                self.from.strands.push(strand.clone());
            }
        }
        (self.to, self.grow) = (to, new);
        self.since = (!still).then_some(now);
        true
    }

    /// Whether anything still moves.
    pub fn moves(&self, now: Instant) -> bool {
        self.since.is_some_and(|since| now.saturating_duration_since(since) < GROW)
    }

    /// The map at a moment, and whether anything still moves.
    pub fn at(&self, now: Instant) -> (Shown, bool) {
        let Some(since) = self.since.filter(|_| self.moves(now)) else { return (self.to.clone(), false) };
        let (grow, fade) = (along(since, GROW, now), along(since, FADE, now));
        let mut shown = Shown { badges: between(self.from.badges, self.to.badges, fade), bar: between(self.from.bar, self.to.bar, fade), ..Shown::default() };

        // What goes, under what stays and comes.
        let gone = |piece: &&Piece| !self.to.pieces.iter().any(|other| same(piece, other));
        shown.pieces.extend(self.from.pieces.iter().filter(gone).map(|piece| Piece { there: piece.there * (1. - fade), ..piece.clone() }).filter(|piece| piece.there > 0.));
        for piece in &self.to.pieces {
            let before = self.from.pieces.iter().find(|other| same(piece, other));
            shown.pieces.push(match before {
                Some(before) => Piece { rect: moved(before.rect, piece.rect, grow), there: between(before.there, piece.there, fade), ..piece.clone() },
                None => Piece { there: piece.there * fade, ..piece.clone() },
            });
        }

        let twin = |strand: &Strand, all: &[Strand]| all.iter().find(|other| other.key == strand.key).cloned();
        for strand in &self.from.strands {
            if twin(strand, &self.to.strands).is_none() {
                let mut going = strand.clone();
                going.ink[3] *= 1. - fade;
                going.light *= 1. - fade;
                if going.ink[3] > 0. {
                    shown.strands.push(going);
                }
            }
        }
        for strand in &self.to.strands {
            let mut coming = strand.clone();
            if let Some(before) = twin(strand, &self.from.strands) {
                coming.way = before.way.toward(&strand.way, grow);
                coming.grown = between(before.grown, strand.grown, grow);
                coming.ink = std::array::from_fn(|i| between(before.ink[i], strand.ink[i], fade));
                coming.light = between(before.light, strand.light, fade);
            } else if strand.key.ends().is_some_and(|ends| self.grow.contains(ends)) {
                coming.grown = strand.grown * grow;
                coming.light *= fade;
            } else {
                // What was there in another way: it was being made, or was a
                // part of the line that many share.
                coming.ink[3] *= fade;
                coming.light *= fade;
            }
            shown.strands.push(coming);
        }
        shown.strands.sort_by_key(|strand| strand.layer);
        (shown, true)
    }
}

/// Whether two are one tile that moves. The pale one of a row is not: it
/// goes where it stood and comes at the row's new end.
fn same(a: &Piece, b: &Piece) -> bool {
    a.what == b.what && (matches!(a.what, What::Device(_)) || (a.rect.x - b.rect.x).abs() * 2 < b.rect.width)
}

fn moved(a: Rect, b: Rect, t: f64) -> Rect {
    let on = |a: i32, b: i32| between(f64::from(a), f64::from(b), t).round() as i32;
    Rect { x: on(a.x, b.x), y: on(a.y, b.y), width: on(a.width, b.width), height: on(a.height, b.height) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::curve::Curve;

    fn ends(name: &str) -> [Id; 2] {
        [Id::Here, Id::Computer(name.into())]
    }

    fn strand(key: Key) -> Strand {
        Strand { key, way: Curve::line((10., 100.), (10., 20.)).into(), grown: 1., ink: [40., 200., 80., 255.], light: 0., layer: 1 }
    }

    fn line(name: &str, dashed: bool) -> Strand {
        strand(Key::Line(ends(name), dashed))
    }

    fn tile(what: What, x: i32) -> Piece {
        Piece { what, rect: Rect { x, y: 0, width: 100, height: 80 }, there: 1. }
    }

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn lines_lie_over_each_other_in_the_same_order_at_rest_as_on_their_way() {
        let over = |name: &str, layer: u8| Strand { layer, ..line(name, false) };
        let (mut motion, start) = (Motion::default(), Instant::now());
        motion.show(with(vec![over("used", 4), over("idle", 2), over("chosen", 6), over("pale", 0)]), vec![], None, false, start);
        let layers = |now: Instant| motion.at(now).0.strands.iter().map(|strand| strand.layer).collect::<Vec<_>>();
        assert_eq!(layers(start + 40 * MS), [0, 2, 4, 6]);
        assert_eq!(layers(start + GROW), [0, 2, 4, 6]);
    }

    /// This computer's tile and lines: without a tile it would be the first
    /// picture there is at all.
    fn with(strands: Vec<Strand>) -> Shown {
        Shown { pieces: vec![tile(What::Device(Id::Here), 0)], strands, ..Shown::default() }
    }

    fn of<'a>(shown: &'a Shown, key: &Key) -> &'a Strand {
        shown.strands.iter().find(|one| one.key == *key).unwrap_or_else(|| panic!("no {key:?} in {shown:?}"))
    }

    #[test]
    fn a_new_line_grows_and_one_that_goes_fades_and_then_nothing_moves() {
        let start = Instant::now();
        let mut motion = Motion::default();
        assert!(motion.show(with(vec![line("studio", false)]), vec![], None, true, start));
        assert!(!motion.moves(start) && motion.at(start).0.strands[0].grown == 1.);
        assert!(motion.show(with(vec![line("pc", false)]), vec![ends("pc")], None, false, start));
        assert!(!motion.show(with(vec![line("pc", false)]), vec![], None, false, start + 10 * MS), "the same is nothing new");
        let mut before = (0., 256.);
        for ms in [20_u32, 80, 140] {
            let (shown, moves) = motion.at(start + ms * MS);
            let (pc, studio) = (of(&shown, &line("pc", false).key), of(&shown, &line("studio", false).key));
            assert!(moves && pc.grown > before.0 && pc.grown < 1., "{ms}");
            assert!(studio.ink[3] < before.1 && studio.grown == 1., "{ms}");
            before = (pc.grown, studio.ink[3]);
        }
        assert_eq!(motion.at(start + 200 * MS).0.strands.len(), 1, "gone before the other is there");
        assert_eq!(motion.at(start + 240 * MS), (with(vec![line("pc", false)]), false));
    }

    #[test]
    fn a_line_that_was_being_made_is_there_and_does_not_grow_again() {
        let start = Instant::now();
        let mut motion = Motion::default();
        motion.show(with(vec![line("studio", true)]), vec![ends("studio")], None, true, start);
        motion.show(with(vec![line("studio", false)]), vec![], None, false, start);
        let (shown, _) = motion.at(start + 60 * MS);
        assert_eq!(shown.strands.len(), 2);
        assert!(shown.strands.iter().all(|strand| strand.grown == 1. && strand.ink[3] > 0. && strand.ink[3] < 255.), "{shown:?}");
    }

    #[test]
    fn a_line_grows_over_the_pale_one_that_showed_where_it_could_be() {
        let start = Instant::now();
        let mut motion = Motion::default();
        let pale = strand(Key::Loose(ends("studio")));
        motion.show(with(vec![line("pc", false)]), vec![], None, true, start);
        motion.show(with(vec![line("pc", false), pale.clone()]), vec![], None, false, start);
        // The pale one comes as a whole, and does not grow.
        let shown = motion.at(start + 60 * MS).0;
        let half = of(&shown, &pale.key);
        assert!(half.grown == 1. && half.ink[3] > 0. && half.ink[3] < 255.);
        let later = start + 400 * MS;
        motion.show(with(vec![line("pc", false), line("studio", true)]), vec![ends("studio")], None, false, later);
        let (shown, _) = motion.at(later + 60 * MS);
        assert!(of(&shown, &pale.key).ink[3] < 255. && of(&shown, &line("studio", true).key).grown < 1.);
    }

    #[test]
    fn what_many_share_and_what_one_has_of_it_change_into_each_other_and_nothing_grows() {
        let start = Instant::now();
        let mut motion = Motion::default();
        let across = |ink: f64| Strand { ink: [ink, ink, ink, 255.], ..strand(Key::Shared(Row::Phones, Part::All, None)) };
        motion.show(with(vec![across(80.)]), vec![], None, true, start);
        motion.show(with(vec![across(240.), line("studio", false)]), vec![], None, false, start);
        let (shown, _) = motion.at(start + 60 * MS);
        let (shared, own) = (of(&shown, &across(0.).key), of(&shown, &line("studio", false).key));
        assert!(shared.ink[0] > 80. && shared.ink[0] < 240. && shared.ink[3] == 255., "it pales and stays");
        assert!(own.grown == 1. && own.ink[3] > 0. && own.ink[3] < 255.);
    }

    #[test]
    fn a_line_drawn_by_hand_is_there_when_it_is_let_go() {
        let start = Instant::now();
        let mut motion = Motion::default();
        motion.show(with(vec![]), vec![], None, true, start);
        let [here, studio] = ends("studio");
        motion.show(with(vec![line("studio", false)]), vec![ends("studio")], Some(&[studio, here]), false, start);
        assert_eq!(*of(&motion.at(start).0, &line("studio", false).key), line("studio", false));
    }

    #[test]
    fn who_makes_room_comes_to_the_new_place() {
        let start = Instant::now();
        let mut motion = Motion::default();
        let (here, more) = (What::Device(Id::Here), What::More(Row::Computers));
        motion.show(Shown { pieces: vec![tile(here.clone(), 400), tile(more.clone(), 600)], bar: 1., ..Shown::default() }, vec![], None, true, start);
        motion.show(Shown { pieces: vec![tile(here.clone(), 340)], ..Shown::default() }, vec![], None, false, start);
        let (shown, _) = motion.at(start + 50 * MS);
        let of = |what: &What| shown.pieces.iter().find(|piece| piece.what == *what).unwrap();
        assert!(of(&here).rect.x < 400 && of(&here).rect.x > 340);
        // The pale one goes where it stood.
        assert!(of(&more).rect.x == 600 && of(&more).there < 1.);
        assert!(shown.bar > 0. && shown.bar < 1.);
    }

    #[test]
    fn a_change_in_the_middle_of_another_goes_on_from_what_is_seen() {
        let start = Instant::now();
        let mut motion = Motion::default();
        let here = What::Device(Id::Here);
        let at = |x: i32| Shown { pieces: vec![tile(here.clone(), x)], ..Shown::default() };
        motion.show(at(0), vec![], None, true, start);
        motion.show(at(200), vec![], None, false, start);
        let seen = motion.at(start + 60 * MS).0.pieces[0].rect.x;
        motion.show(at(0), vec![], None, false, start + 60 * MS);
        assert_eq!(motion.at(start + 60 * MS).0.pieces[0].rect.x, seen);
        assert!(motion.moves(start + 250 * MS) && !motion.moves(start + 300 * MS));
    }

    #[test]
    fn with_less_motion_all_is_there_at_once() {
        let start = Instant::now();
        let mut motion = Motion::default();
        motion.show(Shown { strands: vec![line("studio", false)], ..Shown::default() }, vec![ends("studio")], None, true, start);
        assert_eq!(motion.at(start).0.strands[0].grown, 1.);
        assert!(!motion.moves(start));
    }
}
