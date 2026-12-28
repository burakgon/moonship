//! An answer read aloud (0.52), by the voices this computer has: nothing of
//! it is sent anywhere. One is read at a time in all of Moonship, sentence by
//! sentence, each by a voice of its language. A system's voices are a
//! [`Voice`]: they are given what is left to say, and tell which sentence they
//! say, and which word where they can. What is lit, where it goes on after a
//! pause, at another speed or from a word that was pressed, and when all is
//! read, is known here.
//!
//! The rules of pausing, of another speed and of a press on a word are those
//! of T3 Code's `readAloud.ts`, under the MIT License: see LICENSE-T3CODE.

mod lab;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
pub mod sign;

use crate::app::connection::Connection;
use crate::chat::aloud::{Folds, Part, Speech, speech};
use desktop::window::Waker;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The speeds it reads at, one of which is as people talk.
pub const SPEEDS: [f64; 4] = [0.75, 1., 1.25, 1.5];

/// How long a voice may take before that is said, and before it is given up.
const PREPARES: Duration = Duration::from_secs(1);
const GIVEN_UP: Duration = Duration::from_secs(12);

/// A sentence for a voice, under a number no other has: what is told of one
/// that was given before is told of it alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    pub n: u64,
    pub text: String,
    /// As `tr`; none where nothing tells.
    pub language: Option<&'static str>,
}

/// What a voice tells of the sentences it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    Began(u64),
    /// It says these letters of it now.
    Word(u64, Range<usize>),
    Said(u64),
    /// Something else on this computer made it stop: only Linux has one
    /// speech service for all programs.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Stopped(u64),
    /// It cannot read what it was given with this one, and why.
    Failed(u64, String),
}

/// The voices of a system. They wake the window once there is something to
/// tell.
trait Voice {
    /// Says `all`, one after the other, in place of what is being said and of
    /// what waits.
    fn say(&mut self, all: Vec<Sentence>, speed: f64);
    /// Says no more, at once.
    fn stop(&mut self);
    /// What there was to tell since this was asked last, in its order.
    fn told(&mut self, now: Instant) -> Vec<Told>;
    /// Whether it tells the words it says.
    fn words(&self) -> bool {
        true
    }
}

/// The voices there are to read with: none where this computer has none.
fn voices(waker: &Waker) -> Option<Box<dyn Voice>> {
    if let Some(how) = std::env::var_os("MOONSHIP_ALOUD") {
        return Some(Box::new(lab::Lab::new(how.to_str()?, waker)?));
    }
    #[cfg(target_os = "macos")]
    return Some(Box::new(mac::Mac::new(waker)));
    #[cfg(target_os = "linux")]
    return linux::voices(waker);
}

/// The answer that is read: an item of a chat.
#[derive(Clone)]
pub struct Of {
    pub route: Connection,
    pub chat: u32,
    pub item: String,
}

/// What of an answer is read now.
#[derive(Debug, Clone, PartialEq)]
pub struct Lit {
    pub item: String,
    /// The answer as it is read: its places are of this.
    pub answer: Rc<str>,
    pub block: Range<usize>,
    /// The word in it, or where the voice tells none the `sentence`; none
    /// where the block is said in words of its own, as code is.
    pub word: Option<Range<usize>>,
    pub sentence: bool,
}

/// What a chat shows of what is read in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub lit: Lit,
    /// What it does, for the bar over the field.
    pub says: &'static str,
    pub paused: bool,
    pub speed: f64,
    /// Which reading of this window it is: one that began anew is another.
    pub nth: u32,
}

/// An answer to be read: its item, its words, and what of it that folds was
/// opened or shut.
pub struct Answer {
    pub item: String,
    pub words: String,
    pub folds: Folds,
}

/// Whether there is anything in `answer` to say, as it is folded.
pub fn says_anything(answer: &str, folds: &Folds) -> bool {
    !speech(answer, folds).is_empty()
}

/// A speed as it is shown.
pub fn named(speed: f64) -> String {
    format!("{speed}×")
}

