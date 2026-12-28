//! The words of a text that macOS does not know, by its own spell checker,
//! the languages and the learnt words of the person's account: from
//! `NSSpellChecker.h` and `NSTextCheckingResult.h`.

use std::ops::Range;

use crate::appkit::NSRange;
use crate::cf;
use crate::objc::{self, Id, autoreleasepool, methods};

methods! {
    fn shared() -> Id = Class c"NSSpellChecker" c"sharedSpellChecker";
    fn check(text: Id, range: NSRange, types: u64, options: Id, document: isize, orthography: *mut Id, words: *mut isize) -> Id = Instance c"NSSpellChecker" c"checkString:range:types:options:inSpellDocumentWithTag:orthography:wordCount:";
    fn guesses_for(word: NSRange, text: Id, language: Id, document: isize) -> Id = Instance c"NSSpellChecker" c"guessesForWordRange:inString:language:inSpellDocumentWithTag:";
    fn language_for(word: NSRange, text: Id, orthography: Id) -> Id = Instance c"NSSpellChecker" c"languageForWordRange:inString:orthography:";
    fn learn_word(word: Id) = Instance c"NSSpellChecker" c"learnWord:";
    fn replacements() -> Id = Instance c"NSSpellChecker" c"userReplacementsDictionary";
    fn object_for_key(key: Id) -> Id = Instance c"NSDictionary" c"objectForKey:";
    fn array_count() -> usize = Instance c"NSArray" c"count";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";
    fn result_range() -> NSRange = Instance c"NSTextCheckingResult" c"range";
    fn result_type() -> u64 = Instance c"NSTextCheckingResult" c"resultType";
}

/// `NSTextCheckingTypeOrthography`, by which the language is found out, and
/// `NSTextCheckingTypeSpelling`.
const TYPES: u64 = 1 | SPELLING;
const SPELLING: u64 = 2;

fn checker() -> Option<Id> {
    // The class is there once AppKit is.
    let class = objc::class(c"NSSpellChecker")?;
    // SAFETY: a class method that gives the one there is, or nil.
    Some(unsafe { shared(class) }).filter(|checker| !checker.is_null())
}

fn objects(array: Id) -> Vec<Id> {
    if array.is_null() {
        return vec![];
    }
    // SAFETY: a live array, asked for what it has.
    unsafe { (0..array_count(array)).map(|n| array_object_at(array, n)).collect() }
}

/// The words of `text` that are not known, where each is.
pub fn unknown(text: &str) -> Vec<Range<usize>> {
    autoreleasepool(|| {
        let (Some(checker), Ok(string)) = (checker(), cf::string(text)) else { return vec![] };
        let whole = NSRange { location: 0, length: text.encode_utf16().count() };
        // SAFETY: a live string and a range within it; no options, and
        // nothing is wanted of how many words there are.
        let found = unsafe { check(checker, string.as_id(), whole, TYPES, std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut()) };
        let places = objects(found).into_iter().filter_map(|result| {
            // SAFETY: a live result of that check.
            let (kind, range) = unsafe { (result_type(result), result_range(result)) };
            (kind == SPELLING).then_some(range)
        });
        bytes_of(text, places)
    })
}

/// Ranges in UTF-16 units, one after another, as bytes of `text`.
fn bytes_of(text: &str, ranges: impl Iterator<Item = NSRange>) -> Vec<Range<usize>> {
    let mut letters = text.char_indices();
    let (mut units, mut at) = (0, 0);
    let mut to = |unit: usize| {
        while units < unit {
            let Some((byte, letter)) = letters.next() else { break };
            units += letter.len_utf16();
            at = byte + letter.len_utf8();
        }
        at
    };
    ranges.map(|range| to(range.location)..to(range.location + range.length)).filter(|range| !range.is_empty()).collect()
}

/// What the word at `word` of `text` may have been meant as, the likeliest
/// first.
pub fn guesses(text: &str, word: Range<usize>) -> Vec<String> {
    autoreleasepool(|| {
        let (Some(checker), Ok(string), Some(before), Some(own)) = (checker(), cf::string(text), text.get(..word.start), text.get(word)) else { return vec![] };
        let range = NSRange { location: before.encode_utf16().count(), length: own.encode_utf16().count() };
        let string = string.as_id();
        // SAFETY: a live string and a range within it; the strings given back
        // live as long as the pool.
        unsafe {
            let language = language_for(checker, range, string, std::ptr::null_mut());
            objects(guesses_for(checker, range, string, language, 0)).into_iter().map(|guess| cf::text(guess)).collect()
        }
    })
}

/// The person's account knows `word` from now on, in every program.
pub fn learn(word: &str) {
    if let (Some(checker), Ok(word)) = (checker(), cf::string(word)) {
        // SAFETY: a live string.
        unsafe { learn_word(checker, word.as_id()) };
    }
}

/// What the person's account has `word` stand for, as they wrote it in the
/// system's settings.
pub fn replacement(word: &str) -> Option<String> {
    autoreleasepool(|| {
        let (checker, word) = (checker()?, cf::string(word).ok()?);
        // SAFETY: a live dictionary of strings, or nil, which answers nil; what
        // it gives lives as long as the pool.
        let with = unsafe { object_for_key(replacements(checker), word.as_id()) };
        // SAFETY: a live string.
        (!with.is_null()).then(|| unsafe { cf::text(with) })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_counted_in_bytes() {
        let text = "ağaç 🙂 teh end";
        let units = |word: &str| NSRange { location: text[..text.find(word).unwrap()].encode_utf16().count(), length: word.encode_utf16().count() };
        let found = bytes_of(text, [units("ağaç"), units("teh"), units("end")].into_iter());
        assert_eq!(found.into_iter().map(|at| &text[at]).collect::<Vec<_>>(), ["ağaç", "teh", "end"]);
    }

    /// The checker itself, in the language it takes the words to be of.
    #[test]
    fn a_word_no_language_has_is_found_with_what_may_have_been_meant() {
        crate::frameworks::os().unwrap();
        let text = "🙂 We recieve the letters every morning and read them together.";
        let found = unknown(text);
        // A computer without any dictionary finds none.
        if let [word] = &found[..] {
            assert_eq!(&text[word.clone()], "recieve");
            assert!(guesses(text, word.clone()).iter().any(|guess| guess == "receive"));
        } else {
            assert!(found.is_empty(), "{found:?}");
        }
    }
}
