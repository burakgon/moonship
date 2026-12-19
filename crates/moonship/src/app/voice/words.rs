//! What becomes of what was said before it lands: filler words left out,
//! the person's own words spelled as they write them, a space where the
//! words meet the text around them; which of the words still being heard
//! have settled; and how loud the microphone is, as bars.
//!
//! Ported in part from Orca (MIT): `src/shared/speech/dictation/`
//! `dictation-filler-words.ts`, `dictation-transcript-spacing.ts`,
//! `dictation-term-spelling.ts` and `dictation-audio-meter.ts`; and from
//! T3 Code (MIT): `apps/server/src/speech/fillerWords.ts`.

use std::time::{Duration, Instant};

/// A filler word, as the runs of letters it is made of: each letter, and
/// how few of it there may be (0: none at all).
type Filler = &'static [(char, usize)];

/// Fillers of every language: uh, uhm, umm, erm, hm, mmm.
const ANY: &[Filler] = &[&[('u', 1), ('h', 1), ('m', 0)], &[('u', 1), ('m', 2)], &[('e', 1), ('r', 1), ('m', 1)], &[('h', 1), ('m', 1)], &[('m', 3)]];
/// English: um, er.
const EN: &[Filler] = &[&[('u', 1), ('m', 1)], &[('e', 1), ('r', 1)]];
/// Turkish: ıı, ııı, eee, ım, hım.
const TR: &[Filler] = &[&[('ı', 2)], &[('e', 3)], &[('ı', 1), ('m', 1)], &[('h', 1), ('ı', 1), ('m', 1)]];
/// German: äh, ähm; French: euh.
const DE: &[Filler] = &[&[('ä', 1), ('h', 1), ('m', 0)]];
const FR: &[Filler] = &[&[('e', 1), ('u', 1), ('h', 1)]];

/// The runs of a word's letters: each letter and how many times it comes
/// one after the other.
fn runs(word: &str) -> Vec<(char, usize)> {
    let mut runs: Vec<(char, usize)> = Vec::new();
    for c in word.chars() {
        match runs.last_mut() {
            Some((last, n)) if *last == c => *n += 1,
            _ => runs.push((c, 1)),
        }
    }
    runs
}

fn matches(word: &[(char, usize)], filler: Filler) -> bool {
    let mut at = 0;
    for &(letter, least) in filler {
        match word.get(at) {
            Some(&(c, n)) if c == letter && n >= least.max(1) => at += 1,
            _ if least == 0 => {}
            _ => return false,
        }
    }
    at == word.len()
}

/// Whether a word, in small letters and without its punctuation, is only
/// a sound made while thinking, in the language `language` (`tr-TR`).
pub fn filler(word: &str, language: &str) -> bool {
    if word.is_empty() || !word.chars().all(char::is_alphabetic) {
        return false;
    }
    let lower = word.to_lowercase();
    let runs = runs(&lower);
    let own: &[Filler] = match language.split(['-', '_']).next().unwrap_or_default() {
        "en" => EN,
        "tr" => TR,
        "de" => DE,
        "fr" => FR,
        _ => &[],
    };
    ANY.iter().chain(own).any(|filler| matches(&runs, filler))
}

/// A word of what was said, with what stands around it: the punctuation
/// before it, the word, and the punctuation after.
struct Token<'a> {
    before: &'a str,
    word: &'a str,
    after: &'a str,
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    text.split_whitespace()
        .map(|piece| {
            let start = piece.find(|c: char| c.is_alphanumeric()).unwrap_or(piece.len());
            let end = piece.rfind(|c: char| c.is_alphanumeric()).map_or(start, |i| i + piece[i..].chars().next().map_or(1, char::len_utf8));
            let end = end.max(start);
            Token { before: &piece[..start], word: &piece[start..end], after: &piece[end..] }
        })
        .collect()
}

