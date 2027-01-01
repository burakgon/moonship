//! How much may be on its way over a Bridge at once.
//!
//! The local write queue cannot see bytes already inside SSH. Keep a bounded
//! number of bytes and receipt markers in flight across all channels, with a
//! small reserve for interactive messages. An ACK means the other end parsed
//! the bytes. Per-viewer credit still requires delivery.
//!
//! What is more than a line carries stands in a queue, and a key waits behind
//! it. But late answers alone do not say so: a radio that sleeps, a mobile
//! network and a relay answer late by themselves, and in a flood nearly always
//! as late as they ever do, since nothing overtakes what was held up. What
//! tells the two apart is what less on its way brings. A queue gets shorter by
//! as much. An uneven line answers as late as before, and has only carried
//! less. So each cut is a question, and the answer to it is believed.
use super::mux::{CHUNK, WINDOW, invalid};
use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};

const RESERVE: usize = 16 << 10;
const MIN_FLIGHT: usize = 4096;
/// The least that a marker goes for. A window is so many whole ones: one that
/// is less by a part of one has as much on its way as before, and asks nothing.
const BATCH: usize = 1024;
/// As much as a key and its echo: what has no more before it waits for nothing
/// of ours.
const ALONE: usize = 2048;
/// How long nobody asks whether the line has become shorter: while a flood
/// goes on, only less on its way can show it.
const ASK: Duration = Duration::from_secs(5);

/// A receipt marker: when it went, for how many bytes, and how much was on its
/// way with it.
struct Mark {
    serial: u32,
    sent: Instant,
    bytes: usize,
    ahead: usize,
}

/// What a cut asks: whether the lateness before it was that of a queue.
struct Question {
    limit: usize,
    late: Duration,
}

impl Question {
    /// How late the answers are with `limit` on its way, if this part of the
    /// lateness was a queue's.
    fn expects(&self, limit: usize, part: f64) -> Duration {
        self.late.mul_f64(1. - part * (1. - limit as f64 / self.limit as f64))
    }
}

/// What some answers say together.
struct Round {
    size: usize,
    count: u32,
    sum: Duration,
    soonest: Duration,
    latest: Duration,
}

impl Round {
    const NEW: Self = Self {
        size: 0,
        count: 0,
        sum: Duration::ZERO,
        soonest: Duration::MAX,
        latest: Duration::ZERO,
    };
    fn hear(&mut self, late: Duration) {
        self.count += 1;
        self.sum += late;
        self.soonest = self.soonest.min(late);
        self.latest = self.latest.max(late);
    }
}

pub(super) struct Flight {
    marks: VecDeque<Mark>,
    serial: u32,
    bytes: usize,
    outstanding: usize,
    limit: usize,
    /// The soonest that the line answers, and how late it does so by itself
    /// while a flood goes over it.
    floor: Duration,
    own: Duration,
    /// Nothing was ever late yet: up in long steps.
    growing: bool,
    /// Steps up since the last cut.
    steps: u32,
    asked: Option<Question>,
    ask_at: Instant,
    /// Markers on their way that went before the last change.
    before: usize,
    /// The answers to what went with a full window on its way, after the last
    /// change: as many as were on their way at the first of them.
    round: Round,
    /// All answers of a flood since the last change, also to what went before.
    heard: Round,
}

/// `bytes` by as much as `to` is of `from`.
fn scaled(bytes: usize, to: Duration, from: Duration) -> usize {
    whole((bytes as f64 * to.as_secs_f64() / from.as_secs_f64().max(1e-9)) as usize)
}
fn whole(bytes: usize) -> usize {
    bytes.next_multiple_of(BATCH)
}

