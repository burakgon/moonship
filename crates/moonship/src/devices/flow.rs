//! How many encoded pictures may be on their way to whoever looks at a
//! device, and how much each second of them may weigh. What is on its way is
//! what the line holds and two more: with fewer it stands still, with more
//! they wait somewhere and the finger is ahead of its picture. A picture that
//! was encoded is never left out, as the later ones are made of it; those
//! before that are.
//!
//! A line says nothing of itself, and is known by when each picture was seen.
//! The quickest tells how long the way is. Where all come later than that for
//! a while they wait behind each other: the line is full, and what came
//! through it meanwhile is what it carries.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The most pictures on their way: a line of a quarter of a second.
const MOST: f64 = 15.;
/// The least that a picture is still of use with.
const LEAST_BITS: f64 = 400_000.;
/// It begins with this, until the first picture was seen.
const FIRST_BITS: f64 = 3_000_000.;
/// How long a line is taken for as quick as it once was: a phone goes from
/// one network into another.
const MEMORY: Duration = Duration::from_secs(8);
/// So long all are late before anything follows, in milliseconds: a phone may
/// only have been busy with something else.
const LASTS: f64 = 300.;
/// For so long, in milliseconds, they may wait for each other.
const BEHIND: f64 = 45.;
/// The most that is made up for where they come in heaps.
const UNEVEN: f64 = 80.;

#[derive(Debug)]
struct Sent {
    number: u64,
    at: Instant,
    bits: f64,
    /// Nothing else was on its way.
    alone: bool,
}

/// All that was seen for a while had waited for others.
#[derive(Debug)]
struct Waits {
    since: Instant,
    /// How long the one that waited the least, and the one that waited the
    /// most, in milliseconds.
    least: f64,
    longest: f64,
    pictures: u32,
    /// What came since then.
    bits: f64,
}

#[derive(Debug)]
pub struct Flow {
    sent: VecDeque<Sent>,
    rate: f64,
    most: f64,
    bits: f64,
    /// The quickest there and back of each second, in milliseconds, and what
    /// it weighed.
    quickest: VecDeque<(Instant, f64, f64)>,
    /// What came within the last second.
    came: VecDeque<(Instant, f64)>,
    /// The first that was seen: how long it took, and how heavy it was. Then
    /// how many were.
    first: Option<(f64, f64)>,
    known: u32,
    /// What the line was found to carry when it was last full, in bits a
    /// second.
    carries: Option<f64>,
    waits: Option<Waits>,
    /// By how much later than the quickest some come though the line is not
    /// full: a network that brings them in heaps.
    uneven: f64,
    changed: Instant,
    /// By how much they become heavier in one step.
    grows: f64,
    lightened: Option<Instant>,
    /// They are late again soon after they were made lighter: the next goes
    /// alone, and says how long the way is. With it how late they were, and
    /// what came of them.
    alone: Option<(f64, f64)>,
    /// What the line carried at least, by the last pictures that were heavy.
    heavy: VecDeque<f64>,
}

impl Flow {
    pub fn new(rate: u32, bits: u32, now: Instant) -> Self {
        let most = f64::from(bits.max(1));
        Self {
            sent: VecDeque::new(),
            rate: f64::from(rate.max(1)),
            most,
            bits: most.min(FIRST_BITS),
            quickest: VecDeque::new(),
            came: VecDeque::new(),
            first: None,
            known: 0,
            carries: None,
            waits: None,
            uneven: 0.,
            changed: now,
            grows: 1.25,
            lightened: None,
            alone: None,
            heavy: VecDeque::new(),
        }
    }

    /// `bytes`: of the picture.
    pub fn sent(&mut self, number: u64, bytes: usize, now: Instant) {
        self.sent.push_back(Sent { number, at: now, bits: bytes as f64 * 8., alone: self.sent.is_empty() });
        // Nobody says any more that they were seen.
        if self.sent.len() > 256 {
            self.sent.pop_front();
        }
    }

