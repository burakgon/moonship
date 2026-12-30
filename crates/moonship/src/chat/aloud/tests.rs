//! The cases of `tests/aloud/cases.json`, which are every client's.
use super::languages::{self, words_of};
use super::*;
use crate::chat::js::J;

fn cases() -> J {
    J::parse(include_str!("../../../tests/aloud/cases.json")).expect("cases.json is JSON")
}

fn text<'j>(case: &'j J, name: &str) -> &'j str {
    case.str(name).unwrap_or_else(|| panic!("no {name} in {case:?}"))
}

/// Which of the parts that fold in `case` its person opened, or shut.
fn folds(case: &J) -> Folds {
    let each = |fold: &J| (nth(text(case, "md"), "<details", fold.as_arr()[0].as_num().unwrap()), fold.as_arr()[1] == J::from(true));
    case.arr("folds").iter().map(each).collect()
}

/// What is said of `answer` as it is folded by itself.
fn speech(answer: &str) -> Speech {
    super::speech(answer, &Folds::new())
}

/// The `n`th place of `part` in `whole`.
fn nth(whole: &str, part: &str, n: f64) -> usize {
    whole.match_indices(part).nth(n as usize).unwrap_or_else(|| panic!("no {part:?} in {whole:?}")).0
}

#[test]
fn an_answer_is_said_as_it_is_shown_and_what_is_said_is_lit_where_it_was_written() {
    for case in cases().arr("cases") {
        let (name, md) = (text(case, "name"), text(case, "md"));
        let speech = super::speech(md, &folds(case));
        assert_eq!(speech.text, text(case, "said"), "{name}");
        assert_eq!(speech.is_empty(), speech.text.is_empty(), "{name}");
        for light in case.arr("lights") {
            let [word, lit, ..] = light.as_arr() else { panic!("{name}: {light:?}") };
            let word = word.as_str().unwrap();
            let at = nth(&speech.text, word, light.as_arr().get(2).and_then(J::as_num).unwrap_or(0.));
            assert_eq!(speech.written(at..at + word.len()).map(|place| &md[place]), lit.as_str(), "{name}: {word}");
        }
        let blocks: Vec<(&str, &str)> = speech.blocks.iter().map(|block| (&speech.text[block.said.clone()], &md[block.written.clone()])).collect();
        let told: Vec<(&str, &str)> = case.arr("blocks").iter().map(|block| (block.as_arr()[0].as_str().unwrap(), block.as_arr()[1].as_str().unwrap())).collect();
        assert!(told.is_empty() || blocks == told, "{name}: {blocks:?}");
        // Whatever is said, each of its words is found again from where it
        // was written, and none is out of the answer.
        for (at, word) in speech.text.split_whitespace().map(|word| (word.as_ptr() as usize - speech.text.as_ptr() as usize, word)) {
            let block = speech.block_at(at).unwrap_or_else(|| panic!("{name}: {word} is in no block"));
            let Some(place) = speech.written(at..at + word.len()) else { continue };
            assert!(place.start >= block.written.start && place.end <= block.written.end && md.get(place.clone()).is_some(), "{name}: {word} at {place:?}");
            let from = speech.said_from(place.start).unwrap();
            assert!(from <= at && speech.block_at(from) == Some(block), "{name}: {word} is gone on from {:?}", &speech.text[from..]);
        }
    }
}

#[test]
fn a_press_on_a_word_goes_on_from_there() {
    for case in cases().arr("presses") {
        let (md, on) = (text(case, "md"), text(case, "on"));
        let speech = speech(md);
        let at = nth(md, on, case.num("nth").unwrap_or(0.));
        assert_eq!(speech.said_from(at).map(|from| &speech.text[from..]), case.str("from"), "{on:?} in {md:?}");
    }
}

