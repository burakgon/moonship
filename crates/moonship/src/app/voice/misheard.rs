//! A person's own words, each with the ways it is misheard, a line for each:
//! `Moonship = mun şip, moon ship`. Whoever hears is told the words. Where
//! one was misheard all the same it is put right in what came back, before
//! anything tidies that: whole words alone, the longest way first.
//!
//! The rules and some of their cases are those of T3 Code's `customWords.ts`,
//! under the MIT License: see LICENSE-T3CODE.

/// How many words are told and put right, how many ways one may be misheard,
/// and how many letters a word or a way has at most.
pub const WORDS: usize = 100;
pub const WAYS: usize = 8;
pub const LETTERS: usize = 50;

/// A word as its line has it: how it is written, and how it is misheard.
type Line = (String, Vec<String>);

/// The words a line says. One without `=` may be several, a comma between
/// each, as the setting was written before it had a line for each.
fn read(line: &str) -> Vec<Line> {
    let each = |text: &str| -> Vec<String> { text.split(',').map(plain).filter(|word| !word.is_empty()).collect() };
    match line.split_once('=') {
        Some((word, ways)) => Some((plain(word), each(ways))).filter(|(word, _)| !word.is_empty()).into_iter().collect(),
        None => each(line).into_iter().map(|word| (word, Vec::new())).collect(),
    }
}

/// A word with one space wherever it has blanks.
fn plain(word: &str) -> String {
    word.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Why a line cannot be kept, after the name of what it is of; none where it
/// can.
pub fn why_not(line: &str) -> Option<String> {
    let (word, _) = line.split_once('=')?;
    let [(word, ways)] = &read(line)[..] else {
        return Some(format!("begins with a word and says after = how it is misheard, as Moonship = moon ship, not {:?}", word.trim()));
    };
    if let Some(long) = std::iter::once(word).chain(ways).find(|word| word.chars().count() > LETTERS) {
        return Some(format!("takes words of up to {LETTERS} letters, not {long:?}"));
    }
    (ways.len() > WAYS).then(|| format!("takes up to {WAYS} ways a word is misheard, and {word:?} has {}", ways.len()))
}

/// How many words `lines` say.
pub fn count(lines: &str) -> usize {
    lines.lines().map(|line| read(line).len()).sum()
}

/// The words of a person and of the project they talk in, ready to be told
/// and to put right what was heard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    terms: Vec<String>,
    /// Each word and each way it is misheard, the longest first, with the
    /// place of its word among `terms`.
    spellings: Vec<(Vec<char>, usize)>,
}

impl Words {
    /// Those `texts` say, a line each: the first to say how something is
    /// written has it, so a project's go before the person's own. A word
    /// said again lends its ways to the one before.
    pub fn of(texts: &[&str]) -> Self {
        let mut words = Words::default();
        let mut seen: Vec<(String, usize)> = Vec::new();
        for (word, ways) in texts.iter().flat_map(|text| text.lines()).flat_map(read).take(WORDS) {
            if word.chars().count() > LETTERS {
                continue;
            }
            let known = |seen: &[(String, usize)], key: &str| seen.iter().find(|(had, _)| had == key).map(|(_, at)| *at);
            let at = known(&seen, &key(&word)).unwrap_or_else(|| {
                words.terms.push(word.clone());
                words.terms.len() - 1
            });
            for way in std::iter::once(word).chain(ways.into_iter().take(WAYS)) {
                let key = key(&way);
                if way.chars().count() <= LETTERS && known(&seen, &key).is_none() {
                    seen.push((key, at));
                    words.spellings.push((way.chars().collect(), at));
                }
            }
        }
        words.spellings.sort_by_key(|(way, _)| std::cmp::Reverse(way.len()));
        words
    }

    /// The words as they are written, for whoever hears to expect.
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    /// What was `said`, its words put right. `turkish` says whose capitals
    /// are the computer's own: they are tried first, then the others'.
    pub fn right(&self, said: &str, turkish: bool) -> String {
        self.right_to(said, 0, turkish).0
    }

    /// The same, and where the first `upto` bytes of it end then. A word that
    /// is put right across that place is after it.
    pub fn right_to(&self, said: &str, upto: usize, turkish: bool) -> (String, usize) {
        if self.spellings.is_empty() {
            return (said.to_owned(), upto);
        }
        let letters: Vec<(usize, char)> = said.char_indices().collect();
        let byte = |at: usize| letters.get(at).map_or(said.len(), |(byte, _)| *byte);
        let (mut out, mut to) = (String::with_capacity(said.len()), None);
        let (mut at, mut copied) = (0, 0);
        while at < letters.len() {
            let begins = at == 0 || !joins(letters[at - 1].1);
            let Some((long, term)) = begins.then(|| self.at(&letters[at..], turkish)).flatten() else {
                at += 1;
                continue;
            };
            let (from, end) = (byte(at), byte(at + long));
            if to.is_none() && upto < end {
                to = Some(out.len() + upto.min(from) - copied);
            }
            out.push_str(&said[copied..from]);
            out.push_str(term);
            (at, copied) = (at + long, end);
        }
        let to = to.unwrap_or_else(|| out.len() + upto.min(said.len()) - copied);
        out.push_str(&said[copied..]);
        (out, to)
    }

