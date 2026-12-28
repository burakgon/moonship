//! The Mac's voices, on this Mac alone (`desktop::aloud`): of each language
//! the best its owner had brought, else the one the system has for it.
use super::{Sentence, Told, Voice};
use desktop::aloud::{self, Reader};
use desktop::window::Waker;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

/// The voices this Mac has: read beside the window, which waits for nothing.
type Known = Arc<Mutex<Option<Result<Vec<aloud::Voice>, String>>>>;

pub(super) struct Mac {
    waker: Waker,
    reader: Option<Reader>,
    known: Option<Known>,
    /// What it says, for what is told of it.
    says: Vec<Sentence>,
    /// It is to be said as soon as the voices are known, this fast.
    waits: Option<f64>,
    failed: Option<String>,
    /// It told a word of the sentence it says; and it was found to tell none.
    worded: bool,
    wordless: bool,
}

/// Where a language is spoken that its country is not told of.
const COUNTRIES: [&str; 16] = ["en-US", "tr-TR", "de-DE", "fr-FR", "es-ES", "it-IT", "pt-BR", "nl-NL", "zh-CN", "ja-JP", "ko-KR", "ar-001", "he-IL", "ru-RU", "uk-UA", "el-GR"];

/// The voice for `language`, as `tr`: the best its owner had brought, by its
/// own name; else the language as the system is asked for it, `tr-TR`, in the
/// owner's country where it has a voice from there.
fn voice_of<'v>(all: &'v [aloud::Voice], language: &str, owner: &str) -> (Option<&'v str>, Option<&'v str>) {
    let of = |voice: &&aloud::Voice| !voice.odd && voice.language.split('-').next() == Some(language);
    let home = |voice: &aloud::Voice| if voice.language == owner { 2 } else { u8::from(COUNTRIES.contains(&voice.language.as_str())) };
    let mut best: Option<&aloud::Voice> = None;
    for voice in all.iter().filter(of) {
        if best.is_none_or(|best| (voice.quality, home(voice)) > (best.quality, home(best))) {
            best = Some(voice);
        }
    }
    let Some(best) = best else { return (None, None) };
    let plain = all.iter().filter(of).fold(best, |first, voice| if home(voice) > home(first) { voice } else { first });
    (Some(best).filter(|best| best.quality > 1).map(|best| best.id.as_str()), Some(plain.language.as_str()))
}

/// The rate that is `speed` times as people talk: at 0.5 the voices talk so,
/// and above it a little more is much faster.
fn rate(speed: f64) -> f32 {
    (0.5 * if speed <= 1. { speed } else { 1. + (speed - 1.) / 3. }) as f32
}

/// A range in UTF-16 of `text`, in its bytes.
fn in_bytes(text: &str, at: usize, long: usize) -> Range<usize> {
    let mut units = 0;
    let mut place = |to: usize, from: usize| {
        text[from..].char_indices().find(|(_, c)| {
            let there = units >= to;
            if !there {
                units += c.len_utf16();
            }
            there
        }).map_or(text.len(), |(k, _)| from + k)
    };
    let from = place(at, 0);
    let to = place(at.saturating_add(long), from);
    from..to
}

impl Mac {
    pub fn new(waker: &Waker) -> Mac {
        Mac { waker: waker.clone(), reader: None, known: None, says: vec![], waits: None, failed: None, worded: false, wordless: false }
    }

    /// Begins to say what waits, once the voices are known.
    fn begin(&mut self) {
        let Some(speed) = self.waits else { return };
        let known = self.known.get_or_insert_with(|| {
            let known = Known::default();
            let (told, waker) = (known.clone(), self.waker.clone());
            let read = move || {
                let voices = aloud::voices();
                *told.lock().unwrap_or_else(PoisonError::into_inner) = Some(voices);
                waker.wake();
            };
            if std::thread::Builder::new().name("voices".into()).spawn(read).is_err() {
                *known.lock().unwrap_or_else(PoisonError::into_inner) = Some(Ok(vec![]));
            }
            known
        });
        let voices = match &*known.lock().unwrap_or_else(PoisonError::into_inner) {
            None => return,
            Some(Ok(voices)) => voices.clone(),
            Some(Err(why)) => {
                (self.failed, self.waits) = (Some(why.clone()), None);
                return;
            }
        };
        self.waits = None;
        let owner = desktop::locale().unwrap_or_default().split('@').next().unwrap_or_default().replace('_', "-");
        let said = (|| {
            let reader = match &mut self.reader {
                Some(reader) => reader,
                none => none.insert(Reader::new(self.waker.clone())?),
            };
            self.says.iter().try_for_each(|sentence| {
                let (voice, language) = sentence.language.map_or((None, None), |language| voice_of(&voices, language, &owner));
                reader.say(sentence.n, &sentence.text, voice, language, rate(speed))
            })
        })();
        self.failed = said.err();
    }