#[test]
fn each_sentence_is_for_a_voice_of_its_language_and_none_is_longer_than_one_takes() {
    for case in cases().arr("parts") {
        let speech = speech(text(case, "md"));
        let parts: Vec<(&str, Option<&str>)> = speech.parts(0).into_iter().map(|part| (&speech.text[part.said], part.language)).collect();
        let told: Vec<(&str, Option<&str>)> = case.arr("parts").iter().map(|part| (part.as_arr()[0].as_str().unwrap(), part.as_arr()[1].as_str())).collect();
        assert_eq!(parts, told);
    }
    for case in cases().arr("languages") {
        let [words, language] = case.as_arr() else { panic!("{case:?}") };
        assert_eq!(languages::of(words.as_str().unwrap()), language.as_str(), "{words:?}");
    }
    // From within a sentence on, which keeps its language, and a long one in
    // pieces.
    let speech = speech("Run it now. Bunu şimdi bir kez daha dene. Then push it to the main one.\n\nDone.");
    let from = |at: usize| speech.parts(at).into_iter().map(|part| (speech.text[part.said].to_owned(), part.language)).collect::<Vec<_>>();
    let told = |parts: &[(&str, &'static str)]| parts.iter().map(|(text, language)| ((*text).to_owned(), Some(*language))).collect::<Vec<_>>();
    assert_eq!(from(4), told(&[("it now.", "en"), ("Bunu şimdi bir kez daha dene.", "tr"), ("Then push it to the main one.", "en"), ("Done.", "en")]));
    let last = speech.text.find("dene").unwrap();
    assert_eq!(from(last), told(&[("dene.", "tr"), ("Then push it to the main one.", "en"), ("Done.", "en")]));
    assert_eq!(from(last + 5), told(&[("Then push it to the main one.", "en"), ("Done.", "en")]));
    assert_eq!(from(speech.text.len()), told(&[]));
    let long = super::speech(&"the word is said again and ".repeat(400), &Folds::new());
    let parts = long.parts(0);
    assert!(parts.len() == 4 && parts.iter().all(|part| part.said.len() <= PART) && parts.windows(2).all(|two| two[0].said.end < two[1].said.start), "{parts:?}");
}

#[test]
fn sentences_and_words_end_in_every_script() {
    let cases = cases();
    for case in cases.arr("ends") {
        assert_eq!(ended(case.as_arr()[0].as_str().unwrap()), case.as_arr()[1] == J::from(true), "{case:?}");
    }
    for case in cases.arr("sentences") {
        let whole = case.as_arr()[0].as_str().unwrap();
        let mut last = 0;
        let parts: Vec<&str> = ends(whole).into_iter().map(|end| &whole[std::mem::replace(&mut last, end)..end]).collect();
        assert_eq!(parts, case.as_arr()[1].as_arr().iter().filter_map(J::as_str).collect::<Vec<_>>());
    }
    for case in cases.arr("split") {
        let [whole, most, parts] = case.as_arr() else { panic!("{case:?}") };
        let whole = whole.as_str().unwrap();
        let pieces: Vec<&str> = split(whole, most.as_num().unwrap() as usize).into_iter().map(|piece| &whole[piece]).collect();
        assert_eq!(pieces, parts.as_arr().iter().filter_map(J::as_str).collect::<Vec<_>>());
    }
    for case in cases.arr("word") {
        let [whole, at, word] = case.as_arr() else { panic!("{case:?}") };
        let whole = whole.as_str().unwrap();
        assert_eq!(&whole[word_at(whole, whole.find(at.as_str().unwrap()).unwrap())], word.as_str().unwrap());
    }
}

/// The words in place of what is shown are those the table tells the others.
#[test]
fn what_is_put_in_is_said_with_the_words_of_the_table() {
    for (language, told) in cases().get("words").unwrap().members() {
        let words = words_of(Some(language));
        let ours = [
            ("code", words.code), ("line of code", words.line_of_code), ("diagram", words.diagram), ("formula", words.formula), ("line", words.line), ("lines", words.lines), ("pull request", words.pull),
            ("merge request", words.merge), ("issue", words.issue), ("commit", words.commit), ("within", words.within), ("site", words.site),
        ];
        for (name, word) in ours {
            assert_eq!(told.str(name), Some(word), "{language}: {name}");
        }
        assert_eq!(told.arr("arrows").iter().filter_map(J::as_str).collect::<Vec<_>>(), words.arrows);
    }
}

/// An answer as long as they come is told in no more time than it takes to
/// draw it.
#[test]
fn a_long_answer_of_many_marks_is_told_in_a_time_in_step_with_its_length() {
    for part in ["[^a", "<a ", "/a/b", "⌘", "https://a.b/c ", "\"https://a.b/c\" ", "`a/b.rs` ", "a. ", "\"", "([", "(a", "/a)", "&", "[![", "<details>\n<summary>a</summary>\n", "<details>\n<summary>a</summary>\n\nb\n</details>\n"] {
        let time = |long: usize| {
            let began = std::time::Instant::now();
            assert!(!speech(&part.repeat(long / part.len())).parts(0).is_empty(), "{part}");
            began.elapsed()
        };
        // Four times the length takes four times as long, not sixteen. Beside
        // other work a try can lose a moment, three do not.
        let tries: Vec<_> = std::iter::repeat_with(|| (time(10_000), time(40_000))).take(3).take_while(|&(short, long)| long >= short * 10 + std::time::Duration::from_millis(200)).collect();
        assert!(tries.len() < 3, "{part}: {tries:?}");
    }
}