struct Reading {
    of: Of,
    nth: u32,
    answer: Rc<str>,
    /// What of it is folded away is not said.
    folds: Folds,
    speech: Speech,
    /// The sentences the voice was given last, from where it was to begin.
    parts: Vec<Part>,
    /// Which of them it is at, and the word of it where that was told.
    at: usize,
    word: Option<Range<usize>>,
    /// The word lit last in the block: it stays lit while something is said
    /// that is only said.
    lit: Option<Range<usize>>,
    /// Since when the voice was to begin and did not.
    asked: Option<Instant>,
    paused: bool,
}

/// What a window reads aloud.
#[derive(Default)]
pub struct Aloud {
    waker: Waker,
    /// The voices, once they were looked for: whether there are any is known
    /// before one is asked to read.
    voice: Option<Option<Box<dyn Voice>>>,
    reading: Option<Reading>,
    speed: Option<f64>,
    round: u32,
    /// How many were read in this window.
    count: u32,
    failed: Option<String>,
}

impl Reading {
    /// Where in what is said it is.
    fn place(&self) -> usize {
        self.word.as_ref().map_or_else(|| self.parts.get(self.at).map_or(0, |part| part.said.start), |word| word.start)
    }

    /// The word it says is another now.
    fn light(&mut self) {
        let Some(word) = &self.word else { return };
        if let Some(written) = self.speech.written(word.clone()) {
            self.lit = Some(written);
        }
    }

    fn sentence(&self) -> Option<Range<usize>> {
        self.speech.written(self.parts.get(self.at)?.said.clone())
    }

    /// It is at `place` of what is said, with that left to say.
    fn stands_at(&mut self, place: usize) {
        self.parts = self.speech.parts(place);
        (self.at, self.word) = (0, None);
        // Another block has nothing lit of the one before.
        let block = self.parts.first().and_then(|part| self.speech.block_at(part.said.start)).map(|block| block.written.clone());
        self.lit.take_if(|lit| !block.is_some_and(|block| block.start <= lit.start && lit.end <= block.end));
    }

    /// Where in the answer what it is at was written.
    fn written(&self) -> Option<usize> {
        let word = self.word.clone().and_then(|word| self.speech.written(word)).or_else(|| self.lit.clone());
        word.or_else(|| self.sentence()).or_else(|| Some(self.speech.block_at(self.place())?.written.clone())).map(|written| written.start)
    }
}

impl Aloud {
    /// Looks for the voices of this computer once.
    pub fn begin(&mut self, waker: &Waker) {
        if self.voice.is_none() {
            self.waker = waker.clone();
            self.voice = Some(voices(waker));
        }
    }

    /// Whether this computer has a voice that can read.
    pub fn offered(&self) -> bool {
        matches!(self.voice, Some(Some(_)))
    }

    fn voice(&mut self) -> Option<&mut Box<dyn Voice>> {
        self.voice.as_mut()?.as_mut()
    }

    /// Reads `answer` from its beginning, in place of what is read. Whether
    /// there is anything in it to say.
    pub fn read(&mut self, of: Of, answer: &str, folds: Folds, now: Instant) -> bool {
        let speech = speech(answer, &folds);
        if speech.is_empty() || !self.offered() {
            return false;
        }
        self.count += 1;
        self.reading = Some(Reading { of, nth: self.count, answer: answer.into(), folds, speech, parts: vec![], at: 0, word: None, lit: None, asked: None, paused: false });
        self.failed = None;
        self.say(0, now);
        true
    }

    /// Has the voice say what is left from `place` of what is said on.
    fn say(&mut self, place: usize, now: Instant) {
        let (speed, round) = (self.speed(), self.round.wrapping_add(1));
        let Some(reading) = &mut self.reading else { return };
        reading.stands_at(place);
        if reading.parts.is_empty() {
            return self.stop();
        }
        (reading.paused, reading.asked) = (false, Some(now));
        self.round = round;
        let all = reading.parts.iter().zip(0u64..).map(|(part, k)| Sentence { n: u64::from(round) << 32 | k, text: reading.speech.text[part.said.clone()].to_owned(), language: part.language }).collect();
        if let Some(voice) = self.voice() {
            voice.say(all, speed);
        }
        self.waker.wake_after(PREPARES + Duration::from_millis(5));
        self.waker.wake_after(GIVEN_UP + Duration::from_millis(5));
    }