    /// It was seen, and all before it.
    pub fn seen(&mut self, number: u64, now: Instant) {
        let full = self.is_full() && self.carries.is_some();
        let (mut last, mut bits) = (None, 0.);
        while self.sent.front().is_some_and(|sent| sent.number <= number) {
            let sent = self.sent.pop_front().unwrap();
            bits += sent.bits;
            last = Some(sent);
        }
        let Some(sent) = last else { return };
        self.came.push_back((now, bits));
        while self.came.len() > 2 && now.duration_since(self.came[1].0) > Duration::from_millis(900) {
            self.came.pop_front();
        }
        let took = (now.duration_since(sent.at).as_secs_f64() * 1000.).max(0.1);
        self.known += 1;
        if self.known == 1 {
            // At least so much came, had the way itself taken no time.
            self.lighter_than(sent.bits / took * 1000.);
            (self.first, self.quickest) = (Some((took, sent.bits)), [(now, took, sent.bits)].into());
        } else if self.alone.is_none() {
            self.follows(took, full, &sent, bits, now);
        } else if sent.alone {
            self.knows_the_way(took, sent.bits, now);
        }
    }

    /// As much as goes well over a line that carries so much.
    fn lighter_than(&mut self, carries: f64) {
        self.bits = crate::between(carries * 0.8, LEAST_BITS.min(self.most), self.most);
    }

    /// A heavier one takes longer than the quickest by what it weighs more. So
    /// much at least the line carries: it may have waited as well, and the
    /// first one for its decoder.
    fn carried(&self, took: f64, bits: f64) -> Option<f64> {
        let (quickest, lightest) = self.quickest();
        (bits - lightest > 40_000.).then(|| (bits - lightest) / (took - quickest).max(3.) * 1000.)
    }

    /// How long one takes that nothing was before. Where that is hardly
    /// sooner nothing has waited: the way itself has become longer.
    fn knows_the_way(&mut self, took: f64, bits: f64, now: Instant) {
        let Some((late, came)) = self.alone.take() else { return };
        let (own, regular) = self.carries.map_or((0., 0.), |carries| (bits / carries * 1000., self.bits / self.rate / carries * 1000.));
        let one = (took - own).max(took * 0.3) + regular;
        if one - self.quickest().0 > (late * 0.5).max(14.) {
            // Fewer were on their way than it holds, so nothing is known of
            // what it carries.
            (self.carries, self.grows, self.quickest) = (None, 1.12, [(now, took, bits)].into());
        } else {
            self.carries = Some(came);
            self.lighter_than(came.min(self.bits * 1.125));
            self.quickest = [(now, one, self.bits / self.rate)].into();
        }
        (self.waits, self.lightened, self.changed) = (None, None, now);
    }