    /// The word that is meant where `letters` begin, and how many of them it
    /// takes: the longest way of all, by the computer's own capitals where
    /// both have one as long.
    fn at(&self, letters: &[(usize, char)], turkish: bool) -> Option<(usize, &str)> {
        let by = |turkish: bool| self.spellings.iter().find_map(|(way, term)| Some((way.len(), heard(letters, way, turkish)?, *term)));
        let (own, other) = (by(turkish), by(!turkish));
        let (_, long, term) = match (own, other) {
            (Some(own), Some(other)) if other.0 > own.0 => other,
            (own, other) => own.or(other)?,
        };
        Some((long, &self.terms[term]))
    }
}

/// How many of `letters` are the way `way`, as whole words: in any case, with
/// any blanks where it has one, and with either apostrophe.
fn heard(letters: &[(usize, char)], way: &[char], turkish: bool) -> Option<usize> {
    let mut at = 0;
    for &letter in way {
        let here = letters.get(at)?.1;
        match letter {
            ' ' => {
                let blanks = letters[at..].iter().take_while(|(_, c)| c.is_whitespace() && !matches!(c, '\n' | '\r')).count();
                if blanks == 0 {
                    return None;
                }
                at += blanks;
                continue;
            }
            '\'' | '’' if matches!(here, '\'' | '’') => {}
            _ if small(letter, turkish) == small(here, turkish) => {}
            _ => return None,
        }
        at += 1;
    }
    letters.get(at).is_none_or(|(_, c)| !joins(*c)).then_some(at)
}

/// A letter in small, as Turkish has it or as others do: I is ı there and i
/// elsewhere, and İ is an i in both.
fn small(letter: char, turkish: bool) -> char {
    match letter {
        'I' if turkish => 'ı',
        'I' | 'İ' => 'i',
        _ => {
            let mut low = letter.to_lowercase();
            low.next().filter(|_| low.next().is_none()).unwrap_or(letter)
        }
    }
}

fn key(word: &str) -> String {
    word.chars().map(|c| if c == '’' { '\'' } else { small(c, false) }).collect()
}

/// Whether a letter beside a word belongs to it. Chinese and Japanese are
/// written without spaces, so one of theirs ends a word.
fn joins(c: char) -> bool {
    let unspaced = matches!(c as u32, 0x3005..=0x3007 | 0x3040..=0x30ff | 0x31f0..=0x31ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xff66..=0xff9f | 0x20000..=0x3ffff);
    let mark = matches!(c as u32, 0x0300..=0x036f | 0x20d0..=0x20f0);
    !unspaced && (c.is_alphanumeric() || mark || matches!(c, '_' | '‿' | '⁀'))
}

