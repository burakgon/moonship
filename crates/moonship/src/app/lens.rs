//! How close a picture is looked at, and which part of it: the same for a
//! picture of a chat shown large and for one opened from Files. Two fingers
//! on the trackpad, a mouse's wheel, a double click and the keys bring it
//! closer where the pointer is; dragging and scrolling move it.

use super::menus::Command;
use super::sidebar::Rect;
use desktop::window::{Pinch, Scroll, modifiers};

/// The steps of the keys and the buttons, in pixels of the screen for one of
/// the picture.
const STEPS: [f64; 13] = [0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 1., 1.5, 2., 3., 4., 6., 8.];
/// How much closer than whole any picture comes.
const CLOSEST: f64 = 8.;
/// The widest and highest one is drawn, in pixels.
const WIDEST: f64 = 60_000.;
/// How much closer a line of the wheel brings it, and how many lines of one
/// turn count: a fast one tells of dozens.
const LINE: f64 = 1.15;
const LINES: f64 = 4.;
/// How far the pointer goes with the button down until it drags, in pixels.
const DRAGS: f64 = 4.;

/// What there is to look at, in pixels of the screen.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    /// Where it is seen; nothing of it is drawn past that.
    pub view: Rect,
    /// Where its middle is as long as it is smaller than that.
    pub middle: (f64, f64),
    /// How large the picture itself is.
    pub size: (f64, f64),
    /// Pixels of the screen for one of its own where it shows whole, and
    /// where it is as small as it gets.
    pub whole: f64,
    pub least: f64,
}

impl Sight {
    fn most(&self) -> f64 {
        let most = CLOSEST.max(self.whole * CLOSEST).min(WIDEST / self.size.0.max(self.size.1).max(1.));
        most.max(self.whole)
    }
}

/// What the keys, the buttons and the menus ask of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    /// All of it.
    Whole,
    /// A pixel of the screen for each of its own.
    Actual,
    In,
    Out,
}

impl Zoom {
    /// What makes the text larger and smaller elsewhere is for the picture
    /// that is looked at.
    pub fn asked(command: isize) -> Option<Zoom> {
        match Command::numbered(command)? {
            Command::Bigger => Some(Zoom::In),
            Command::Smaller => Some(Zoom::Out),
            Command::ActualSize => Some(Zoom::Whole),
            _ => None,
        }
    }
}

/// The pointer that holds the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    from: (f64, f64),
    /// How far it had been moved then.
    moved: (f64, f64),
    drags: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lens {
    /// Pixels of the screen for one of the picture; none to show it whole.
    scale: Option<f64>,
    /// How far its middle was moved from where it stands by itself.
    moved: (f64, f64),
    held: Option<Held>,
}

/// Where a side of the picture begins, `size` long, in a view from `start`
/// to `end`; and how far it is moved there, of the `by` that was asked. One
/// that is longer than the view leaves none of it empty; one that is shorter
/// stays about `middle`, all of it in sight.
fn along(start: i32, end: i32, middle: f64, size: f64, by: f64) -> (f64, f64) {
    let (start, end) = (f64::from(start), f64::from(end));
    let (first, last) = (start - middle + size / 2., end - middle - size / 2.);
    let by = if size > end - start { by } else { 0. };
    let by = crate::between(by, first.min(last), first.max(last));
    (middle + by - size / 2., by)
}

impl Lens {
    /// Whether it shows it at a size of its own rather than whole.
    pub fn sized(&self) -> bool {
        self.scale.is_some()
    }

    /// Pixels of the screen for one of the picture, where it is not whole.
    pub fn chosen(&self) -> Option<f64> {
        self.scale
    }

    fn scale(&self, s: &Sight) -> f64 {
        self.scale.unwrap_or(s.whole)
    }

    /// Where it begins, how large it is, and how far it is moved, as kept in
    /// sight.
    fn laid(&self, s: &Sight) -> ((f64, f64), (f64, f64), (f64, f64)) {
        let by = self.scale(s);
        let (w, h) = ((s.size.0 * by).round().max(1.), (s.size.1 * by).round().max(1.));
        let (x, dx) = along(s.view.x, s.view.x + s.view.width, s.middle.0, w, self.moved.0);
        let (y, dy) = along(s.view.y, s.view.y + s.view.height, s.middle.1, h, self.moved.1);
        ((x, y), (w, h), (dx, dy))
    }

