//! A message that waits in the queue of a Claude Code in its Terminal comes
//! back to the chat that sent it (0.55), as Up gives it back to a person
//! there: pressed in an empty prompt it takes all that waits into that, which
//! the transcript tells (`popAll`), and Moonship's mod takes it out of there.
//! What waited beside it waits in the chat then. Where nothing waited any more
//! Up brings what was sent last, and that goes out of the prompt the same way.
//!
//! One that is on its way through the prompt goes out of that again before
//! Return is pressed, where the mod wrote it there; else it comes out of the
//! queue as soon as it stands in it. Esc waits for each: among words in the
//! prompt it stops nothing, and with a queue it only sends that.
use super::typed::UP;
use super::*;

/// How long the transcript may take to tell it, and how often it is read.
const TELLS: Duration = Duration::from_secs(1);
const LOOK: Duration = Duration::from_millis(40);
/// How long the mod may take.
const ANSWERS: Duration = Duration::from_secs(2);
/// How long one that left the prompt may take to stand in the queue, and the
/// turn it begins to be told of.
const COMES: Duration = Duration::from_millis(1500);

const BY_HAND: &str = "Take it back in the Terminal: press ↑ there.";
const TYPED: &str = "Something is typed in the Terminal’s own prompt. Take the message back there with ↑.";
const OTHERS: &str = "What was typed in the Terminal waits with it. Take it back there with ↑.";

#[derive(Debug, Clone, Copy)]
enum Step {
    /// Up was pressed: until when the transcript is to tell of it.
    Up(Instant),
    /// The mod looks what stands in the prompt, or takes that out.
    Reads(u64),
    Takes(u64),
}

#[derive(Debug, Default)]
pub(super) struct Recalls {
    wanted: Vec<String>,
    step: Option<Step>,
    at: Option<Instant>,
    /// Those on their way through the prompt as they were asked for, and since
    /// when nothing of the chat's stands in that any more.
    coming: Vec<String>,
    since: Option<Instant>,
    /// Esc is pressed once they are out.
    stops: bool,
}

impl Recalls {
    fn busy(&self) -> bool {
        self.step.is_some()
    }

    /// Whether what goes through the prompt waits for them.
    pub(super) fn holds(&self) -> bool {
        self.busy() || !self.coming.is_empty() || self.stops
    }

    pub(super) fn wake(&self) -> Option<Instant> {
        self.at.filter(|_| self.holds())
    }
}

impl Follow {
    /// Whether words of the chat's stand in the prompt there, or are being
    /// written into it.
    fn in_the_prompt(&self) -> bool {
        self.out.front().is_some_and(|out| out.fill.done || !matches!(out.step, super::Step::Waits | super::Step::Looks))
    }

    /// Whether Esc waits, and is pressed later.
    pub(super) fn esc_waits(&mut self) -> bool {
        let waits = self.recalls.busy() || !self.recalls.coming.is_empty() || self.in_the_prompt();
        if waits {
            self.recalls.stops = true;
            self.recalls.at.get_or_insert_with(|| Instant::now() + LOOK);
        }
        waits
    }

    /// Takes message `id` back, wherever it is there.
    pub(super) fn takes_back(&mut self, id: &str) -> Withdrawn {
        let goes = self.out.iter().any(|out| out.id == id) || self.unheard.iter().any(|(one, _)| one == id);
        if !goes || self.reader.waits_alone(id).is_some() {
            return self.recalls(id);
        }
        if !self.recalls.coming.iter().any(|one| one == id) {
            self.recalls.coming.push(id.to_owned());
        }
        self.recalls.at.get_or_insert_with(|| Instant::now() + LOOK);
        Withdrawn::Asked
    }

    /// The message being typed, which the mod wrote there and which was not
    /// sent yet, where it was taken back meanwhile: it goes out of the prompt
    /// again.
    pub(super) fn never_goes(&mut self, now: Instant) {
        let there = self.out.front().filter(|out| out.fill.done && out.step == super::Step::Pastes);
        let Some(at) = there.and_then(|out| self.recalls.coming.iter().position(|id| *id == out.id)) else { return };
        let id = self.recalls.coming.remove(at);
        self.events.push(Event::Unread(id));
        self.next_out(now);
    }