impl Flight {
    pub fn new(now: Instant) -> Self {
        Self {
            marks: Default::default(),
            serial: 0,
            bytes: 0,
            outstanding: 0,
            limit: CHUNK,
            floor: Duration::MAX,
            own: Duration::ZERO,
            growing: true,
            steps: 0,
            asked: None,
            ask_at: now + ASK,
            before: 0,
            round: Round::NEW,
            heard: Round::NEW,
        }
    }
    pub fn full(&self) -> bool {
        self.outstanding >= self.limit || self.marks.len() >= 32
    }
    pub fn blocked(&self, bulk: bool) -> bool {
        self.full() && (bulk || self.bytes >= RESERVE)
    }
    pub fn quantum(&self) -> usize {
        if self.full() {
            BATCH
        } else {
            (self.limit / 16).clamp(BATCH, CHUNK)
        }
    }
    pub fn sent(&mut self, n: usize, now: Instant) -> Option<u32> {
        self.bytes += n;
        // Sample the first message even when it's just the greeting.
        let batch = (self.limit / 32).max(BATCH);
        if self.full() || self.serial != 0 && self.bytes < batch {
            return None;
        }
        if self.outstanding == 0 {
            // It went over an empty line, and says itself how late that is.
            self.ask_at = now + ASK;
        }
        self.serial = self.serial.wrapping_add(1);
        self.outstanding += self.bytes;
        self.marks.push_back(Mark {
            serial: self.serial,
            sent: now,
            bytes: std::mem::take(&mut self.bytes),
            ahead: self.outstanding,
        });
        Some(self.serial)
    }
    pub fn ack(&mut self, serial: u32, now: Instant) -> io::Result<()> {
        let mark = self.marks.pop_front().ok_or_else(invalid)?;
        if mark.serial != serial {
            return Err(invalid());
        }
        self.outstanding -= mark.bytes;
        let late = now.saturating_duration_since(mark.sent);
        self.growing |= late < self.floor / 2;
        self.floor = self.floor.min(late);
        if mark.ahead <= ALONE {
            // One that was hours late, as after a phone slept, says no more
            // than one twice as late as it should be.
            let late = late.min((self.own + self.margin()) * 2);
            self.own = if late > self.own { (self.own + late) / 2 } else { self.own - (self.own - late) / 16 };
        }
        self.own = self.own.max(self.floor);
        if mark.ahead >= self.limit / 2 {
            self.heard.hear(late);
        }
        if self.before > 0 {
            self.before -= 1;
            // What went before a cut tells better and better how late it was,
            // and so how deep the cut has to be.
            let aim = self.aim();
            if let Some(asked) = &mut self.asked
                && mark.ahead >= asked.limit * 3 / 4
            {
                asked.late = (asked.late + late) / 2;
                self.limit = self.limit.min(scaled(asked.limit, aim, asked.late).max(MIN_FLIGHT));
            }
        } else {
            self.observe(late, mark.ahead, now);
        }
        Ok(())
    }

    /// What a queue may add before it counts. An 80 ms route with no backlog
    /// has as much reason to grow as a LAN.
    fn margin(&self) -> Duration {
        (self.floor / 20).clamp(Duration::from_millis(4), Duration::from_millis(6))
    }
    /// Where a cut goes: a little below what the line does by itself, so that
    /// each also asks whether it does better by now.
    fn aim(&self) -> Duration {
        self.floor + (self.own - self.floor) * 3 / 4 + self.margin() / 2
    }

    /// One answer to what went after the last change.
    fn observe(&mut self, late: Duration, ahead: usize, now: Instant) {
        // Sparse typing says how late the line is, but not what it carries. Nor
        // does what went before a cut got deeper say what that one brought.
        let most = if self.asked.is_some() { self.limit * 5 / 4 + ALONE } else { usize::MAX };
        if !(self.limit * 3 / 4..=most).contains(&ahead) {
            return;
        }
        // Where far too much waits a single one is enough, unless the cut
        // before is still in doubt.
        if late > (self.own + self.margin()) * 2
            && self.limit > MIN_FLIGHT
            && self.asked.as_ref().is_none_or(|asked| late < asked.expects(self.limit, 0.8))
        {
            return self.cut(late, now);
        }
        if self.round.count == 0 {
            // And one is enough where nothing waits.
            let known = if self.growing { self.own } else { self.floor };
            if self.asked.is_none() && now < self.ask_at && late < known + self.margin() {
                return self.more();
            }
            self.round.size = self.marks.len();
        }
        self.round.hear(late);
        if self.round.count as usize > self.round.size {
            self.judge(now);
        }
    }