    /// Where the picture is drawn; what of it is out of the view is not.
    pub fn place(&self, s: &Sight) -> Rect {
        let ((x, y), (w, h), _) = self.laid(s);
        Rect { x: x.round() as i32, y: y.round() as i32, width: w as i32, height: h as i32 }
    }

    /// Whether there is more of it than the view shows.
    pub fn moves(&self, s: &Sight) -> bool {
        let (_, (w, h), _) = self.laid(s);
        w > f64::from(s.view.width) || h > f64::from(s.view.height)
    }

    /// Shows it so large, or whole; what is at a point stays there.
    fn show(&mut self, s: &Sight, scale: Option<f64>, (x, y): (f64, f64)) {
        let (before, (_, _, moved)) = (self.scale(s), self.laid(s));
        self.scale = scale;
        if scale.is_none() {
            self.moved = (0., 0.);
            return;
        }
        let by = self.scale(s) / before;
        let (mx, my) = s.middle;
        self.moved = (x + (mx + moved.0 - x) * by - mx, y + (my + moved.1 - y) * by - my);
        self.moved = self.laid(s).2;
    }

    /// So many times as large, about a point. Made smaller than whole it is
    /// whole, and nothing hides at an edge.
    fn times(&mut self, s: &Sight, by: f64, at: (f64, f64)) {
        if !by.is_finite() || by <= 0. {
            return;
        }
        let now = self.scale(s);
        let next = now * by;
        if next <= s.whole && now >= s.whole {
            return self.show(s, None, at);
        }
        self.show(s, Some(crate::between(next, s.least.min(now), s.most())), at);
    }

    /// Closer, or all of it again: a double click, or a double tap of two
    /// fingers. Closer is its own size, where that is much closer.
    pub fn toggle(&mut self, s: &Sight, at: (f64, f64)) {
        let to = if self.scale.is_some() {
            None
        } else if s.whole * 1.5 <= 1. {
            Some(1.)
        } else {
            Some((s.whole * 2.5).min(s.most()))
        };
        self.show(s, to, at);
    }

    /// What two fingers on the trackpad ask.
    pub fn pinch(&mut self, s: &Sight, p: &Pinch) {
        match p.by {
            Some(by) => self.times(s, by, (p.x, p.y)),
            None => self.toggle(s, (p.x, p.y)),
        }
    }

    /// A step of the keys or the buttons, about the middle of the view.
    pub fn step(&mut self, s: &Sight, how: Zoom) {
        let now = self.scale(s);
        let to = match how {
            Zoom::Whole => None,
            Zoom::Actual => Some(crate::between(1f64, s.least, s.most())),
            Zoom::In => Some(STEPS.into_iter().find(|&step| step > now + 1e-6).unwrap_or(s.most()).min(s.most())),
            Zoom::Out => {
                let next = STEPS.into_iter().rev().find(|&step| step < now - 1e-6).unwrap_or(s.least);
                // On its way down it is whole once.
                if next <= s.whole && now > s.whole + 1e-6 || next < s.least { None } else { Some(next) }
            }
        };
        let middle = |start: i32, size: i32| f64::from(start) + f64::from(size) / 2.;
        self.show(s, to, (middle(s.view.x, s.view.width), middle(s.view.y, s.view.height)));
    }

    /// Whether a scroll is to bring it closer rather than to move it: a
    /// mouse's wheel, or any with a key held.
    pub fn zooms(scroll: &Scroll) -> bool {
        scroll.dy != 0. && (!scroll.precise || scroll.modifiers & (modifiers::OPTION | modifiers::COMMAND | modifiers::CONTROL) != 0)
    }

    /// What the wheel or two fingers that scroll ask; `point` is how many
    /// pixels a point is. Whether anything of it is another now.
    pub fn scroll(&mut self, s: &Sight, scroll: &Scroll, point: f64) -> bool {
        let before = *self;
        if Self::zooms(scroll) {
            let lines = if scroll.precise { scroll.dy / 24. } else { scroll.dy.signum() * scroll.dy.abs().clamp(1., LINES) };
            self.times(s, LINE.powf(lines), (scroll.x, scroll.y));
        } else {
            let unit = if scroll.precise { point } else { 40. * point };
            self.slide(s, scroll.dx * unit, scroll.dy * unit);
        }
        *self != before
    }