    /// Makes them lighter where they wait for each other, at once by as much
    /// as is needed, and heavier again where they do not.
    fn follows(&mut self, took: f64, full: bool, sent: &Sent, bits: f64, now: Instant) {
        match self.quickest.back_mut() {
            Some((at, least, weighs)) if now.duration_since(*at) < Duration::from_secs(1) => {
                if took < *least {
                    (*least, *weighs) = (took, sent.bits);
                }
            }
            _ => self.quickest.push_back((now, took, sent.bits)),
        }
        while self.quickest.len() > 1 && now.duration_since(self.quickest[0].0) > MEMORY {
            self.quickest.pop_front();
        }
        let (quickest, lightest) = self.quickest();
        // The first is all of the screen. Where it took much longer than one
        // that is lighter, that is what the line carries.
        if let Some((took, bits)) = self.first.take_if(|first| lightest < first.1 * 0.5)
            && let Some(carries) = self.carried(took, bits)
        {
            self.bits = crate::between(carries * 0.8, self.bits, self.most);
            if took - quickest > 60. && carries * 0.8 < self.most {
                self.carries = Some(carries);
            }
        }
        // A line that carries more than it did is known by a few of them.
        if let Some(carries) = self.carried(took, sent.bits) {
            self.heavy.push_back(carries);
            if self.heavy.len() > 3 {
                self.heavy.pop_front();
                let carries = self.heavy.iter().copied().fold(f64::INFINITY, f64::min);
                if self.carries.is_none_or(|known| carries > known * 1.3) {
                    (self.carries, self.bits) = (None, crate::between(carries * 0.8, self.bits, self.most));
                }
            }
        }
        let (late, slack) = (took - quickest, (quickest * 0.3).max(28.));
        if late > slack || full {
            // What was there before they were made lighter says nothing of it.
            if self.lightened.is_some_and(|at| sent.at < at + Duration::from_millis(150)) {
                return;
            }
            let Some(run) = &mut self.waits else {
                self.waits = Some(Waits { since: now, least: late, longest: late, pictures: 1, bits: 0. });
                return;
            };
            (run.least, run.longest, run.pictures, run.bits) = (run.least.min(late), run.longest.max(late), run.pictures + 1, run.bits + bits);
            let lasted = now.duration_since(run.since).as_secs_f64() * 1000.;
            if run.pictures > 3 && lasted > LASTS * (slack / run.least.max(slack)).max(0.4) {
                let (came, least) = (run.bits / lasted * 1000., run.least);
                self.fills(came, least, slack, now);
            }
            return;
        }
        let longest = self.waits.take().map_or(late, |run| run.longest.max(late));
        self.uneven = (self.uneven * 0.99).max(longest).min(UNEVEN);
        // What came since the first of them did, and not that one: what it
        // weighs was on its way before.
        let since = now.duration_since(self.came[0].0).as_secs_f64().max(0.5);
        let came = self.came.iter().skip(1).map(|(_, bits)| bits).sum::<f64>() / since;
        // It plainly carries more than it did.
        if self.carries.is_some_and(|carries| came > carries * 1.2) {
            self.carries = None;
        }
        // Quickly up to what it was found to carry, and slowly over that.
        let goal = self.carries.map_or(self.most, |carries| carries * 0.85).min(self.most);
        let quickly = self.bits < goal;
        if late < 12. && came > self.bits * 0.5 && now.duration_since(self.changed) > Duration::from_millis(if quickly { 250 } else { 500 }) {
            self.bits = if quickly { (self.bits * self.grows).min(goal) } else { (self.bits * 1.04).min(self.most) };
            self.changed = now;
        }
    }

    /// So much came while the line was full.
    fn fills(&mut self, came: f64, late: f64, slack: f64, now: Instant) {
        (self.changed, self.waits) = (now, None);
        if late > slack && self.lightened.is_some_and(|at| now.duration_since(at) < Duration::from_secs(3)) {
            self.alone = Some((late, came));
            return;
        }
        (self.lightened, self.carries, self.grows) = (Some(now), Some(came), 1.25);
        self.heavy.clear();
        self.lighter_than(came.min(self.bits * 1.125));
    }

    /// How long the quickest took, and what it weighed.
    fn quickest(&self) -> (f64, f64) {
        self.quickest.iter().map(|&(_, took, bits)| (took, bits)).fold((f64::INFINITY, 0.), |one, other| if other.0 < one.0 { other } else { one })
    }

    /// Whether the line was found to carry less than was asked for.
    pub fn is_narrow(&self) -> bool {
        self.carries.is_some()
    }

    /// How many may be on their way: as many as are sent until the first of
    /// them is seen, and no heavier together than what the line takes in that
    /// time.
    pub fn room(&self) -> u32 {
        if self.known < 2 || self.alone.is_some() {
            return 1;
        }
        let long = self.quickest().0 + self.uneven;
        let pictures = (long * self.rate / 1000.).ceil() + 2.;
        let heavy = self.carries.map_or(MOST, |carries| {
            let free = carries * (long + BEHIND) / 1000. - self.sent.iter().map(|sent| sent.bits).sum::<f64>();
            self.sent.len() as f64 + (free * self.rate / self.bits).ceil().max(0.)
        });
        pictures.min(heavy).clamp(1., MOST) as u32
    }