    /// What its reader tells, a word by where it is in the sentence. Some of
    /// a Mac's voices tell no words: that is known once they said a sentence.
    fn heard(&mut self, told: aloud::Told) -> Option<Told> {
        let of = |n: u64| self.says.iter().find(|sentence| sentence.n == n).map(|sentence| sentence.text.as_str());
        Some(match told {
            aloud::Told::Began(n) => {
                self.worded = false;
                Told::Began(n)
            }
            aloud::Told::Word(n, at, long) => {
                let word = in_bytes(of(n)?, at, long);
                (self.worded, self.wordless) = (true, false);
                Told::Word(n, word)
            }
            aloud::Told::Said(n) => {
                self.wordless |= !self.worded && of(n).is_some_and(|text| text.split_whitespace().nth(1).is_some());
                Told::Said(n)
            }
        })
    }
}

impl Voice for Mac {
    fn say(&mut self, all: Vec<Sentence>, speed: f64) {
        self.stop();
        (self.says, self.waits) = (all, Some(speed));
        self.begin();
        self.waker.wake();
    }

    fn stop(&mut self) {
        if let Some(reader) = &self.reader {
            reader.stop();
        }
        (self.waits, self.failed) = (None, None);
    }

    fn told(&mut self, _: Instant) -> Vec<Told> {
        self.begin();
        let told = self.reader.as_ref().map(Reader::told).unwrap_or_default();
        let mut told: Vec<Told> = told.into_iter().filter_map(|told| self.heard(told)).collect();
        told.extend(self.failed.take().zip(self.says.first()).map(|(why, first)| Told::Failed(first.n, why)));
        told
    }

    fn words(&self) -> bool {
        !self.wordless
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(id: &str, language: &str, quality: isize) -> aloud::Voice {
        aloud::Voice { id: id.into(), language: language.into(), quality, odd: id == "bells" }
    }

    /// The best voice its owner had brought reads its language; else the
    /// system's own of it, and of the owner's country where there is one.
    #[test]
    fn each_language_is_read_by_the_best_voice_this_mac_has_of_it() {
        let all = [voice("daniel", "en-GB", 1), voice("bells", "en-US", 3), voice("samantha", "en-US", 1), voice("yelda", "tr-TR", 1), voice("luciana", "pt-BR", 1), voice("joana", "pt-PT", 1)];
        assert_eq!(voice_of(&all, "tr", "tr-TR"), (None, Some("tr-TR")));
        assert_eq!(voice_of(&all, "en", "tr-TR"), (None, Some("en-US")));
        assert_eq!(voice_of(&all, "en", "en-GB"), (None, Some("en-GB")));
        assert_eq!(voice_of(&all, "pt", "pt-PT"), (None, Some("pt-PT")));
        assert_eq!(voice_of(&all, "ja", "ja-JP"), (None, None));
        let better = [&all[..], &[voice("serena", "en-GB", 2), voice("ava", "en-US", 3), voice("zoe", "en-US", 3)]].concat();
        assert_eq!(voice_of(&better, "en", "en-GB"), (Some("ava"), Some("en-GB")));
        assert_eq!(voice_of(&better[..7], "en", "en-US"), (Some("serena"), Some("en-US")));
    }

    #[test]
    fn a_word_told_in_utf_16_is_found_in_the_text() {
        let text = "Şimdi 🚀 biter.";
        for (at, long, word) in [(0, 5, "Şimdi"), (6, 2, "🚀"), (9, 6, "biter."), (9, 60, "biter."), (40, 2, "")] {
            assert_eq!(&text[in_bytes(text, at, long)], word, "{at}");
        }
    }

    /// A voice that said a sentence and told none of its words tells none:
    /// one of a single word says nothing of that.
    #[test]
    fn a_voice_that_tells_no_words_is_known_by_the_first_sentence_it_says() {
        let mut mac = Mac::new(&Waker::default());
        let sentence = |(n, text): (u64, &str)| Sentence { n, text: text.into(), language: None };
        mac.says = [(1, "Done."), (2, "Then push it."), (3, "Şimdi 🚀 biter.")].map(sentence).into();
        let mut tells = |told: aloud::Told| (mac.heard(told), mac.words());
        for (told, says, words) in [
            (aloud::Told::Began(1), Some(Told::Began(1)), true),
            (aloud::Told::Said(1), Some(Told::Said(1)), true),
            (aloud::Told::Began(2), Some(Told::Began(2)), true),
            (aloud::Told::Said(2), Some(Told::Said(2)), false),
            (aloud::Told::Began(3), Some(Told::Began(3)), false),
            (aloud::Told::Word(3, 9, 6), Some(Told::Word(3, 12..18)), true),
            (aloud::Told::Said(3), Some(Told::Said(3)), true),
            (aloud::Told::Word(4, 0, 2), None, true),
        ] {
            assert_eq!(tells(told), (says, words), "{told:?}");
        }
    }

    /// As people talk at one, and never past what the voices take.
    #[test]
    fn it_reads_as_fast_as_it_is_asked_to() {
        assert_eq!([0.75, 1., 1.5].map(rate), [0.375, 0.5, 0.583_333_3]);
    }
}