    /// Moves it. How far it went.
    pub fn slide(&mut self, s: &Sight, dx: f64, dy: f64) -> (f64, f64) {
        let before = self.laid(s).2;
        self.moved = (before.0 + dx, before.1 + dy);
        self.moved = self.laid(s).2;
        (self.moved.0 - before.0, self.moved.1 - before.1)
    }

    /// From its top, as far down as it goes at the next look.
    pub fn begin(&mut self) {
        self.moved.1 = if self.scale.is_some() { 1e9 } else { 0. };
    }

    pub fn hold(&mut self, s: &Sight, x: f64, y: f64) {
        self.held = Some(Held { from: (x, y), moved: self.laid(s).2, drags: false });
    }

    /// The pointer goes on with the button down. Whether it drags.
    pub fn drag(&mut self, s: &Sight, x: f64, y: f64) -> bool {
        let Some(mut held) = self.held else { return false };
        let (dx, dy) = (x - held.from.0, y - held.from.1);
        held.drags |= dx.hypot(dy) >= DRAGS;
        self.held = Some(held);
        if held.drags {
            self.moved = (held.moved.0 + dx, held.moved.1 + dy);
            self.moved = self.laid(s).2;
        }
        held.drags
    }

    /// The button is let go of. Whether it had dragged.
    pub fn release(&mut self) -> bool {
        self.held.take().is_some_and(|held| held.drags)
    }
}

