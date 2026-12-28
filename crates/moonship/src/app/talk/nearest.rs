//! How near a name is to what was typed for it, as one number, the least
//! the nearest: the same, begins so, a part of it begins so, has it inside,
//! has its letters in order; and among those that are as near the shorter
//! one, and the one that has it earlier. Letters are told as a search tells
//! them, without their case and, where none was typed, their marks.
//!
//! The rules and their cases are those of T3 Code's `searchRanking.ts`,
//! under the MIT License: see LICENSE-T3CODE.

use crate::letters;

/// What each way of being near counts at least; one that is none counts for
/// nothing there.
#[derive(Debug, Clone, Copy)]
pub struct Counts {
    /// The same, and one more where only the case or the marks differ.
    pub same: u32,
    pub begins: u32,
    pub part: Option<u32>,
    pub inside: Option<u32>,
    pub in_order: Option<u32>,
    /// What parts of it stand after.
    pub parted: &'static [char],
}

/// The name of a command, a file or a skill. Each way is a step of its own:
/// how far on in a name something stands is weighed only against its like.
pub const NAME: Counts = Counts { same: 0, begins: STEP, part: Some(2 * STEP), inside: Some(3 * STEP), in_order: Some(8 * STEP), parted: &['-', '_', '/', ':'] };
/// What one says of itself: after every name that has it.
pub const ABOUT: Counts = Counts { same: 4 * STEP, begins: 5 * STEP, part: Some(6 * STEP), inside: Some(7 * STEP), in_order: None, parted: &[' ', '-', '_', '/'] };
const STEP: u32 = 1000;

/// A name that is this much longer than another is not told from it.
const LONGER: usize = 64;

fn long(words: &str) -> usize {
    words.chars().count()
}

/// How near `value` is to what was `typed`, none where it is not meant.
pub fn score(value: &str, typed: &str, counts: &Counts) -> Option<u32> {
    if value.is_empty() || typed.is_empty() {
        return None;
    }
    let longer = long(value).saturating_sub(long(typed)).min(LONGER) as u32;
    let far = |at: usize| (2 * long(&value[..at]) as u32).min(STEP - 2 * LONGER as u32);
    let first = |fits: &dyn Fn(usize) -> bool| letters::places(value, typed, letters::meant, |at, _| fits(at)).into_iter().next();
    if let Some((at, end)) = first(&|_| true) {
        if at == 0 {
            let same = end == value.len();
            return Some(if same { counts.same + u32::from(letters::typed(value) != letters::typed(typed)) } else { counts.begins + longer });
        }
        if let Some(part) = counts.part
            && let Some((at, _)) = first(&|at| value[..at].ends_with(counts.parted))
        {
            return Some(part + far(at) + longer);
        }
        if let Some(inside) = counts.inside {
            return Some(inside + far(at) + longer);
        }
    }
    Some(counts.in_order? + in_order(value, typed)?)
}

/// How near the letters of `typed` stand to one another in `value`, one
/// after the other; none where they are not all there.
fn in_order(value: &str, typed: &str) -> Option<u32> {
    let mut there = value.chars().enumerate();
    let (mut first, mut last, mut between) = (None, 0, 0);
    for want in typed.chars() {
        let (at, _) = there.find(|(_, c)| letters::meant(want, *c))?;
        between += if first.is_some() { at - last - 1 } else { 0 };
        first.get_or_insert(at);
        last = at;
    }
    let first = first?;
    let spread = last - first + 1 - long(typed);
    let longer = long(value).saturating_sub(long(typed)).min(LONGER);
    Some((2 * first + 3 * between + spread + longer) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Counts = Counts { same: 0, begins: 10, part: Some(20), inside: Some(30), in_order: None, parted: &['-'] };

    #[test]
    fn a_part_that_begins_so_is_nearer_than_one_inside_and_is_found_further_on() {
        let part = score("gh-fix-ci", "fix", &PLAIN).unwrap();
        assert!(part < score("highfixci", "fix", &PLAIN).unwrap());
        assert_eq!(score("prefix-pre", "pre", &Counts { begins: 90, ..PLAIN }), Some(90 + 7));
        assert_eq!(score("aprefix-pre", "pre", &PLAIN), Some(20 + 8 * 2 + 8));
    }

    #[test]
    fn letters_that_stand_together_are_nearer_than_letters_apart() {
        assert!(in_order("ghfixci", "gfc").unwrap() < in_order("github-fix-ci", "gfc").unwrap());
        let found = |name: &str| score(name, "gfc", &NAME).is_some();
        assert_eq!(["gh-fix-ci", "github", "agent-browser"].map(found), [true, false, false]);
    }

    #[test]
    fn what_is_typed_with_its_marks_is_nearer_so_and_what_has_them_is_found_without() {
        assert!(score("résumé", "résumé", &NAME) < score("Résumé", "resume", &NAME));
        assert_eq!(score("resume", "résumé", &NAME), None);
        assert!(score("Ekran görüntüsü çek", "goruntu", &ABOUT).is_some() && score("ÖZET ÇIKAR", "özet", &ABOUT).is_some());
        assert_eq!((score("", "a", &NAME), score("a", "", &NAME)), (None, None));
    }
}