/// What was said, without its filler words: a filler is left out with
/// the comma after it, unless it asks or wonders (`hm?`); a filler in
/// capitals is kept, as said on purpose. A sentence that began with one
/// begins with a capital still.
pub fn without_fillers(text: &str, language: &str) -> String {
    let tokens = tokens(text);
    let mut out: Vec<String> = Vec::new();
    let mut capital = false;
    for (i, token) in tokens.iter().enumerate() {
        let asks = token.after.contains(['?', '!']);
        let shouted = token.word.chars().count() > 1 && token.word.chars().all(|c| !c.is_lowercase());
        if token.before.is_empty() && !asks && !shouted && filler(token.word, language) {
            // The sentence's first word: the next begins it now.
            let first = i == 0 || out.last().is_some_and(|last| last.ends_with(['.', '!', '?']));
            capital |= first && token.word.chars().next().is_some_and(char::is_uppercase);
            // What ends a sentence stays with the word before.
            let end: String = token.after.chars().filter(|c| matches!(c, '.' | '…')).collect();
            if !end.is_empty() && let Some(last) = out.last_mut() {
                last.push_str(&end);
            }
            continue;
        }
        let mut word = format!("{}{}{}", token.before, token.word, token.after);
        if std::mem::take(&mut capital) {
            let mut chars = word.chars();
            word = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
        }
        out.push(word);
    }
    out.join(" ")
}

/// The letters and digits of words, in small letters: how a run of them
/// is matched to one of the person's words, whatever its spaces.
fn key(words: &[&str]) -> String {
    words.iter().flat_map(|w| w.chars()).filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// What was said, with each run of at most four words that is one of the
/// person's own words, said apart or written otherwise (`moon ship`,
/// `github`), spelled as the person writes it (`Moonship`, `GitHub`).
pub fn spelled(text: &str, own: &[String]) -> String {
    let own: Vec<(String, &str)> = own.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).map(|w| (key(&[w]), w)).filter(|(k, _)| !k.is_empty()).collect();
    if own.is_empty() {
        return text.to_owned();
    }
    let tokens = tokens(text);
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let mut taken = None;
        for span in (1..=4.min(tokens.len() - i)).rev() {
            let run = &tokens[i..i + span];
            // Only the run's ends may have punctuation: the words between
            // are said one after the other.
            let inner = run.iter().enumerate().all(|(n, t)| (n == 0 || t.before.is_empty()) && (n + 1 == span || t.after.is_empty()) && !t.word.is_empty());
            if !inner {
                continue;
            }
            let words: Vec<&str> = run.iter().map(|t| t.word).collect();
            let joined = key(&words);
            if let Some((_, spelling)) = own.iter().find(|(k, _)| *k == joined) {
                let (first, last) = (&run[0], &run[span - 1]);
                taken = Some((span, format!("{}{spelling}{}", first.before, last.after)));
                break;
            }
        }
        match taken {
            Some((span, word)) => {
                out.push(word);
                i += span;
            }
            None => {
                let t = &tokens[i];
                out.push(format!("{}{}{}", t.before, t.word, t.after));
                i += 1;
            }
        }
    }
    out.join(" ")
}

/// Whether a character is written without spaces between words: Chinese,
/// Japanese and Korean.
fn spaceless(c: char) -> bool {
    matches!(c as u32, 0x3000..=0x303f | 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xffef)
}

/// What goes before and after words said, where they land between
/// `before` and `after`: a space where a word would touch a word, none by
/// a space already there, before what closes or follows (`,` `.` `)`),
/// after what opens (`(` `"`), or in writing without spaces.
pub fn spacing(before: &str, said: &str, after: &str) -> (&'static str, &'static str) {
    let (Some(first), Some(last)) = (said.chars().next(), said.chars().last()) else { return ("", "") };
    let lead = match before.chars().last() {
        None => "",
        Some(c) if c.is_whitespace() => "",
        Some('(' | '[' | '{' | '"' | '\'' | '“' | '‘' | '«' | '/' | '@' | '#') => "",
        Some(c) if spaceless(c) || spaceless(first) => "",
        _ if matches!(first, ',' | '.' | ';' | ':' | '!' | '?' | '%' | ')' | ']' | '}' | '”' | '’' | '»' | '…') => "",
        _ => " ",
    };
    let trail = match after.chars().next() {
        None => "",
        Some(c) if c.is_whitespace() => "",
        Some(',' | '.' | ';' | ':' | '!' | '?' | '%' | ')' | ']' | '}' | '"' | '\'' | '”' | '’' | '»' | '…') => "",
        Some(c) if spaceless(c) || spaceless(last) => "",
        _ if matches!(last, '(' | '[' | '{' | '“' | '‘' | '«') => "",
        _ => " ",
    };
    (lead, trail)
}