    /// The answer that is read, also while it is paused.
    pub fn of(&self) -> Option<&Of> {
        self.reading.as_ref().map(|reading| &reading.of)
    }

    /// Whether item `item` of the chat of `chat` is read: and paused.
    pub fn reads(&self, route: &Connection, chat: u32, item: &str) -> Option<bool> {
        let reading = self.reading.as_ref().filter(|reading| reading.of.chat == chat && reading.of.item == item && reading.of.route.same(route))?;
        Some(reading.paused)
    }

    pub fn paused(&self) -> bool {
        self.reading.as_ref().is_some_and(|reading| reading.paused)
    }

    /// Says no more, and goes on from there once it is asked to.
    pub fn pause(&mut self) {
        let Some(reading) = self.reading.as_mut().filter(|reading| !reading.paused) else { return };
        (reading.paused, reading.asked) = (true, None);
        // What was on its way of it is not of what it says next.
        self.round = self.round.wrapping_add(1);
        if let Some(voice) = self.voice() {
            voice.stop();
        }
    }

    /// Pauses, or goes on from the word it was at.
    pub fn toggle(&mut self, now: Instant) {
        match self.reading.as_ref().map(|reading| (reading.paused, reading.place())) {
            Some((true, place)) => self.say(place, now),
            Some((false, _)) => self.pause(),
            None => {}
        }
    }

    pub fn stop(&mut self) {
        if self.reading.take().is_some() {
            self.round = self.round.wrapping_add(1);
            if let Some(voice) = self.voice() {
                voice.stop();
            }
        }
    }

    pub fn speed(&self) -> f64 {
        self.speed.unwrap_or(1.)
    }

    /// Reads at another speed: what is said now from its word on; what is
    /// paused stays so.
    pub fn set_speed(&mut self, speed: f64, now: Instant) {
        if self.speed() == speed {
            return;
        }
        self.speed = Some(speed);
        if let Some(reading) = self.reading.as_ref().filter(|reading| !reading.paused) {
            let place = reading.place();
            self.say(place, now);
        }
    }

    /// Goes on from the word that is written at `at` of the answer, or the
    /// next one, also where it was paused: a press on it asks for that. After
    /// all that is said there is nothing to go on from.
    pub fn read_from(&mut self, at: usize, now: Instant) {
        if let Some(place) = self.reading.as_ref().and_then(|reading| reading.speech.said_from(at)) {
            self.say(place, now);
        }
    }

    /// What is opened of the answer is read once it comes to that, and what is
    /// shut is not: it goes on from the word it is at, or after what is shut
    /// now with that in it. Its voice hears of it only where what is left to
    /// say is another.
    pub fn fold(&mut self, folds: &Folds, now: Instant) {
        let Some(reading) = self.reading.as_mut().filter(|reading| reading.folds != *folds) else { return };
        let (was, at) = (reading.place(), reading.written());
        let before = std::mem::replace(&mut reading.speech, speech(&reading.answer, folds));
        reading.folds = folds.clone();
        let Some(place) = at.and_then(|at| reading.speech.said_from(at)) else { return self.stop() };
        if before.text[was..] == reading.speech.text[place..] {
            let moved = |said: &Range<usize>| (said.start + place).saturating_sub(was)..(said.end + place).saturating_sub(was);
            reading.parts.iter_mut().for_each(|part| part.said = moved(&part.said));
            reading.word = reading.word.as_ref().map(moved);
        } else if reading.paused {
            reading.stands_at(place);
        } else {
            self.say(place, now);
        }
    }

    /// Takes what the voice told; whether anything is another way now.
    pub fn wake(&mut self, now: Instant) -> bool {
        let Some(told) = self.voice().map(|voice| voice.told(now)) else { return false };
        let mut changed = false;
        for told in told {
            changed |= self.told(told);
        }
        let Some(asked) = self.reading.as_ref().and_then(|reading| reading.asked) else { return changed };
        let late = now.saturating_duration_since(asked);
        if late >= GIVEN_UP {
            self.stop();
            self.failed = Some("no voice of this computer began to read".into());
        }
        changed || late >= PREPARES
    }