/// How large a picture of `size` pixels is made to be drawn `shown` pixels
/// wide: as its own, halved as long as that is no smaller than it is shown,
/// so that a hundred sizes on the way closer need only a few; and no larger
/// than the screen takes.
pub fn made(size: (f64, f64), shown: f64) -> (usize, usize) {
    const SIDE: f64 = 8192.;
    const PIXELS: f64 = 16e6;
    let (w, h) = (size.0.max(1.), size.1.max(1.));
    let mut by = 1f64.min(SIDE / w.max(h)).min((PIXELS / (w * h)).sqrt());
    while w * by / 2. >= shown {
        by /= 2.;
    }
    ((w * by).round().max(1.) as usize, (h * by).round().max(1.) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sight(size: (f64, f64), whole: f64) -> Sight {
        Sight { view: Rect { x: 100, y: 50, width: 1000, height: 800 }, middle: (600., 440.), size, whole, least: whole }
    }

    /// Where a point of the screen is in the picture, from 0 to 1.
    fn at(lens: &Lens, s: &Sight, x: f64, y: f64) -> (f64, f64) {
        let ((left, top), (w, h), _) = lens.laid(s);
        ((x - left) / w, (y - top) / h)
    }

    #[test]
    fn what_is_under_the_fingers_stays_under_them() {
        let s = sight((2000., 1200.), 0.4);
        let mut lens = Lens::default();
        assert_eq!(lens.place(&s), Rect { x: 200, y: 200, width: 800, height: 480 });
        // As long as all of it is in sight it grows about its middle.
        lens.pinch(&s, &Pinch { by: Some(1.1), x: 700., y: 400. });
        assert_eq!(lens.place(&s), Rect { x: 160, y: 176, width: 880, height: 528 });
        lens.pinch(&s, &Pinch { by: Some(1.7), x: 700., y: 400. });
        let before = at(&lens, &s, 700., 400.);
        for _ in 0..30 {
            lens.pinch(&s, &Pinch { by: Some(1.05), x: 700., y: 400. });
        }
        let after = at(&lens, &s, 700., 400.);
        assert!((before.0 - after.0).abs() < 0.002 && (before.1 - after.1).abs() < 0.002, "{before:?} {after:?}");
        assert!(lens.sized() && lens.moves(&s));
        // No side of the view is left empty, however far it is moved.
        for (dx, dy) in [(1e6, 1e6), (-1e6, -1e6)] {
            lens.slide(&s, dx, dy);
            let r = lens.place(&s);
            assert!(r.x <= 100 && r.y <= 50 && r.x + r.width >= 1100 && r.y + r.height >= 850, "{r:?}");
        }
        // Together again it is whole, in its own place.
        for _ in 0..60 {
            lens.pinch(&s, &Pinch { by: Some(0.9), x: 300., y: 200. });
        }
        assert_eq!((lens.sized(), lens.place(&s)), (false, Rect { x: 200, y: 200, width: 800, height: 480 }));
    }

    #[test]
    fn a_wheel_brings_it_closer_and_fingers_move_it() {
        let s = sight((2000., 1200.), 0.4);
        let mut lens = Lens::default();
        let scroll = |dy: f64, precise: bool, modifiers: usize| Scroll { dx: 0., dy, precise, glide: Default::default(), x: 600., y: 440., modifiers };
        // Two fingers have nothing to move while it is whole.
        assert!(!lens.scroll(&s, &scroll(30., true, 0), 2.));
        // The first notch of a slow wheel tells of a tenth of a line.
        assert!(lens.scroll(&s, &scroll(0.1, false, 0), 2.));
        assert!((lens.chosen().unwrap() - 0.4 * LINE).abs() < 1e-9);
        // A fast one never jumps further than a few lines.
        assert!(lens.scroll(&s, &scroll(80., false, 0), 2.));
        assert!(lens.chosen().unwrap() < 0.9);
        assert!(lens.scroll(&s, &scroll(60., true, modifiers::COMMAND), 2.));
        let before = lens.place(&s);
        assert!(lens.scroll(&s, &scroll(-20., true, 0), 2.));
        assert_eq!(lens.place(&s), Rect { y: before.y - 40, ..before });
        // As close as it comes, and no closer.
        for _ in 0..100 {
            lens.scroll(&s, &scroll(4., false, 0), 2.);
        }
        assert_eq!(lens.chosen(), Some(8.));
    }

    #[test]
    fn a_double_click_is_closer_and_whole_again() {
        // Its own size, where that is closer; else some of it.
        for (size, whole, closer) in [((4000., 3000.), 0.25, 1.), ((1000., 600.), 1., 2.5), ((20., 20.), 2., 5.), ((1100., 700.), 0.9, 2.25)] {
            let s = sight(size, whole);
            let mut lens = Lens::default();
            lens.toggle(&s, (600., 440.));
            assert_eq!(lens.chosen(), Some(closer), "{size:?}");
            lens.toggle(&s, (600., 440.));
            assert_eq!(lens, Lens::default());
        }
    }

    #[test]
    fn the_keys_go_by_steps_and_stop_at_the_whole() {
        let s = sight((2000., 1200.), 0.4);
        let mut lens = Lens::default();
        let mut seen = Vec::new();
        for _ in 0..3 {
            lens.step(&s, Zoom::In);
            seen.push(lens.chosen());
        }
        assert_eq!(seen, [Some(0.5), Some(0.67), Some(1.)]);
        for _ in 0..3 {
            lens.step(&s, Zoom::Out);
        }
        assert_eq!(lens, Lens::default());
        lens.step(&s, Zoom::Out);
        assert_eq!(lens, Lens::default());
        // One of Files gets smaller than its page is.
        let files = Sight { least: 0.05, ..s };
        lens.step(&files, Zoom::Out);
        assert_eq!(lens.chosen(), Some(0.33));
        lens.step(&files, Zoom::In);
        assert_eq!(lens.chosen(), Some(0.5));
        lens.step(&files, Zoom::Actual);
        assert_eq!(lens.chosen(), Some(1.));
        lens.step(&files, Zoom::Whole);
        assert_eq!(lens, Lens::default());
    }

    #[test]
    fn a_press_that_hardly_moves_does_not_drag() {
        let s = sight((2000., 1200.), 0.4);
        let mut lens = Lens::default();
        lens.toggle(&s, (600., 440.));
        lens.hold(&s, 600., 440.);
        assert!(!lens.drag(&s, 602., 441.));
        assert!(!lens.release());
        let before = lens.place(&s);
        lens.hold(&s, 600., 440.);
        assert!(lens.drag(&s, 650., 430.));
        assert_eq!(lens.place(&s), Rect { x: before.x + 50, y: before.y - 10, ..before });
        assert!(lens.release() && !lens.release());
    }

    #[test]
    fn a_picture_is_made_in_a_few_sizes_on_its_way_closer() {
        assert_eq!(made((4000., 3000.), 900.), (1000, 750));
        assert_eq!(made((4000., 3000.), 1100.), (2000, 1500));
        assert_eq!(made((4000., 3000.), 9000.), (4000, 3000));
        // One the screen would not take.
        let (w, h) = made((30_000., 200.), 60_000.);
        assert!(w <= 8192 && h > 0);
        let (w, h) = made((12_000., 9000.), 60_000.);
        assert!(w * h <= 16_010_000, "{w} × {h}");
        assert_eq!(made((0., 0.), 10.), (1, 1));
    }
}