/// What was said made ready to land: on one line, its fillers left out,
/// the person's words spelled as they write them.
pub fn cleaned(said: &str, language: &str, own: &[String]) -> String {
    let flat: String = said.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    spelled(&without_fillers(&flat, language), own)
}

/// Which words of what is being heard have settled: those that stood as
/// they are for a while, from the first. A word heard anew restarts its
/// time, and so does every word after it.
#[derive(Debug, Default)]
pub struct Settling {
    words: Vec<(String, Instant)>,
}

/// How long a word stands before it is taken as settled.
pub const SETTLES: Duration = Duration::from_millis(700);

impl Settling {
    /// What is heard now.
    pub fn hear(&mut self, text: &str, now: Instant) {
        let new: Vec<&str> = text.split_whitespace().collect();
        let same = self.words.iter().zip(&new).take_while(|((old, _), new)| old == *new).count();
        self.words.truncate(same);
        self.words.extend(new[same..].iter().map(|w| ((*w).to_owned(), now)));
    }

    /// How many bytes of `text`, as it was last heard, have settled by
    /// `now`: to the end of the last settled word.
    pub fn settled(&self, text: &str, now: Instant) -> usize {
        let count = self.words.iter().take_while(|(_, at)| now.saturating_duration_since(*at) >= SETTLES).count();
        if count == 0 {
            return 0;
        }
        // The end of the count-th word of the text.
        let mut seen = 0;
        let mut end = 0;
        for (i, c) in text.char_indices() {
            let starts = !c.is_whitespace() && (i == 0 || text[..i].chars().last().is_some_and(char::is_whitespace));
            if starts {
                seen += 1;
                if seen > count {
                    return end;
                }
            }
            if !c.is_whitespace() {
                end = i + c.len_utf8();
            }
        }
        text.len()
    }

    /// When the next word settles, if one is still to.
    pub fn next(&self, now: Instant) -> Option<Duration> {
        self.words.iter().map(|(_, at)| (*at + SETTLES).saturating_duration_since(now)).find(|left| !left.is_zero())
    }
}

/// How loud the microphone is, kept as bars: a bar for each twentieth of
/// a second, the newest at the end. The level is above the room's own
/// noise, which it learns as it goes; a sound loud enough to clip is told.
#[derive(Debug, Clone)]
pub struct Meter {
    noise: f32,
    level: f32,
    pub bars: Vec<f32>,
    /// Since when it was too loud, and when speech was last heard.
    loud: Option<Instant>,
    pub spoke: Option<Instant>,
}

pub const BARS: usize = 28;

impl Default for Meter {
    fn default() -> Self {
        Meter { noise: 0.008, level: 0., bars: vec![0.; BARS], loud: None, spoke: None }
    }
}

impl Meter {
    /// A moment's loudness: the root of its mean square, and its loudest
    /// sample, from 0 to 1.
    pub fn hear(&mut self, rms: f32, peak: f32, now: Instant) {
        let (rms, peak) = (if rms.is_finite() { rms.clamp(0., 1.) } else { 0. }, if peak.is_finite() { peak.clamp(0., 1.) } else { 0. });
        // The room's noise is learned while it is quiet.
        if rms < self.noise * 2.5 {
            self.noise = self.noise * 0.96 + rms * 0.04;
        }
        let raw = ((rms - self.noise) / 0.16).clamp(0., 1.);
        let k = if raw > self.level { 0.58 } else { 0.2 };
        self.level += (raw - self.level) * k;
        if self.level >= 0.1 || peak >= 0.18 {
            self.spoke = Some(now);
        }
        if peak >= 0.98 {
            self.loud = Some(now);
        }
        self.bars.rotate_left(1);
        if let Some(last) = self.bars.last_mut() {
            *last = self.level;
        }
    }