    /// A whole round is there.
    fn judge(&mut self, now: Instant) {
        let late = self.round.sum / self.round.count;
        if let Some(asked) = self.asked.take() {
            if late > asked.expects(self.limit, -1.) && self.limit > MIN_FLIGHT {
                // Later still, with less on its way: the line itself changed.
                return self.cut(late, now);
            }
            if late > asked.expects(self.limit, 0.25) {
                // No queue: the line answers so late whatever is on its way.
                self.own = self.own.max(late);
                self.floor = self.floor.max(self.round.soonest);
                self.limit = asked.limit;
                self.steps = 3;
                return self.more();
            }
            // A queue. An answer much sooner than in any flood before may not
            // be the soonest yet.
            if late < self.own * 3 / 4 {
                self.ask_at = now;
            }
            self.own = self.own.min(late).max(self.floor);
            // As much as came in the time the line takes by itself.
            let carried = scaled(asked.limit, late, asked.late).min(asked.limit);
            if carried > self.limit {
                return self.change(carried);
            }
        }
        // An uneven line is now and then later than it was.
        let uneven = (self.round.latest - self.round.soonest) / 2;
        if late > self.own + self.margin() * 2 + uneven {
            self.cut(late, now);
        } else if now >= self.ask_at {
            self.ask(late, self.limit / 2, now);
        } else {
            self.more();
        }
    }

