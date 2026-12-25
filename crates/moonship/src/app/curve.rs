//! A smooth line of any slope, as the map of Computers and Phones draws
//! between its devices: one curve with round ends. The shaders paint each
//! whole, in one quad, so that it has no joints, its edge is as smooth as a
//! letter's at every slope, and it can be seen through without showing where
//! its pieces meet. Here it is measured, cut into dashes, and asked how far
//! the pointer is from it.

/// A point, in pixels of the window.
pub type Point = (f64, f64);

/// A curve from one point to another, drawn away from the first toward
/// `out`, and coming to the last from `into`: SVG's `C`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    pub from: Point,
    pub out: Point,
    pub into: Point,
    pub to: Point,
}

/// How many pieces a curve is measured in.
const PIECES: usize = 64;

/// How many of its points the shaders look at first, and how many steps they
/// take from the nearest to the place nearest of all.
const LOOKS: usize = 16;
const STEPS: usize = 4;

fn mix(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

impl Curve {
    /// A straight line.
    pub fn line(from: Point, to: Point) -> Curve {
        Curve { from, out: mix(from, to, 1. / 3.), into: mix(from, to, 2. / 3.), to }
    }

    /// The point of the curve that three shares of the way have in common:
    /// with all three alike, the one there.
    fn blossom(&self, u: f64, v: f64, w: f64) -> Point {
        let (a, b, c) = (mix(self.from, self.out, u), mix(self.out, self.into, u), mix(self.into, self.to, u));
        mix(mix(a, b, v), mix(b, c, v), w)
    }

    /// Where it is at `t`, from 0 at its start to 1 at its end.
    pub fn at(&self, t: f64) -> Point {
        self.blossom(t, t, t)
    }

    /// The part of it from `a` to `b`, a curve too: the same line, shorter.
    pub fn part(&self, a: f64, b: f64) -> Curve {
        if (a, b) == (0., 1.) {
            return *self;
        }
        Curve { from: self.at(a), out: self.blossom(a, a, b), into: self.blossom(a, b, b), to: self.at(b) }
    }

    /// The same, from its end to its start.
    pub fn back(&self) -> Curve {
        Curve { from: self.to, out: self.into, into: self.out, to: self.from }
    }

    /// `other` where `t` is 1, this one where it is 0, and between them one
    /// on the way from this to that.
    pub fn toward(&self, other: &Curve, t: f64) -> Curve {
        Curve { from: mix(self.from, other.from, t), out: mix(self.out, other.out, t), into: mix(self.into, other.into, t), to: mix(self.to, other.to, t) }
    }

    /// The smallest box it is in: its first and its last corner. It goes
    /// farthest out at its ends or where it turns back.
    pub fn bounds(&self) -> (Point, Point) {
        let along = |a: f64, b: f64, c: f64, d: f64| {
            let (mut least, mut most) = (a.min(d), a.max(d));
            // Where it stands still along this side: its slope, as powers of t.
            let (k2, k1, k0) = (d - a + 3. * (b - c), 2. * (a - 2. * b + c), b - a);
            let under = k1 * k1 - 4. * k2 * k0;
            let turns = if k2.abs() < 1e-9 {
                [if k1.abs() < 1e-9 { 0. } else { -k0 / k1 }, 0.]
            } else if under < 0. {
                [0., 0.]
            } else {
                [(-k1 + under.sqrt()) / (2. * k2), (-k1 - under.sqrt()) / (2. * k2)]
            };
            for t in turns.into_iter().filter(|t| (0. ..=1.).contains(t)) {
                let u = 1. - t;
                let on = u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d;
                (least, most) = (least.min(on), most.max(on));
            }
            (least, most)
        };
        let (x, y) = (along(self.from.0, self.out.0, self.into.0, self.to.0), along(self.from.1, self.out.1, self.into.1, self.to.1));
        ((x.0, y.0), (x.1, y.1))
    }

    /// How far a point is from it, found as the shaders find it, in the same
    /// numbers: the nearest of some of its points, and from there a few steps
    /// to where it is square to the curve.
    pub fn off(&self, (x, y): Point) -> f64 {
        let (px, py) = (x as f32, y as f32);
        let of = |p: Point| [p.0 as f32 - px, p.1 as f32 - py];
        let (a, b, c, d) = (of(self.from), of(self.out), of(self.into), of(self.to));
        // The curve as powers of t, seen from the point.
        let k3: [f32; 2] = std::array::from_fn(|i| d[i] - a[i] + 3. * (b[i] - c[i]));
        let k2: [f32; 2] = std::array::from_fn(|i| 3. * (a[i] - 2. * b[i] + c[i]));
        let k1: [f32; 2] = std::array::from_fn(|i| 3. * (b[i] - a[i]));
        let dot = |u: [f32; 2], v: [f32; 2]| u[0] * v[0] + u[1] * v[1];
        let on = |t: f32| -> [f32; 2] { std::array::from_fn(|i| ((k3[i] * t + k2[i]) * t + k1[i]) * t + a[i]) };
        let (mut near, mut t) = (1e9_f32, 0_f32);
        for look in 0..=LOOKS {
            let s = look as f32 / LOOKS as f32;
            let far = dot(on(s), on(s));
            if far < near {
                (near, t) = (far, s);
            }
        }
        for _ in 0..STEPS {
            let q = on(t);
            let u: [f32; 2] = std::array::from_fn(|i| (3. * k3[i] * t + 2. * k2[i]) * t + k1[i]);
            let v: [f32; 2] = std::array::from_fn(|i| 6. * k3[i] * t + 2. * k2[i]);
            t = (t - dot(q, u) / (dot(u, u) + dot(q, v)).max(1e-3)).clamp(0., 1.);
        }
        f64::from(near.min(dot(on(t), on(t))).sqrt())
    }

    /// How much of a pixel a pen `wide` pixels wide covers that is drawn
    /// along it: all of it, none, or a part at its edge.
    #[cfg(test)]
    pub fn covers(&self, pixel: (i32, i32), wide: f64) -> f64 {
        (wide / 2. + 0.5 - self.off((f64::from(pixel.0) + 0.5, f64::from(pixel.1) + 0.5))).clamp(0., 1.)
    }

    pub fn measured(&self) -> Measured {
        let mut sums = [0.; PIECES + 1];
        let mut before = self.from;
        for piece in 1..=PIECES {
            let next = self.at(piece as f64 / PIECES as f64);
            sums[piece] = sums[piece - 1] + (next.0 - before.0).hypot(next.1 - before.1);
            before = next;
        }
        Measured { curve: *self, sums }
    }
}

/// Dashes about `on` long and `off` apart that fill `whole` with one at each
/// end: how long each is, how far the next one is from it, and how many.
fn fitting(whole: f64, on: f64, off: f64) -> (f64, f64, usize) {
    let count = ((whole + off) / (on + off)).round().max(1.);
    let by = if count > 1. { whole / (count * (on + off) - off) } else { whole / on };
    (on * by, (on + off) * by, count as usize)
}

/// A curve and how long it is up to each of its pieces.
#[derive(Debug, Clone)]
pub struct Measured {
    curve: Curve,
    sums: [f64; PIECES + 1],
}

impl Measured {
    pub fn length(&self) -> f64 {
        self.sums[PIECES]
    }

    /// Where on the curve that much of its length is behind.
    pub fn at(&self, length: f64) -> f64 {
        let piece = self.sums.partition_point(|&sum| sum < length).clamp(1, PIECES);
        let (from, to) = (self.sums[piece - 1], self.sums[piece]);
        let into = if to > from { ((length - from) / (to - from)).clamp(0., 1.) } else { 0. };
        (piece as f64 - 1. + into) / PIECES as f64
    }
}

/// A line of one curve after the other, each going on where the one before it
/// ends.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Way(Vec<Curve>);

impl From<Curve> for Way {
    fn from(curve: Curve) -> Self {
        Self(vec![curve])
    }
}

/// How far the ends of a quarter circle's curve are drawn toward its corner.
const ROUND: f64 = 0.5523;

impl Way {
    /// Straight from each point to the next, and round about the corners
    /// between them: by `radius`, or by as much as there is room for.
    pub fn through(points: &[Point], radius: f64) -> Way {
        let far = |a: Point, b: Point| (b.0 - a.0).hypot(b.1 - a.1);
        let mut parts = Vec::new();
        let Some(&first) = points.first() else { return Way(parts) };
        let mut from = first;
        for n in 1..points.len() {
            let (before, corner) = (points[n - 1], points[n]);
            let end = match points.get(n + 1) {
                None => corner,
                Some(&next) => {
                    // A side between two corners is shared by both.
                    let side = |long: f64, whole: bool| if whole { long } else { long / 2. };
                    let (come, go) = (far(before, corner), far(corner, next));
                    let round = radius.min(side(come, n == 1)).min(side(go, n + 2 == points.len()));
                    if round <= 0. {
                        continue;
                    }
                    let (start, stop) = (mix(corner, before, round / come), mix(corner, next, round / go));
                    if far(from, start) > 1e-6 {
                        parts.push(Curve::line(from, start));
                    }
                    parts.push(Curve { from: start, out: mix(start, corner, ROUND), into: mix(stop, corner, ROUND), to: stop });
                    from = stop;
                    continue;
                }
            };
            if far(from, end) > 1e-6 {
                parts.push(Curve::line(from, end));
            }
        }
        Way(parts)
    }

    pub fn parts(&self) -> &[Curve] {
        &self.0
    }

    /// The same, from its end to its start.
    pub fn back(&self) -> Way {
        Way(self.0.iter().rev().map(Curve::back).collect())
    }

    /// The same elsewhere, so far to the right and down.
    pub fn moved(&self, (x, y): Point) -> Way {
        let by = |p: Point| (p.0 + x, p.1 + y);
        Way(self.0.iter().map(|part| Curve { from: by(part.from), out: by(part.out), into: by(part.into), to: by(part.to) }).collect())
    }

    /// On the way to `other`, as a curve is. One of other parts is that one
    /// at once.
    pub fn toward(&self, other: &Way, t: f64) -> Way {
        if self.0.len() != other.0.len() {
            return other.clone();
        }
        Way(self.0.iter().zip(&other.0).map(|(one, other)| one.toward(other, t)).collect())
    }

    /// How far a point is from it.
    pub fn off(&self, at: Point) -> f64 {
        self.0.iter().map(|part| part.off(at)).fold(f64::MAX, f64::min)
    }

    /// Its parts from `a` to `b`, both told by how much of its length is
    /// behind.
    fn between(measured: &[Measured], a: f64, b: f64) -> Vec<Curve> {
        let (mut parts, mut start) = (Vec::new(), 0.);
        for part in measured {
            let (from, to) = ((a - start).max(0.), (b - start).min(part.length()));
            if to > from {
                parts.push(part.curve.part(part.at(from), part.at(to)));
            }
            start += part.length();
        }
        parts
    }

    /// So much of it from its start, by its length: a line that grows does
    /// so at one pace, however it bends.
    pub fn grown(&self, share: f64) -> Vec<Curve> {
        if share >= 1. {
            return self.0.clone();
        }
        let measured: Vec<Measured> = self.0.iter().map(Curve::measured).collect();
        let whole: f64 = measured.iter().map(Measured::length).sum();
        Self::between(&measured, 0., whole * share.max(0.))
    }

    /// Dashes about `on` long and `off` apart, as far as `share` of it: with
    /// one at each end, and all of them alike. A dash the share ends in is
    /// as long as there is of it, and one that comes to a corner goes round
    /// it.
    pub fn dashes(&self, on: f64, off: f64, share: f64) -> Vec<Curve> {
        let measured: Vec<Measured> = self.0.iter().map(Curve::measured).collect();
        let whole: f64 = measured.iter().map(Measured::length).sum();
        if whole <= 0. || on <= 0. {
            return Vec::new();
        }
        let (on, step, count) = fitting(whole, on, off);
        let end = whole * share.clamp(0., 1.);
        (0..count).map(|n| n as f64 * step).take_while(|&from| from < end).flat_map(|from| Self::between(&measured, from, (from + on).min(end))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines as the map draws them: down from a tile and into one far to the
    /// side, over the tiles between two others, straight, and to a pointer
    /// beside where it began.
    fn some() -> [Curve; 5] {
        [
            Curve { from: (20., 10.), out: (20., 120.), into: (560., 90.), to: (560., 200.) },
            Curve { from: (30., 90.), out: (30., 18.), into: (410., 18.), to: (410., 90.) },
            Curve::line((40., 10.), (40., 190.)),
            Curve::line((12., 40.), (320., 77.)),
            Curve { from: (100., 100.), out: (100., 160.), into: (240., 150.), to: (240., 96.) },
        ]
    }

    /// How far a point truly is from a curve: from so many of its points
    /// that none is missed.
    fn truly(curve: &Curve, p: Point) -> f64 {
        (0..=20_000).map(|n| curve.at(f64::from(n) / 20_000.)).map(|q| (q.0 - p.0).hypot(q.1 - p.1)).fold(f64::MAX, f64::min)
    }

    #[test]
    fn every_pixel_at_a_curve_is_as_far_from_it_as_it_is() {
        for curve in some() {
            let ((left, top), (right, bottom)) = curve.bounds();
            for step in 0..=120 {
                let on = curve.at(f64::from(step) / 120.);
                for (dx, dy) in [(0., 0.), (1.3, 0.), (0., -1.7), (-2.2, 2.2), (3., 1.)] {
                    let p = (on.0 + dx, on.1 + dy);
                    let (found, real) = (curve.off(p), truly(&curve, p));
                    assert!((found - real).abs() < 0.03, "{curve:?} at {p:?}: {found}, truly {real}");
                }
            }
            // Away from it nothing is drawn: it is never said to be nearer
            // than it is.
            for (x, y) in (0..40).flat_map(|x| (0..20).map(move |y| (x, y))) {
                let p = (left + (right - left) * f64::from(x) / 39., top + (bottom - top) * f64::from(y) / 19.);
                assert!(curve.off(p) > truly(&curve, p) - 0.03, "{curve:?} at {p:?}");
            }
        }
    }

    #[test]
    fn a_straight_line_on_whole_pixels_has_edges_as_sharp_as_a_rectangle() {
        let (even, odd) = (Curve::line((40., 10.), (40., 90.)), Curve::line((40.5, 10.), (40.5, 90.)));
        let across = |curve: &Curve, wide: f64| -> Vec<f64> { (36..46).map(|x| curve.covers((x, 50), wide)).collect() };
        assert_eq!(across(&even, 2.), [0., 0., 0., 1., 1., 0., 0., 0., 0., 0.]);
        assert_eq!(across(&even, 4.), [0., 0., 1., 1., 1., 1., 0., 0., 0., 0.]);
        assert_eq!(across(&odd, 3.), [0., 0., 0., 1., 1., 1., 0., 0., 0., 0.]);
        // Its end is round: farther in the middle than at the edge.
        assert!(even.covers((40, 91), 4.) > 0.9);
        assert!(even.covers((41, 91), 4.) < 0.75 && even.covers((40, 92), 4.) == 0.);
    }

    #[test]
    fn a_curve_is_as_wide_along_all_its_slopes() {
        for curve in some() {
            for step in 1..60 {
                let t = f64::from(step) / 60.;
                let (at, a, b) = (curve.at(t), curve.at(t - 0.001), curve.at(t + 0.001));
                let long = (b.0 - a.0).hypot(b.1 - a.1);
                let across = (-(b.1 - a.1) / long, (b.0 - a.0) / long);
                // The ink met on the way from one side to the other.
                let ink: f64 = (-80..=80)
                    .map(|n| f64::from(n) / 10.)
                    .map(|far| (2. + 0.5 - curve.off((at.0 + across.0 * far, at.1 + across.1 * far))).clamp(0., 1.) / 10.)
                    .sum();
                assert!((ink - 4.).abs() < 0.06, "{curve:?} at {t}: {ink} wide");
            }
        }
    }

    #[test]
    fn a_part_of_a_curve_lies_on_it_and_its_box_holds_it_with_none_to_spare() {
        for curve in some() {
            let part = curve.part(0.2, 0.7);
            for n in 0..=10 {
                let (a, b) = (part.at(f64::from(n) / 10.), curve.at(0.2 + 0.05 * f64::from(n)));
                assert!((a.0 - b.0).hypot(a.1 - b.1) < 1e-9, "{a:?} {b:?}");
            }
            assert_eq!(curve.part(0., 1.), curve);
            assert_eq!(curve.back().at(0.25), curve.at(0.75));
            let ((left, top), (right, bottom)) = curve.bounds();
            let points: Vec<Point> = (0..=2000).map(|n| curve.at(f64::from(n) / 2000.)).collect();
            let least = |of: fn(&Point) -> f64| points.iter().map(of).fold(f64::MAX, f64::min);
            let most = |of: fn(&Point) -> f64| points.iter().map(of).fold(f64::MIN, f64::max);
            for (side, near) in [(left, least(|p| p.0)), (top, least(|p| p.1)), (right, most(|p| p.0)), (bottom, most(|p| p.1))] {
                assert!((side - near).abs() < 0.01, "{curve:?}: {side}, {near}");
            }
        }
    }

    #[test]
    fn a_line_grows_by_its_length_and_dashes_are_alike_and_begin_and_end_it() {
        for curve in some() {
            let way = Way::from(curve);
            let whole = curve.measured().length();
            for share in [0.1, 0.35, 0.5, 0.9] {
                let grown = way.grown(share)[0].measured().length();
                assert!((grown - whole * share).abs() < whole * 0.01, "{curve:?}: {grown} of {whole}, not {share}");
            }
            assert_eq!(way.grown(1.), [curve]);
            let dashes = way.dashes(7., 6., 1.);
            assert!(dashes.len() > 5, "{}", dashes.len());
            let near = |a: Point, b: Point| (a.0 - b.0).hypot(a.1 - b.1) < 0.01;
            assert!(near(dashes[0].from, curve.from) && near(dashes[dashes.len() - 1].to, curve.to));
            let long: Vec<f64> = dashes.iter().map(|dash| dash.measured().length()).collect();
            assert!(long.iter().all(|dash| (dash - 7.).abs() < 0.9 && (dash - long[0]).abs() < 0.15), "{long:?}");
            // Half grown there are half of them, and none past the end.
            let half = way.dashes(7., 6., 0.5);
            assert!(half.len().abs_diff(dashes.len() / 2) <= 1);
            let end = half[half.len() - 1].to;
            assert!(near(end, curve.at(curve.measured().at(whole / 2.))) || near(end, dashes[half.len() - 1].to));
            assert!(way.dashes(7., 6., 0.).is_empty());
        }
    }

    /// What finds how far a pixel is from a curve stands in two languages:
    /// with the names of their types made one, they are the same words.
    #[test]
    fn both_systems_draw_a_curve_by_the_same_rule() {
        let of = |source: &str| {
            let from = source.find("float off_curve(").expect("the rule");
            let end = from + source[from..].find("\n}\n").expect("its end");
            source[from..end].replace("float2", "vec2")
        };
        let (mac, linux) = (of(include_str!("shaders.metal")), of(include_str!("../../../desktop/src/linux/scene.glsl")));
        assert_eq!(mac, linux);
        assert!(mac.contains(&format!("look <= {LOOKS};")) && mac.contains(&format!("go < {STEPS};")), "{mac}");
    }

    #[test]
    fn a_way_goes_through_its_points_and_round_about_its_corners() {
        let points = [(10., 100.), (10., 40.), (200., 40.), (200., 100.)];
        let way = Way::through(&points, 14.);
        assert_eq!(way.parts().len(), 5);
        assert_eq!((way.parts()[0].from, way.parts()[4].to), (points[0], points[3]));
        for pair in way.parts().windows(2) {
            assert!((pair[0].to.0 - pair[1].from.0).hypot(pair[0].to.1 - pair[1].from.1) < 1e-9, "{pair:?}");
        }
        // Past the corner by as much as a circle is, and nowhere sharp.
        let corner = way.off((10., 40.));
        assert!((corner - 14. * (2_f64.sqrt() - 1.)).abs() < 0.05, "{corner}");
        assert!(way.off((10., 70.)) < 1e-3 && way.off((100., 40.)) < 1e-3);
        // Two that stand near each other share the way between them.
        let near = Way::through(&[(10., 100.), (10., 40.), (20., 40.), (20., 0.)], 14.);
        assert_eq!((near.parts()[0].from, near.parts().last().unwrap().to), ((10., 100.), (20., 0.)));
        // Straight up is one line, and its dashes are those of a curve.
        let up = Way::through(&[(10., 100.), (10., 40.), (10., 40.), (10., 0.)], 14.);
        assert!(up.parts().iter().all(|part| part.from.0 == 10. && part.to.0 == 10.), "{up:?}");
    }

    #[test]
    fn a_way_grows_and_is_dashed_across_its_corners_at_one_pace() {
        let way = Way::through(&[(10., 100.), (10., 40.), (200., 40.), (200., 100.)], 14.);
        let long = |parts: &[Curve]| parts.iter().map(|part| part.measured().length()).sum::<f64>();
        let whole = long(way.parts());
        for share in [0.1, 0.22, 0.5, 0.93] {
            let grown = way.grown(share);
            assert!((long(&grown) - whole * share).abs() < 0.2, "{share}");
            assert_eq!(grown[0].from, (10., 100.));
        }
        assert_eq!(way.grown(1.), way.parts());
        assert!(way.grown(0.).is_empty());
        let dashes = way.dashes(5., 6., 1.);
        let inked = long(&dashes) / whole;
        assert!((inked - 5. / 11.).abs() < 0.03, "{inked}");
        assert!((dashes.last().unwrap().to.1 - 100.).abs() < 1e-6, "one at its end");
    }
}