    /// Whether it clipped in the last half second.
    pub fn too_loud(&self, now: Instant) -> bool {
        self.loud.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(500))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fillers_are_left_out_with_their_comma_and_what_asks_or_shouts_stays() {
        assert_eq!(without_fillers("Um, so we ship it.", "en-US"), "So we ship it.");
        assert_eq!(without_fillers("we, uh, ship it", "en-US"), "we, ship it");
        assert_eq!(without_fillers("Hmm? Really", "en-US"), "Hmm? Really");
        assert_eq!(without_fillers("UM is a word here", "en-US"), "UM is a word here");
        assert_eq!(without_fillers("Bunu ııı yarın yapalım", "tr-TR"), "Bunu yarın yapalım");
        assert_eq!(without_fillers("Eee, tamam.", "tr-TR"), "Tamam.");
        // An English filler in Turkish is a word: "um" is not Turkish's.
        assert_eq!(without_fillers("um", "tr-TR"), "um");
        // Words that look near one stay: "hum", "hmmm" goes.
        assert_eq!(without_fillers("hum along hmmm", "en-US"), "hum along");
        assert_eq!(without_fillers("", "en-US"), "");
        assert_eq!(without_fillers("uh.", "en-US"), "");
    }

    #[test]
    fn the_persons_words_are_spelled_their_way_even_said_apart() {
        let own = vec!["Moonship".to_owned(), "GitHub".to_owned(), "Claude Code".to_owned()];
        assert_eq!(spelled("open moon ship on github.", &own), "open Moonship on GitHub.");
        assert_eq!(spelled("ask claude code, then go", &own), "ask Claude Code, then go");
        // A word between punctuation is not run into the next.
        assert_eq!(spelled("moon. ship", &own), "moon. ship");
        assert_eq!(spelled("nothing here", &[]), "nothing here");
    }

    #[test]
    fn words_land_with_a_space_only_where_they_would_touch_a_word() {
        assert_eq!(spacing("", "Hello", ""), ("", ""));
        assert_eq!(spacing("fix the", "build", ""), (" ", ""));
        assert_eq!(spacing("fix the ", "build", " now"), ("", ""));
        assert_eq!(spacing("fix the", "build", "now"), (" ", " "));
        assert_eq!(spacing("(", "see", ")"), ("", ""));
        assert_eq!(spacing("word", ", then", ""), ("", ""));
        assert_eq!(spacing("日本", "語", "です"), ("", ""));
        assert_eq!(spacing("x", "", "y"), ("", ""));
    }

    #[test]
    fn a_word_settles_once_it_stood_and_a_changed_word_starts_again() {
        let t0 = Instant::now();
        let mut s = Settling::default();
        s.hear("fix the", t0);
        assert_eq!(s.settled("fix the", t0), 0);
        let later = t0 + SETTLES;
        s.hear("fix the build", later);
        assert_eq!(s.settled("fix the build", later), "fix the".len());
        s.hear("fix this build", later + Duration::from_millis(10));
        assert_eq!(s.settled("fix this build", later + Duration::from_millis(10)), "fix".len());
        assert_eq!(s.settled("fix this build", later + SETTLES * 2), "fix this build".len());
        // Text shorter than what was heard ends where it ends.
        assert_eq!(s.settled("fix", later + SETTLES * 2), 3);
    }

    #[test]
    fn the_meter_learns_the_rooms_noise_and_tells_speech_and_clipping() {
        let now = Instant::now();
        let mut m = Meter::default();
        for _ in 0..40 {
            m.hear(0.01, 0.02, now);
        }
        assert!(m.spoke.is_none() && m.bars.iter().all(|b| *b < 0.05));
        m.hear(0.2, 0.99, now);
        assert!(m.spoke.is_some() && m.too_loud(now) && m.bars[BARS - 1] > 0.3);
        m.hear(f32::NAN, f32::INFINITY, now);
        assert!(m.bars.iter().all(|b| b.is_finite()));
    }
}