    /// Those that were on their way: they stand in the queue by now, or were
    /// read. Esc after the last of them.
    fn come(&mut self, now: Instant) {
        self.recalls.at = self.recalls.holds().then(|| now + LOOK);
        if self.recalls.at.is_none() || self.in_the_prompt() {
            self.recalls.since = None;
            return;
        }
        let late = now >= *self.recalls.since.get_or_insert(now) + COMES;
        self.grow();
        for id in std::mem::take(&mut self.recalls.coming) {
            let waits = self.reader.waits_alone(&id).is_some();
            if !waits && !late && !self.reader.has(&id) {
                self.recalls.coming.push(id);
            } else if !waits || self.recalls(&id) != Withdrawn::Asked {
                self.events.push(Event::Kept(id));
            }
        }
        // One that began a turn did so right now: Esc is for that.
        if self.recalls.stops && !self.recalls.busy() && self.recalls.coming.is_empty() && (late || self.works()) {
            (self.recalls.stops, self.recalls.since) = (false, None);
            let _ = self.stop(false);
        }
    }

    /// Takes message `id` back, which waits in the queue there.
    fn recalls(&mut self, id: &str) -> Withdrawn {
        match self.reader.waits_alone(id) {
            None => return Withdrawn::No,
            // It comes with the one that is on its way.
            Some(_) if self.recalls.busy() => {
                self.recalls.wanted.push(id.to_owned());
                return Withdrawn::Asked;
            }
            Some(false) => return Withdrawn::Not(OTHERS),
            Some(true) => {}
        }
        if !self.line.can("prompt") {
            return Withdrawn::Not(BY_HAND);
        }
        if self.listed() || self.told.status == "blocked" || self.chosen.busy() || self.going.is_some() || self.in_the_prompt() {
            return Withdrawn::Not(ELSEWHERE);
        }
        let there = self.alone();
        self.alone = false;
        let empty = there.is_ok() && self.screen().ok().and_then(|screen| prompt::prompt(&screen)).is_some_and(|shown| shown.draft.trim().is_empty());
        if !empty || self.write(UP).is_err() {
            self.watch.let_go();
            return Withdrawn::Not(TYPED);
        }
        let now = Instant::now();
        self.reader.recalls = true;
        (self.recalls.wanted, self.recalls.step, self.recalls.at) = (vec![id.to_owned()], Some(Step::Up(now + TELLS)), Some(now + LOOK));
        Withdrawn::Asked
    }

    /// What is taken back, a step on.
    pub(super) fn recalling(&mut self, now: Instant) {
        if self.recalls.at.is_none_or(|at| now < at) {
            return;
        }
        match self.recalls.step {
            Some(Step::Up(until)) => {
                self.grow();
                if self.reader.recalls && now < until {
                    self.recalls.at = Some(now + LOOK);
                    return;
                }
                self.reader.recalls = false;
                self.asks_of_prompt(J::obj().with("do", "prompt"), Step::Reads);
            }
            Some(Step::Reads(_) | Step::Takes(_)) => self.recalled(),
            None => self.come(now),
        }
    }

    fn asks_of_prompt(&mut self, what: J, step: fn(u64) -> Step) {
        match self.line.ask(what, ANSWERS) {
            Some(n) => (self.recalls.step, self.recalls.at) = (Some(step(n)), Some(Instant::now() + ANSWERS)),
            None => self.recalled(),
        }
    }

    /// The mod answered what it was asked with `n`: whether that was for this.
    pub(super) fn recall_said(&mut self, n: u64, said: &Result<J, String>) -> bool {
        match self.recalls.step {
            Some(Step::Reads(asked)) if asked == n => match said.as_ref().ok().and_then(|said| said.str("text")).filter(|text| !text.is_empty()) {
                // The gate is shut: nobody typed anything since.
                Some(text) => self.asks_of_prompt(J::obj().with("do", "prompt").with("takes", text), Step::Takes),
                None => self.recalled(),
            },
            Some(Step::Takes(asked)) if asked == n => self.recalled(),
            _ => return false,
        }
        true
    }

    /// It is over: one that did not come back was read right before.
    pub(super) fn recalled(&mut self) {
        if self.recalls.step.take().is_none() {
            return;
        }
        self.reader.recalls = false;
        self.watch.let_go();
        self.look_at_prompt(Instant::now());
        self.events.extend(std::mem::take(&mut self.recalls.wanted).into_iter().map(Event::Kept));
        self.come(Instant::now());
    }
}