    fn cut(&mut self, late: Duration, now: Instant) {
        self.steps = 0;
        self.growing = false;
        self.ask(late, scaled(self.limit, self.aim(), late).min(self.limit * 15 / 16), now);
    }
    fn ask(&mut self, late: Duration, limit: usize, now: Instant) {
        let before = self.limit;
        // The smallest window asks too: a longer line must not hold it there.
        let least = if before > MIN_FLIGHT { MIN_FLIGHT } else { MIN_FLIGHT / 2 };
        self.change(limit.min(before - BATCH).max(least));
        if self.limit <= before * 3 / 4 {
            self.ask_at = now + ASK;
        }
        self.asked = Some(Question { limit: before, late });
    }
    fn more(&mut self) {
        // Bound each increase to three packets. Once the path fills, smaller
        // steps keep keystrokes ahead of the flood.
        let growth = match (self.growing, self.steps) {
            (true, _) if self.floor > Duration::from_millis(60) && self.limit < WINDOW / 2 => self.limit * 3 / 4,
            (true, _) | (_, 3..) => self.limit / 4,
            _ => self.limit / 12,
        };
        self.steps += 1;
        let least = if self.growing { 4096 } else { BATCH };
        self.change((self.limit + crate::between(growth, least, 3 * CHUNK)).clamp(MIN_FLIGHT, WINDOW));
    }
    fn change(&mut self, limit: usize) {
        self.limit = whole(limit);
        self.before = self.marks.len();
        self.round = Round::NEW;
        // All of a round trip was there in less than half the time that the line
        // took by itself: it is a shorter one now, and what comes on top of that
        // from here on is a queue.
        if self.heard.count >= 4 && self.heard.latest < self.own / 2 {
            self.own = self.heard.latest;
        }
        self.heard = Round::NEW;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    /// How a line is late by itself.
    #[derive(Clone, Copy, Debug)]
    enum Uneven {
        /// Each packet for itself.
        Each,
        /// What comes waits until a radio wakes.
        Sleeps,
        /// Even, but for a stop every second or two.
        Stops,
        /// Slowly up and down.
        Walks,
    }

    /// Milliseconds there and back, how much more or less they are, and KB a
    /// second.
    #[derive(Clone, Copy, Debug)]
    struct Line(f64, f64, f64, Uneven);

    fn even(around: f64, mbit: f64) -> Line {
        Line(around, 0., mbit * 1e6 / 8192., Uneven::Each)
    }

    /// The same throws each time.
    struct Dice(u64);
    impl Dice {
        fn roll(&mut self, from: f64, to: f64) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            from + (to - from) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// One way over a line. All times are in milliseconds.
    struct Way {
        line: Line,
        dice: Dice,
        free: f64,
        last: f64,
        wakes: f64,
        drift: f64,
    }
    impl Way {
        fn new(line: Line, seed: u64) -> Self {
            let dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            Self { line, dice, free: 0., last: 0., wakes: 0., drift: 0. }
        }
        /// When the last of these bytes is there: a packet after the other as
        /// fast as the line goes, and none overtakes another.
        fn carry(&mut self, now: f64, bytes: usize) -> f64 {
            let Line(around, spread, rate, uneven) = self.line;
            let half = spread / 2.;
            let mut left = bytes as f64;
            while left > 0. {
                let packet = left.min(1448.);
                left -= packet;
                self.free = now.max(self.free) + packet / 1.024 / rate;
                let there = self.free + around / 2.;
                let there = match uneven {
                    Uneven::Each => there + self.dice.roll(-half, half),
                    Uneven::Sleeps => {
                        while self.wakes < there - half {
                            self.wakes += self.dice.roll(0., 2. * spread);
                        }
                        self.wakes
                    }
                    Uneven::Stops => {
                        while self.wakes + spread < there {
                            self.wakes += self.dice.roll(700., 2300.);
                        }
                        if there < self.wakes { there } else { self.wakes + spread }
                    }
                    Uneven::Walks => {
                        while self.wakes < there {
                            self.wakes += 20.;
                            self.drift = (self.drift * 0.97 + self.dice.roll(-half, half) * 0.42).clamp(-half, half);
                        }
                        there + self.drift
                    }
                };
                self.last = self.last.max(there).max(self.free);
            }
            self.last
        }
    }

    #[derive(Clone, Copy)]
    enum Event {
        /// The line is another from now on.
        Route(Line),
        /// A program over there writes so many bytes.
        Writes(usize),
        Press,
        Pressed(f64),
        Echo(f64),
        Output(usize),
        Credit(usize),
        Mark(u32),
        Ack(u32),
    }

    /// A Terminal whose program writes, and one in which keys are pressed, over
    /// one Bridge. It has a clock of its own, and nothing here waits.
    struct Run {
        base: Instant,
        flight: Flight,
        down: Way,
        up: Way,
        order: BinaryHeap<Reverse<(u64, usize)>>,
        events: Vec<Event>,
        /// When so many bytes came.
        output: Vec<(f64, usize)>,
        /// When a key was pressed, and how long until its echo was there.
        keys: Vec<(f64, f64)>,
        /// When a program wrote something, and how old it was when all of it
        /// was there.
        ages: Vec<(f64, f64)>,
    }
    impl Run {
        fn at(&mut self, ms: f64, event: Event) {
            self.order.push(Reverse(((ms * 1e3) as u64, self.events.len())));
            self.events.push(event);
        }
        fn clock(&self, ms: f64) -> Instant {
            self.base + Duration::from_secs_f64(ms / 1e3)
        }
        fn send(&mut self, now: f64, bytes: usize, event: Event) {
            let mark = self.flight.sent(bytes, self.clock(now));
            let there = self.down.carry(now, bytes + 60);
            self.at(there, event);
            if let Some(mark) = mark {
                self.at(there, Event::Mark(mark));
            }
        }
        /// As planned, by seconds, until this second.
        fn new(line: Line, seed: u64, plan: &[(f64, Event)], until: f64) -> Self {
            let base = Instant::now();
            let (down, up) = (Way::new(line, seed), Way::new(line, seed + 77));
            let mut run = Self {
                base,
                flight: Flight::new(base),
                down,
                up,
                order: BinaryHeap::new(),
                events: vec![],
                output: vec![],
                keys: vec![],
                ages: vec![],
            };
            for &(at, event) in plan {
                run.at(at * 1e3, event);
            }
            run.at(100., Event::Press);
            let mut dice = Dice(seed * 31 + 5);
            let (mut echoes, mut written) = (VecDeque::new(), VecDeque::new());
            let (mut all, mut gone, mut there, mut credit) = (0, 0, 0, WINDOW);
            while let Some(Reverse((micros, n))) = run.order.pop() {
                let now = micros as f64 / 1e3;
                if now > until * 1e3 {
                    break;
                }
                match run.events[n] {
                    Event::Route(line) => (run.down.line, run.up.line) = (line, line),
                    Event::Writes(bytes) => {
                        all += bytes;
                        written.push_back((all, now));
                    }
                    Event::Press => {
                        let there = run.up.carry(now, 90);
                        run.at(there, Event::Pressed(now));
                        run.at(now + dice.roll(20., 80.), Event::Press);
                    }
                    Event::Pressed(at) => echoes.push_back(at),
                    Event::Echo(at) => run.keys.push((at, now - at)),
                    Event::Output(bytes) => {
                        run.output.push((now, bytes));
                        let before = there / (WINDOW / 8);
                        there += bytes;
                        while let Some((_, at)) = written.pop_front_if(|(end, _)| *end <= there) {
                            run.ages.push((at, now - at));
                        }
                        if there / (WINDOW / 8) > before {
                            let there = run.up.carry(now, 60);
                            run.at(there, Event::Credit(WINDOW / 8));
                        }
                    }
                    Event::Credit(bytes) => credit += bytes,
                    Event::Mark(serial) => {
                        let there = run.up.carry(now, 60);
                        run.at(there, Event::Ack(serial));
                    }
                    Event::Ack(serial) => run.flight.ack(serial, run.clock(now)).unwrap(),
                }
                // As the loop does it: all that came at once is read, and then
                // goes from each a quantum, in turn.
                if run.order.peek().is_some_and(|Reverse((next, _))| *next == micros) {
                    continue;
                }
                loop {
                    let echo = if run.flight.blocked(false) { None } else { echoes.pop_front() };
                    if let Some(at) = echo {
                        run.send(now, 70, Event::Echo(at));
                    }
                    let bytes = if run.flight.blocked(true) { 0 } else { run.flight.quantum().min(all - gone).min(credit) };
                    if bytes > 0 {
                        (gone, credit) = (gone + bytes, credit - bytes);
                        run.send(now, bytes, Event::Output(bytes));
                    }
                    if echo.is_none() && bytes == 0 {
                        break;
                    }
                }
            }
            run
        }
        /// KB a second, between these seconds.
        fn rate(&self, from: f64, to: f64) -> f64 {
            let came = self.output.iter().filter(|(at, _)| (from * 1e3..to * 1e3).contains(at));
            came.map(|(_, bytes)| *bytes as f64).sum::<f64>() / 1024. / (to - from)
        }
    }

    /// The longest but one in twenty, of what began between these seconds.
    fn longest(times: &[(f64, f64)], from: f64, to: f64) -> f64 {
        let began = times.iter().filter(|(at, _)| (from * 1e3..to * 1e3).contains(at));
        let mut long: Vec<f64> = began.map(|(_, long)| *long).collect();
        long.sort_by(f64::total_cmp);
        long[long.len() * 19 / 20]
    }

    const FLOOD: Event = Event::Writes(1 << 40);
    const KINDS: [Uneven; 4] = [Uneven::Each, Uneven::Sleeps, Uneven::Stops, Uneven::Walks];

    fn runs(line: Line, plan: &[(f64, Event)], until: f64) -> Vec<Run> {
        (1..=5).map(|seed| Run::new(line, seed, plan, until)).collect()
    }
    fn mean(runs: &[Run], of: impl Fn(&Run) -> f64) -> f64 {
        runs.iter().map(of).sum::<f64>() / runs.len() as f64
    }

    #[test]
    fn an_uneven_line_is_not_taken_for_a_full_one() {
        for (around, spread) in [(60., 20.), (120., 60.), (40., 40.), (250., 80.)] {
            for uneven in KINDS {
                let line = Line(around, spread, 1024., uneven);
                let runs = runs(line, &[(2., FLOOD)], 14.);
                let rate = mean(&runs, |run| run.rate(2., 14.));
                let least = if let Uneven::Sleeps = uneven { 0.45 } else { 0.6 };
                assert!(rate > least * 1024., "{line:?}: {rate:.0} KB/s");
                assert!(runs.iter().all(|run| run.rate(2., 14.) > 300.), "{line:?}");
            }
        }
    }

    #[test]
    fn what_a_program_draws_is_there_as_soon_as_an_uneven_line_lets_it() {
        // A finger flicks four times, and the program draws 2.5 KB for each of
        // sixty frames a second. What the pause between asks of the line no
        // frame may wait for.
        let frames = |flick: u8| (0..72).map(move |n| (2. + f64::from(flick) * 7. + f64::from(n) / 60., Event::Writes(2560)));
        let plan: Vec<_> = (0..4).flat_map(frames).collect();
        for (around, spread) in [(60., 20.), (120., 60.), (40., 40.), (250., 80.)] {
            for uneven in KINDS {
                let line = Line(around, spread, 1024., uneven);
                for run in runs(line, &plan, 40.) {
                    let late = longest(&run.ages, 0., 40.) - (around + spread) / 2.;
                    let most = run.ages.iter().fold(0., |most, (_, age)| age.max(most)) - (around + spread) / 2.;
                    assert!(run.ages.len() == 4 * 72 && late < 100. && most < 200., "{line:?}: {late:.0} {most:.0} ms");
                }
            }
        }
    }

    #[test]
    fn on_a_narrow_line_a_key_waits_for_little_of_a_flood() {
        for (rate, waits) in [(30., [250.; 3]), (100., [80., 110., 180.]), (300., [80., 110., 180.])] {
            for (around, spread, waits) in [(20., 0., waits[0]), (60., 0., waits[0]), (120., 0., waits[0]), (60., 20., waits[0]), (120., 60., waits[1]), (250., 80., waits[2])] {
                for uneven in if spread == 0. { &KINDS[..1] } else { &KINDS } {
                    let line = Line(around, spread, rate, *uneven);
                    let runs = runs(line, &[(20., FLOOD)], 40.);
                    let later = mean(&runs, |run| longest(&run.keys, 25., 39.) - longest(&run.keys, 0., 20.));
                    let carried = mean(&runs, |run| run.rate(22., 40.));
                    assert!(later < waits && carried > 0.7 * rate, "{line:?}: {later:.0} ms, {carried:.0} KB/s");
                }
            }
        }
    }

    #[test]
    fn a_quick_even_line_is_filled_and_keys_stay_ahead() {
        for (around, mbit) in [(2., 1000.), (2., 200.), (5., 20.), (20., 50.), (80., 100.), (40., 60.), (80., 400.)] {
            let line = even(around, mbit);
            let run = Run::new(line, 1, &[(1., FLOOD)], 7.);
            // No more than a window goes in the time there and back.
            let most = line.2.min(1024. / (around / 1e3));
            let later = longest(&run.keys, 2., 6.8) - longest(&run.keys, 0., 1.);
            assert!(run.rate(2., 7.) > 0.9 * most && later < 20., "{line:?}: {:.0} of {most:.0} KB/s, {later:.0} ms", run.rate(2., 7.));
        }
    }

    #[test]
    fn a_long_fast_path_can_fill_its_pipe_without_filling_a_slow_path_with_old_output() {
        let plan = [(1., FLOOD), (7., Event::Route(Line(80., 0., 100., Uneven::Each))), (27., Event::Route(even(2., 200.)))];
        let limit = |until| Run::new(even(80., 400.), 1, &plan, until).flight.limit;
        assert_eq!(limit(7.), WINDOW);
        assert!(limit(27.) <= CHUNK);
        assert!(limit(29.) > CHUNK);
    }

    #[test]
    fn another_route_is_learned_in_the_middle_of_a_flood() {
        // The socket remains open as the same Terminal moves from Wi-Fi to a
        // mobile network and back.
        let mobile = |rate| Line(120., 60., rate, Uneven::Each);
        for (before, after) in [
            (even(8., 50.), even(115., 20.)),
            (even(8., 50.), even(80., 50.)),
            (even(80., 50.), even(8., 50.)),
            (even(40., 60.), even(40., 5.)),
            (even(8., 50.), even(8., 2.)),
            (even(8., 50.), mobile(2400.)),
            (mobile(2400.), even(8., 50.)),
            (mobile(2400.), mobile(100.)),
            (mobile(100.), mobile(2400.)),
        ] {
            let alone = mean(&runs(after, &[], 20.), |run| longest(&run.keys, 0., 20.));
            let runs = runs(before, &[(1., FLOOD), (3., Event::Route(after))], 40.);
            let rate = mean(&runs, |run| run.rate(6., 40.));
            let later = mean(&runs, |run| longest(&run.keys, 18., 39.)) - alone;
            assert!(rate > 0.8 * after.2 && later < 100., "{before:?}, then {after:?}: {rate:.0} KB/s, {later:.0} ms");
        }
    }

    #[test]
    fn a_route_that_gets_much_shorter_in_a_flood_leaves_no_queue_of_the_long_one() {
        let short = even(8., 50.);
        let alone = mean(&runs(short, &[], 20.), |run| longest(&run.keys, 0., 20.));
        for before in [even(80., 50.), Line(120., 60., 2400., Uneven::Each)] {
            let runs = runs(before, &[(2., FLOOD), (2.25, Event::Route(short))], 6.);
            let later = mean(&runs, |run| longest(&run.keys, 2.25, 5.25)) - alone;
            assert!(later < 50., "{before:?}: {later:.0} ms");
        }
    }

    #[test]
    fn a_stop_now_and_then_does_not_make_a_short_line_a_long_one() {
        let runs = runs(Line(8., 180., 1024., Uneven::Stops), &[(20., FLOOD)], 60.);
        assert!(runs.iter().all(|run| run.flight.floor < Duration::from_millis(40)));
        let later = mean(&runs, |run| longest(&run.keys, 25., 59.) - longest(&run.keys, 0., 20.));
        assert!(later < 30., "{later:.0} ms");
    }

    #[test]
    fn a_line_that_stood_still_is_not_a_long_one_after() {
        let line = Line(60., 0., 100., Uneven::Each);
        // What is typed within that second is there after eight.
        let stop = [(10., Event::Route(Line(16000., 0., 100., Uneven::Each))), (11., Event::Route(line)), (20., FLOOD)];
        let runs = runs(line, &stop, 30.);
        let later = mean(&runs, |run| longest(&run.keys, 21., 29.) - longest(&run.keys, 0., 9.));
        assert!(later < 80., "{later:.0} ms");
    }

    /// Everything that may go goes, and all of it is answered after so long.
    /// How much that was.
    fn round(link: &mut Flight, now: &mut Instant, ms: u64) -> usize {
        let mut serials = vec![];
        while !link.full() {
            serials.extend(link.sent(link.quantum(), *now));
        }
        let gone = link.outstanding;
        *now += Duration::from_millis(ms);
        for serial in serials {
            link.ack(serial, *now).unwrap();
        }
        gone
    }

    #[test]
    fn a_cut_takes_a_whole_marker_away_or_it_asks_nothing() {
        // Else the answers are as late as before, that is taken for the line's
        // own, and on a narrow line a queue grows with each cut.
        for limit in 3..40 {
            let mut now = Instant::now();
            let mut link = Flight::new(now);
            round(&mut link, &mut now, 60);
            link.limit = limit * BATCH;
            let before = round(&mut link, &mut now, 60);
            link.limit = limit * BATCH;
            link.cut(Duration::from_millis(70), now);
            let after = round(&mut link, &mut now, 60);
            assert!(after < before, "{before}, then {after}");
        }
    }

    #[test]
    fn a_cut_asks_whether_it_was_a_queue_and_believes_the_answer() {
        let mut now = Instant::now();
        let mut link = Flight::new(now);
        round(&mut link, &mut now, 20);
        let before = link.limit;
        assert!(before > CHUNK);
        // Ten times as late: one answer is enough, and the others of the same
        // burst are not ten more.
        round(&mut link, &mut now, 200);
        assert!(link.limit <= before / 8 && link.limit >= MIN_FLIGHT);
        // As late with a tenth on its way: the line is so by itself, and has at
        // once what it had, and more.
        round(&mut link, &mut now, 200);
        assert!(link.limit > before);
        assert_eq!(link.own, Duration::from_millis(200));
        // As much sooner as it is less: that was a queue, and what the line
        // carried in the time it takes by itself is enough.
        round(&mut link, &mut now, 900);
        assert!(link.limit < before / 2);
        round(&mut link, &mut now, 200);
        assert!(link.limit < before / 2);
    }

    #[test]
    fn sparse_typing_says_how_late_a_line_is_but_not_what_it_carries() {
        let mut now = Instant::now();
        let mut link = Flight::new(now);
        for ms in [8, 115, 8, 240, 8, 30] {
            let serial = loop {
                if let Some(serial) = link.sent(90, now) {
                    break serial;
                }
            };
            now += Duration::from_millis(ms);
            link.ack(serial, now).unwrap();
            assert_eq!(link.limit, CHUNK);
        }
        assert_eq!(link.floor, Duration::from_millis(8));
        assert!(link.own > link.floor);
    }

    #[test]
    fn a_small_serialization_cost_does_not_pin_a_long_path_to_the_minimum() {
        let mut now = Instant::now();
        let mut link = Flight::new(now);
        round(&mut link, &mut now, 40);
        link.limit = MIN_FLIGHT;
        for _ in 0..24 {
            round(&mut link, &mut now, 44);
        }
        assert_eq!(link.floor, Duration::from_millis(40));
        assert!(link.limit > 16 * 1024);
    }

    #[test]
    fn the_smallest_window_still_allows_input_before_bulk_resumes() {
        let now = Instant::now();
        let mut link = Flight::new(now);
        link.limit = MIN_FLIGHT;
        let mut serials = vec![];
        while !link.full() {
            assert_eq!(link.quantum(), 1024);
            if let Some(serial) = link.sent(link.quantum(), now) {
                serials.push(serial);
            }
        }
        assert!(serials.len() >= 2);
        assert_eq!(link.outstanding, MIN_FLIGHT);
        assert!(link.blocked(true));
        assert!(!link.blocked(false));
        assert!(link.sent(1, now).is_none());
        for serial in serials {
            link.ack(serial, now).unwrap();
        }
        assert_eq!(link.outstanding, 0);
        assert_eq!(link.bytes, 1);
        assert!(!link.blocked(true));
    }

    #[test]
    fn a_slow_transport_has_bounded_batches_and_a_separate_interactive_reserve() {
        let now = Instant::now();
        let mut link = Flight::new(now);
        let first = link.sent(link.limit / 2, now).unwrap();
        let second = link.sent(link.limit / 2, now).unwrap();
        assert!(link.blocked(true));
        assert!(!link.blocked(false));
        for _ in 0..RESERVE / 1024 {
            assert_eq!(link.quantum(), 1024);
            assert!(link.sent(1024, now).is_none());
        }
        assert!(link.blocked(false));
        link.ack(first, now).unwrap();
        assert!(!link.blocked(true));
        assert!(link.ack(second + 1, now).is_err());
    }
}