    pub fn bits(&self) -> u32 {
        self.bits as u32
    }

    /// Whether so many are on their way that the next has to wait.
    pub fn is_full(&self) -> bool {
        self.sent.len() >= self.room() as usize
    }
}

/// So many bits a dot of a picture needs, where much of it moves. With less
/// an encoder leaves most of the pictures out, and what moves stands still.
const BITS_A_DOT: f64 = 0.015;
/// The longer side of the smallest picture that can still be read.
const LEAST_EDGE: u32 = 960;

/// How large pictures are that go over a line: as large as they were asked
/// for, or smaller where it carries little.
#[derive(Debug)]
pub struct Fit {
    most: u32,
    edge: u32,
    /// Since when another size would do better, and whether a smaller one.
    other: Option<(Instant, bool)>,
}

impl Fit {
    /// `most`: the longer side, as it was asked for.
    pub fn new(most: u32) -> Self {
        Self { most, edge: most, other: None }
    }

    pub fn edge(&self) -> u32 {
        self.edge
    }

    /// Goes over to another size where that would have done better for a
    /// while: each begins with a picture that is made of no other.
    pub fn fits(&mut self, shape: (f64, f64), bits: u32, rate: u32, now: Instant) {
        let fit = self.best(shape, bits, rate);
        let smaller = f64::from(fit) < f64::from(self.edge) * 0.85;
        let larger = f64::from(fit) > f64::from(self.edge) * 1.25 || fit == self.most && self.edge < fit;
        if !smaller && !larger {
            self.other = None;
            return;
        }
        let since = self.other.filter(|(_, was)| *was == smaller).map_or(now, |(since, _)| since);
        self.other = Some((since, smaller));
        if now.duration_since(since) > Duration::from_millis(if smaller { 700 } else { 5000 }) {
            (self.edge, self.other) = (fit, None);
        }
    }

    /// The one for so many bits, at once.
    pub fn is_for(&mut self, shape: (f64, f64), bits: u32, rate: u32) {
        (self.edge, self.other) = (self.best(shape, bits, rate), None);
    }

    fn best(&self, (width, height): (f64, f64), bits: u32, rate: u32) -> u32 {
        let dots = f64::from(bits) / (f64::from(rate.max(1)) * BITS_A_DOT);
        let long = (dots * width.max(height) / width.min(height).max(1.)).sqrt();
        crate::between(long as u32, LEAST_EDGE.min(self.most), self.most)
    }
}

/// How late what a hand does comes over a line. What was done in even steps
/// comes in heaps there, and a device that measures a finger by when it hears
/// of it flings a page that was only pushed. So whoever sends a touch from
/// afar says when it was, by a clock of its own, and the device is told how
/// long ago that was.
#[derive(Debug, Default)]
pub struct Late {
    begun: Option<Instant>,
    turned: Option<Instant>,
    /// The least between that clock and this one: what came the quickest way,
    /// of this while and of the one before.
    least: Option<f64>,
    before: Option<f64>,
}