/// Whether capitals in `language` (`tr-TR`) are Turkish's.
pub fn turkish(language: &str) -> bool {
    matches!(language.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase().as_str(), "tr" | "az")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// I is ı where Turkish is written and i elsewhere. What was heard in
    /// capitals is read as the computer writes them first, then as others do;
    /// in small letters ı and i are two letters, always.
    #[test]
    fn capitals_are_read_as_the_computer_writes_them_and_then_as_others_do() {
        let words = Words::of(&["Ilık Su = ılık\nİlik Teli = ilik"]);
        for (heard, on_a_turkish_one, on_another) in [
            ("ılık", "Ilık Su", "Ilık Su"),
            ("ilik", "İlik Teli", "İlik Teli"),
            ("ILIK", "Ilık Su", "İlik Teli"),
            ("Ilık", "Ilık Su", "Ilık Su"),
            ("İLİK", "İlik Teli", "İlik Teli"),
            ("İlik", "İlik Teli", "İlik Teli"),
        ] {
            assert_eq!((words.right(heard, true).as_str(), words.right(heard, false).as_str()), (on_a_turkish_one, on_another), "{heard}");
        }
    }

    /// English words heard in capitals on a Turkish computer, and Turkish ones
    /// on an English computer: each is found by the casing that is not the
    /// computer's own.
    #[test]
    fn a_word_in_capitals_is_found_whichever_language_the_computer_is_in() {
        let words = Words::of(&["Moonship = mun şip, moon ship\nIşık = ışık\nISO = iso\nInsight = in sight"]);
        for turkish in [true, false] {
            for (heard, right) in [
                ("MOON SHIP", "Moonship"),
                ("MUN ŞİP", "Moonship"),
                // As a hearer writes it that knows no İ.
                ("MUN ŞIP", "Moonship"),
                ("IŞIK", "Işık"),
                ("ışık", "Işık"),
                ("Iso", "ISO"),
                ("İSO", "ISO"),
                ("IN SIGHT", "Insight"),
                // Small letters are what they are: these are other words.
                ("işik", "işik"),
            ] {
                assert_eq!(words.right(heard, turkish), right, "{heard} {turkish}");
            }
        }
    }

    #[test]
    fn a_word_misheard_is_put_right_as_whole_words_with_any_blanks_and_either_apostrophe() {
        let words = Words::of(&["Moonship = mun şip, moon ship\nClaude's Den = clouds' den, cloud’s den"]);
        for (heard, right) in [
            ("moon ship'te bir hata var", "Moonship'te bir hata var"),
            ("Mun  şip", "Moonship"),
            ("open (moon\u{a0}ship), now.", "open (Moonship), now."),
            ("moon\tship", "Moonship"),
            ("moonship and MOONSHIP", "Moonship and Moonship"),
            ("cloud's den, clouds’ den", "Claude's Den, Claude's Den"),
            // Not whole words, and not one said after the other.
            ("moon shipping", "moon shipping"),
            ("honeymoon ship", "honeymoon ship"),
            ("moon_ship moon ship_2", "moon_ship moon ship_2"),
            ("moon. ship", "moon. ship"),
            ("moon\nship", "moon\nship"),
            ("", ""),
        ] {
            assert_eq!(words.right(heard, false), right, "{heard}");
        }
        assert_eq!(Words::default().right("moon ship", true), "moon ship");
        // Beside writing without spaces a word ends all the same.
        assert_eq!(Words::of(&["Orbit = 軌道"]).right("新しい軌道を見る", false), "新しいOrbitを見る");
    }

    #[test]
    fn the_longest_way_wins_and_the_first_to_say_how_a_word_is_written_has_it() {
        let words = Words::of(&["GitHub = git hub\nGitHub Actions = git hub actions, git hub act"]);
        assert_eq!(words.right("git hub actions on git hub", false), "GitHub Actions on GitHub");
        // The project's own go before the person's: its ways are its word's,
        // and what the person says of the same word beside.
        let words = Words::of(&["Orbit = or bit", "ORBIT = orbital\nBitten = or bit"]);
        assert_eq!(words.terms(), ["Orbit", "Bitten"]);
        assert_eq!(words.right("or bit orbital orbit bitten", false), "Orbit Orbit Orbit Bitten");
        // What was put right stays as it is, put right once more.
        let words = Words::of(&["Atlas = at last\nAt Last = in the end"]);
        let once = words.right("in the end, at last", false);
        assert_eq!((once.as_str(), words.right(&once, false)), ("Atlas, Atlas", once.clone()));
    }

    #[test]
    fn a_line_is_a_word_and_how_it_is_misheard_or_words_with_a_comma_between_as_before() {
        let words = Words::of(&["Moonship, GitHub , moonship,, Claude  Code\n\nKübra = kubra , , kübra"]);
        assert_eq!(words.terms(), ["Moonship", "GitHub", "Claude Code", "Kübra"]);
        assert_eq!(words.right("kubra", false), "Kübra");
        assert_eq!(count("Moonship, GitHub\nOrbit = or bit"), 3);
        // One with nothing after its sign is a word yet to be misheard.
        assert_eq!((why_not("Orbit ="), Words::of(&["Orbit ="]).terms().to_vec()), (None, vec!["Orbit".to_owned()]));
        for (line, says) in [(" = or bit", "begins with a word"), ("Orbit = a, b, c, d, e, f, g, h, i", "\"Orbit\" has 9"), (&format!("Orbit = {}", "o".repeat(51)) as &str, "up to 50 letters")] {
            assert!(why_not(line).is_some_and(|why| why.contains(says)), "{line}: {:?}", why_not(line));
        }
        // More than there is room for are left out, and the rest is right.
        let many: String = (0..120).map(|n| format!("Word{n} = way {n}\n")).collect();
        let words = Words::of(&[&many]);
        assert_eq!((words.terms().len(), words.right("way 99 and way 100", false).as_str()), (100, "Word99 and way 100"));
    }

    /// The words show as one talks, those that may still change apart: where
    /// they part is told in what was put right.
    #[test]
    fn where_what_stands_ends_is_told_in_what_was_put_right() {
        let words = Words::of(&["Moonship = moon ship"]);
        let said = "open moon ship and moon ship";
        for (upto, stands) in [("", ""), ("open", "open"), ("open moon", "open "), ("open moon ship", "open Moonship"), ("open moon ship and", "open Moonship and"), (said, "open Moonship and Moonship")] {
            let (text, to) = words.right_to(said, upto.len(), false);
            assert_eq!((text.as_str(), &text[..to]), ("open Moonship and Moonship", stands), "{upto}");
        }
    }
}
