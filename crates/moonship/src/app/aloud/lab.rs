//! A voice that makes no sound, for tests and labs: `MOONSHIP_ALOUD` says how
//! many milliseconds it is at a word, `120`, that it tells no words, `120
//! sentences`, or that it cannot read, `fails`; `none` that the computer has
//! no voice.
use super::{Sentence, Told, Voice};
use crate::chat::aloud::word_at;
use desktop::window::Waker;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub(super) struct Lab {
    each: Duration,
    words: bool,
    fails: bool,
    waker: Waker,
    /// What it will tell, and how long after it was asked to say it.
    tells: VecDeque<(Duration, Told)>,
    asked: Option<Instant>,
    /// When it wakes the window next.
    wakes: Option<Duration>,
}

impl Lab {
    pub fn new(how: &str, waker: &Waker) -> Option<Lab> {
        if how == "none" {
            return None;
        }
        let (each, words) = how.split_once(' ').map_or((how, true), |(each, how)| (each, how != "sentences"));
        Some(Lab { each: Duration::from_millis(each.parse().unwrap_or(100)), words, fails: how == "fails", waker: waker.clone(), tells: VecDeque::new(), asked: None, wakes: None })
    }
}

impl Voice for Lab {
    fn say(&mut self, all: Vec<Sentence>, speed: f64) {
        self.tells.clear();
        (self.asked, self.wakes) = (Some(Instant::now()), None);
        self.waker.wake();
        if self.fails {
            self.tells.extend(all.first().map(|first| (Duration::ZERO, Told::Failed(first.n, "it has no voice".into()))));
            return;
        }
        let each = self.each.div_f64(speed);
        let mut at = Duration::ZERO;
        for sentence in all {
            self.tells.push_back((at, Told::Began(sentence.n)));
            let mut from = 0;
            while from < sentence.text.trim_end().len() {
                let word = word_at(&sentence.text, from);
                from = word.end;
                if self.words {
                    self.tells.push_back((at, Told::Word(sentence.n, word)));
                }
                at += each;
            }
            self.tells.push_back((at, Told::Said(sentence.n)));
        }
    }

    fn stop(&mut self) {
        self.tells.clear();
        self.asked = None;
    }

    fn told(&mut self, now: Instant) -> Vec<Told> {
        let Some(asked) = self.asked else { return vec![] };
        let past = now.saturating_duration_since(asked);
        let due = self.tells.iter().take_while(|(at, _)| *at <= past).count();
        let told = self.tells.drain(..due).map(|(_, told)| told).collect();
        if let Some((at, _)) = self.tells.front().filter(|(at, _)| self.wakes != Some(*at)) {
            self.wakes = Some(*at);
            self.waker.wake_after(*at - past);
        }
        told
    }

    fn words(&self) -> bool {
        self.words
    }
}