impl Late {
    /// So many milliseconds ago it was, as far as that can be told.
    pub fn of(&mut self, done: f64, now: Instant) -> f64 {
        let begun = *self.begun.get_or_insert(now);
        let apart = now.duration_since(begun).as_secs_f64() * 1000. - done;
        if !apart.is_finite() {
            return 0.;
        }
        if now.duration_since(*self.turned.get_or_insert(now)) > MEMORY {
            (self.before, self.least, self.turned) = (self.least, None, Some(now));
        }
        let known = [self.least, self.before].into_iter().flatten().fold(f64::INFINITY, f64::min);
        // So much is no line's doing: that clock stood still, as a phone's
        // does while it sleeps.
        if apart - known > 400. {
            (self.least, self.before) = (Some(apart), None);
            return 0.;
        }
        self.least = Some(self.least.map_or(apart, |least| least.min(apart)));
        (apart - known).max(0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somebody who looks at a screen where everything moves.
    struct Line {
        flow: Flow,
        begun: Instant,
        now: Instant,
        /// When it is through with all that was given to it.
        free: Instant,
        number: u64,
        last: Instant,
        seen: VecDeque<(u64, Instant)>,
        /// They are seen together, once in so many milliseconds.
        heaps: f64,
        /// Some are light and some are heavy, as they are of what a finger
        /// moves.
        varied: Option<u64>,
    }

    /// Of a second: how many pictures went out, how many bits, and how late
    /// the latest came.
    #[derive(Debug)]
    struct Second {
        pictures: u32,
        bits: f64,
        latest: f64,
    }

    impl Line {
        fn new() -> Self {
            let now = Instant::now();
            Self { flow: Flow::new(60, 8_000_000, now), begun: now, now, free: now, number: 0, last: now, seen: VecDeque::new(), heaps: 0., varied: None }
        }

        /// It carries `speed` bits a second, and takes `trip` milliseconds
        /// there and back.
        fn brings(&mut self, speed: f64, trip: f64) -> Second {
            let mut second = Second { pictures: 0, bits: 0., latest: 0. };
            for _ in 0..60 {
                while let Some((number, at)) = self.seen.pop_front_if(|(_, at)| *at <= self.now) {
                    self.flow.seen(number, at);
                }
                if !self.flow.is_full() {
                    // The first is all of the screen. An encoder makes up for
                    // those that it was not asked for, as far as it can.
                    let since = self.now.duration_since(self.last).as_secs_f64().clamp(1. / 60., 3. / 60.);
                    let by = self.varied.as_mut().map_or(1., |odd| {
                        *odd = odd.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                        [0.3, 0.3, 0.3, 0.3, 0.3, 0.3, 1., 1., 1., 4.5][(*odd >> 40) as usize % 10]
                    });
                    let weighs = if self.number == 0 { 400_000. } else { (f64::from(self.flow.bits()) * since * by).min(250_000.) };
                    (self.number, self.last) = (self.number + 1, self.now);
                    self.flow.sent(self.number, (weighs / 8.) as usize, self.now);
                    self.free = self.free.max(self.now) + Duration::from_secs_f64(weighs / speed);
                    let mut at = (self.free + Duration::from_secs_f64(trip / 1000.)).duration_since(self.begun).as_secs_f64() * 1000.;
                    if self.heaps > 0. {
                        at = (at / self.heaps).ceil() * self.heaps;
                    }
                    let at = self.begun + Duration::from_secs_f64(at / 1000.);
                    self.seen.push_back((self.number, at));
                    second.pictures += 1;
                    second.bits += weighs;
                    second.latest = second.latest.max(at.duration_since(self.now).as_secs_f64() * 1000. - trip / 2.);
                }
                self.now += Duration::from_nanos(1_000_000_000 / 60);
            }
            second
        }
    }

    #[test]
    fn a_line_that_carries_all_gets_all() {
        for trip in [2., 80., 180.] {
            let mut line = Line::new();
            for _ in 0..3 {
                line.brings(1e9, trip);
            }
            for _ in 0..12 {
                let second = line.brings(1e9, trip);
                assert!(second.pictures == 60 && second.bits > 7_900_000., "{trip}: {second:?}");
            }
            // No more are on their way than the way holds.
            let holds = (trip * 60. / 1000.) as u32;
            assert!((holds + 1..=holds + 4).contains(&line.flow.room()), "{trip}: {}", line.flow.room());
        }
    }

    #[test]
    fn a_narrow_line_gets_what_it_carries_and_no_picture_waits_for_long() {
        for (speed, trip) in [(3e6, 80.), (2.5e6, 40.), (1e6, 200.), (5e5, 100.)] {
            let mut line = Line::new();
            line.brings(speed, trip);
            line.brings(speed, trip);
            for _ in 0..20 {
                let second = line.brings(speed, trip);
                assert!(second.pictures > 52 && second.bits > speed * 0.75 && second.latest < trip / 2. + 90., "{speed} {trip}: {second:?}");
            }
        }
    }

    #[test]
    fn a_line_that_becomes_another_is_soon_known() {
        for odd in [None, Some(7), Some(99), Some(2026)] {
            let mut line = Line::new();
            line.varied = odd;
            let mut lasts = |seconds: usize, speed, trip| (0..seconds).map(|_| line.brings(speed, trip)).last().unwrap();
            lasts(4, 1e9, 4.);
            // Narrower and longer, as in a train; then wider, and as wide as
            // at first but longer.
            let narrow = lasts(4, 1e6, 200.);
            assert!(narrow.pictures > 32 && narrow.latest < 480., "{odd:?}: {narrow:?}");
            let wide = lasts(9, 1e8, 40.);
            assert!(wide.pictures == 60 && wide.bits > 4_500_000. && wide.latest < 60., "{odd:?}: {wide:?}");
            let far = lasts(3, 1e8, 140.);
            assert!(far.pictures > 56 && far.bits > 4_200_000. && far.latest < 110., "{odd:?}: {far:?}");
        }
    }

    #[test]
    fn pictures_that_come_in_heaps_do_not_make_a_line_full() {
        let mut line = Line::new();
        line.heaps = 100.;
        line.brings(5e7, 6.);
        for _ in 0..12 {
            line.brings(5e7, 6.);
        }
        let second = line.brings(5e7, 6.);
        assert!(second.pictures == 60 && second.bits > 7_900_000., "{second:?}");
        // Nor does a phone that was busy for a moment.
        line.heaps = 0.;
        line.brings(5e7, 6.);
        line.seen.push_back((line.number + 1, line.now + Duration::from_millis(350)));
        line.brings(5e7, 6.);
        assert_eq!(line.flow.bits(), 8_000_000);
    }

    #[test]
    fn a_line_that_carries_little_gets_smaller_pictures() {
        let (mut fit, begun) = (Fit::new(1920), Instant::now());
        let mut after = |millis: u64, bits: u32| {
            fit.fits((884., 1920.), bits, 60, begun + Duration::from_millis(millis));
            fit.edge()
        };
        assert_eq!((after(0, 8_000_000), after(100, 1_600_000)), (1920, 1920));
        // Only where that lasts, and then as small as it has to be.
        assert_eq!((after(200, 800_000), after(800, 800_000)), (1920, 1920));
        assert_eq!((after(850, 2_000_000), after(900, 800_000), after(1500, 800_000)), (1920, 1920, 1920));
        assert_eq!((after(1700, 800_000), after(1800, 900_000), after(9000, 700_000)), (1389, 1389, 1389));
        // Larger again after a longer while, and never larger than was asked.
        assert_eq!((after(9100, 8_000_000), after(14000, 8_000_000), after(14200, 8_000_000)), (1389, 1389, 1920));
        assert_eq!((after(15000, 100_000), after(16000, 100_000)), (1920, 960));
        // One that is small already stays so, and one that lies is as long.
        let mut small = Fit::new(480);
        small.is_for((220., 480.), 100_000, 20);
        assert_eq!(small.edge(), 480);
        let mut lies = Fit::new(1920);
        lies.is_for((1920., 884.), 800_000, 60);
        assert_eq!(lies.edge(), 1389);
    }

    #[test]
    fn a_touch_that_comes_late_says_how_late_it_is() {
        let (mut late, begun) = (Late::default(), Instant::now());
        let mut at = |done: f64, came: u64| late.of(done, begun + Duration::from_millis(came)).round();
        // In even steps of ten, by a clock that is far from this one.
        assert_eq!((at(5000., 20), at(5010., 30), at(5020., 40)), (0., 0., 0.));
        // The line stands still, and brings four at once.
        assert_eq!((at(5030., 80), at(5040., 80), at(5050., 80), at(5060., 80)), (30., 20., 10., 0.));
        // One comes quicker than any before: from then on that is on time.
        assert_eq!((at(5070., 85), at(5080., 100)), (0., 5.));
        // It slept, and its clock with it.
        assert_eq!((at(5090., 9000), at(5100., 9012)), (0., 2.));
    }
}