    /// Takes one thing the voice told: nothing, where it is of a sentence
    /// that was given before those it says now.
    fn told(&mut self, told: Told) -> bool {
        let round = u64::from(self.round);
        let Some(reading) = &mut self.reading else { return false };
        let count = reading.parts.len();
        let number = |n: u64| usize::try_from(n & 0xffff_ffff).ok().filter(|k| n >> 32 == round && *k < count);
        match told {
            Told::Began(n) => {
                let Some(k) = number(n) else { return false };
                let block = |k: usize| reading.speech.block_at(reading.parts[k].said.start).map(|block| block.said.start);
                if k > 0 && block(k) != block(k - 1) {
                    reading.lit = None;
                }
                (reading.at, reading.word, reading.asked) = (k, None, None);
            }
            Told::Word(n, said) => {
                let Some(k) = number(n) else { return false };
                let part = reading.parts[k].said.clone();
                let word = part.start + said.start..(part.start + said.end).min(part.end);
                if reading.speech.text.get(word.clone()).is_none_or(str::is_empty) {
                    return false;
                }
                (reading.at, reading.word, reading.asked) = (k, Some(word), None);
                reading.light();
            }
            Told::Said(n) => {
                if number(n).is_none_or(|k| k + 1 < count) {
                    return false;
                }
                self.reading = None;
            }
            Told::Stopped(n) => {
                if number(n).is_none() {
                    return false;
                }
                (reading.paused, reading.asked) = (true, None);
                self.round = self.round.wrapping_add(1);
            }
            Told::Failed(n, why) => {
                if number(n).is_none() {
                    return false;
                }
                self.reading = None;
                self.failed = Some(why);
            }
        }
        true
    }

    /// Why it reads no more, once.
    pub fn take_failed(&mut self) -> Option<String> {
        self.failed.take()
    }

    /// What it does, for the bar over the field.
    fn says(&self, now: Instant) -> &'static str {
        match &self.reading {
            Some(reading) if reading.paused => "Paused",
            Some(reading) if reading.asked.is_some_and(|asked| now.saturating_duration_since(asked) >= PREPARES) => "Preparing to read…",
            _ => "Reading aloud",
        }
    }

    /// The chat something is read of, and what it shows of that now.
    pub fn shown(&self, now: Instant) -> Option<(&Of, Shown)> {
        let reading = self.reading.as_ref()?;
        Some((&reading.of, Shown { lit: self.lit()?, says: self.says(now), paused: reading.paused, speed: self.speed(), nth: reading.nth }))
    }

    fn lit(&self) -> Option<Lit> {
        let reading = self.reading.as_ref()?;
        let block = reading.speech.block_at(reading.place())?.written.clone();
        let words = self.voice.as_ref().and_then(Option::as_ref).is_some_and(|voice| voice.words());
        let word = if words { reading.lit.clone() } else { reading.sentence() };
        let word = word.filter(|word| *word != block && block.start <= word.start && word.end <= block.end);
        Some(Lit { item: reading.of.item.clone(), answer: reading.answer.clone(), block, word, sentence: !words })
    }

    /// What is read of a chat that goes to another window goes with it, and
    /// goes on there from its word.
    pub fn part(&mut self, goes: impl Fn(&Connection, u32) -> bool) -> Option<Going> {
        let going = self.reading.take_if(|reading| goes(&reading.of.route, reading.of.chat))?;
        self.round = self.round.wrapping_add(1);
        if let Some(voice) = self.voice() {
            voice.stop();
        }
        Some(Going(going))
    }

    pub fn join(&mut self, going: Going, now: Instant) {
        let Going(mut reading) = going;
        let (paused, place) = (reading.paused, reading.place());
        self.count += 1;
        reading.nth = self.count;
        self.reading = Some(reading);
        if !paused {
            self.say(place, now);
        }
    }
}

/// What a window read of a chat that is another window's now.
pub struct Going(Reading);

#[cfg(test)]
mod tests;
