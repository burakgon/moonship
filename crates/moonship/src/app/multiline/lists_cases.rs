//! What lists do under Return, Tab and Shift+Tab, case by case.
//!
//! T3 Code's cases, under the MIT License (see LICENSE-T3CODE), and some more.

use super::*;

fn apply(text: &str, edit: &Edit) -> String {
    let mut after = text.to_owned();
    after.replace_range(edit.cut.clone(), &edit.text);
    after
}

fn entered(text: &str, at: usize) -> (String, usize) {
    let edit = goes_on(text, at).unwrap_or_else(|| panic!("{text:?} at {at}"));
    (apply(text, &edit), edit.to)
}

fn tabbed(text: &str, from: usize, to: usize, out: bool) -> (String, usize) {
    let edit = moves(text, from, to, out).unwrap_or_else(|| panic!("{text:?} at {from} to {to}"));
    (apply(text, &edit), edit.to)
}

/// A Return at the end of the text.
#[test]
fn a_return_goes_on_with_the_next_sign() {
    for (text, after) in [
        ("- foo", "- foo\n- "),
        ("  * foo", "  * foo\n  * "),
        // A task is still to be done.
        ("- [x] done", "- [x] done\n- [ ] "),
        ("-  [x] done", "-  [x] done\n- [ ] "),
        ("-  [ ] ", ""),
        // A box more than four columns in is code set in, and no task's.
        ("*\t\t[ ] ", "*\t\t[ ] \n* "),
        ("1.", "1."),
        ("1.x", "1.x"),
        ("09. nine", "09. nine\n10. "),
        ("1234567890. foo", "1234567890. foo"),
        ("999999999. foo", "999999999. foo\n999999999. "),
        ("* * *", "* * *"),
    ] {
        let edit = goes_on(text, text.len());
        assert_eq!(edit.map_or_else(|| text.to_owned(), |edit| apply(text, &edit)), after, "{text:?}");
    }
    for (number, next) in [("1", "2"), ("9", "10"), ("007", "008")] {
        assert_eq!(super::after(number), next);
    }
}

#[test]
fn a_return_divides_an_item_and_leaves_the_tick_with_its_words() {
    assert_eq!(entered("1. foobar", 5), ("1. fo\n2. obar".into(), 9));
    let text = "1. [x] done\n2. next";
    let (after, caret) = entered(text, text.find("done").unwrap());
    assert_eq!(after, "1. [ ] \n2. [x] done\n3. next");
    assert_eq!(caret, after.find("done").unwrap());
    // Before its words, or in its sign, it divides nothing.
    assert_eq!(goes_on("1. foobar", 2), None);
    assert_eq!(goes_on("no item", 7), None);
}

#[test]
fn a_return_on_an_empty_item_leaves_the_list() {
    for (text, after) in [("1. foo\n2. ", "1. foo\n"), ("- ", ""), ("1)\t", ""), ("- [ ] ", ""), ("* [ ] ", ""), ("1. [x] a\n2. [ ] ", "1. [x] a\n")] {
        assert_eq!(entered(text, text.len()).0, after, "{text:?}");
    }
    // One under another goes a level out for each.
    let mut text = "1. parent\n   1. child\n      1. ".to_owned();
    for after in ["1. parent\n   1. child\n   2. ", "1. parent\n   1. child\n2. ", "1. parent\n   1. child\n"] {
        text = entered(&text, text.len()).0;
        assert_eq!(text, after);
    }
}

#[test]
fn what_came_after_an_empty_item_that_goes_out_is_under_it_and_begins_at_one() {
    for (text, after) in [
        ("1. Plan\n   1. First\n   2. \n   3. Third\n2. Next", "1. Plan\n   1. First\n2. \n   1. Third\n3. Next"),
        ("1. Plan\n   1) First\n   2) \n   3) Third", "1. Plan\n   1) First\n2. \n   1) Third"),
        ("9. Plan\n   1. First\n   2. \n   3. Third\n      - Deep", "9. Plan\n   1. First\n10. \n    1. Third\n       - Deep"),
    ] {
        assert_eq!(entered(text, text.find(" \n   3").unwrap() + 1).0, after, "{text:?}");
    }
}

#[test]
fn the_numbers_after_a_new_item_go_on_as_far_as_their_list_does() {
    for ends in ["", "1) other list"] {
        let text = format!("1. a\n2. b\n{ends}\n3. untouched");
        assert_eq!(entered(&text, text.find('\n').unwrap()).0, format!("1. a\n2. \n3. b\n{ends}\n3. untouched"));
    }
}

#[test]
fn tab_sets_an_item_in_to_the_words_above_it_and_shift_tab_out_again() {
    for (text, after) in [("1. parent\n2. child", "1. parent\n   1. child"), ("10. parent\n11. child", "10. parent\n    1. child")] {
        let at = text.rfind("child").unwrap() + 2;
        assert_eq!(tabbed(text, at, at, false), (after.into(), after.rfind("child").unwrap() + 2), "{text:?}");
    }
    for text in ["- parent\n- child", "1. parent\n2. child", "- parent\n  more of it\n- child"] {
        let at = text.rfind("child").unwrap() + 2;
        let (inner, caret) = tabbed(text, at, at, false);
        assert_eq!(tabbed(&inner, caret, caret, true), (text.into(), at), "{text:?}");
        // Under the last level there is none.
        assert_eq!(moves(&inner, caret, caret, false), None);
        assert_eq!(moves(text, at, at, true), None);
    }
}

#[test]
fn tab_moves_all_the_items_chosen() {
    let text = "- test\n- test\n- test\n  - test\n    - test";
    let end = text[7..].find('\n').unwrap() + 7;
    assert_eq!(tabbed(text, 0, end, false).0, "  - test\n  - test\n- test\n  - test\n    - test");
    for (text, from, after) in [
        ("- a\n* [ ] b\n+\tc", 2, "  - a\n  * [ ] b\n  +\tc"),
        ("- [ ] a\n- b\n", 6, "  - [ ] a\n  - b\n"),
        ("Notes:\n- a\n- b\n\n- c\n- d", 0, "Notes:\n  - a\n  - b\n\n  - c\n  - d"),
        ("-   a\n  - x\n- b\n- c", 13, "-   a\n  - x\n  - b\n  - c"),
        ("-   a\n- b\n- c\n\n- d", 7, "-   a\n    - b\n    - c\n\n  - d"),
    ] {
        assert_eq!(tabbed(text, from, text.len(), false), (after.into(), after.len()), "{text:?}");
    }
}

#[test]
fn what_is_chosen_goes_in_with_what_is_under_it_and_comes_out_the_same() {
    for (text, after) in [
        ("- a\n- b\n  - c\n- d", "- a\n  - b\n    - c\n- d"),
        ("- b\n```yaml\nsteps:\n  - c\n```", "  - b\n```yaml\nsteps:\n  - c\n```"),
        ("1. a\n2. b\n3. c\n4. d", "1. a\n   1. b\n   2. c\n2. d"),
        ("1. a\n2. b\n   1. x\n   2. y\n3. c", "1. a\n   1. b\n      1. x\n      2. y\n   2. c"),
    ] {
        let (inner, caret) = tabbed(text, text.find('b').unwrap(), text.find('c').unwrap() + 1, false);
        assert_eq!((inner.as_str(), caret), (after, after.find('c').unwrap() + 1), "{text:?}");
        assert_eq!(tabbed(&inner, inner.find('b').unwrap(), caret, true).0, text);
    }
    for (text, after) in [
        ("10. a\n- b\n  - c", "10. a\n    - b\n      - c"),
        ("- a\n  - b\n- c", "- a\n    - b\n  - c"),
        ("1. a\n2. b\n   1. c\n   2. d\n3. e", "1. a\n   1. b\n      1. c\n   2. d\n2. e"),
        // A tab behind the sign of one under another grows as it moves.
        ("- a\n- b\n  -\td\n    - c", "- a\n  - b\n    -\td\n        - c"),
    ] {
        assert_eq!(tabbed(text, text.find('b').unwrap(), text.find('c').unwrap() + 1, false).0, after, "{text:?}");
    }
}

#[test]
fn what_is_under_an_item_goes_along_as_its_number_gets_a_digit_more() {
    let text = "9. a\n   1. b\n      - c";
    assert_eq!(tabbed(text, text.find('b').unwrap(), text.len(), true).0, "9. a\n10. b\n    - c");
    let text = "8. Plan\n   1. Review\n9. Build\n   - Test";
    let from = text.find("Review").unwrap();
    assert_eq!(tabbed(text, from, from + "Review".len(), true).0, "8. Plan\n9. Review\n10. Build\n    - Test");
    let text = "1. a\n   1. b\n   10. c\n       - d\n2. e";
    assert_eq!(tabbed(text, text.find('b').unwrap(), text.find('d').unwrap() + 1, true).0, "1. a\n2. b\n3. c\n   - d\n4. e");
    // What ends at a line's start stays there, before its number.
    let text = "8. a\n   1. b\n9. c";
    let (after, caret) = tabbed(text, text.find('b').unwrap(), text.find('9').unwrap(), true);
    assert_eq!((after.as_str(), caret), ("8. a\n9. b\n10. c", after.find("10.").unwrap()));
}

#[test]
fn what_an_item_leaves_behind_as_it_goes_out_is_under_it_and_begins_at_one() {
    for (text, out, after) in [
        ("1. a\n   1. b\n   2. c\n   3. e\n2. d", "b", "1. a\n2. b\n   1. c\n   2. e\n3. d"),
        ("- a\n  1. b\n  2. c\n     - d", "b", "- a\n1. b\n   1. c\n      - d"),
        ("9. a\n   1. b\n   2. c\n      - d", "b", "9. a\n10. b\n    1. c\n       - d"),
        ("9. a\n   9. b\n   10. c\n   \t   - d", "b", "9. a\n10. b\n    1. c\n       - d"),
        // A tab keeps one beside another: as blanks a column further in it
        // would be under it.
        ("9. a\n   1. b\n   2. c\n      - d\n   \t   - e", "b", "9. a\n10. b\n    1. c\n       - d\n       - e"),
        ("9. a\n   1. b\n   2. c\n      - d\n   \t    - e", "b", "9. a\n10. b\n    1. c\n       - d\n       - e"),
        // One chosen with it goes out too, and leaves what is under it.
        ("- a\n  1. b\n  2. c\n     - d\n  3. e", "b\n  2. c", "- a\n1. b\n2. c\n     - d\n   1. e"),
    ] {
        let from = text.find(out).unwrap();
        assert_eq!(tabbed(text, from, from + out.len() - 1, true).0, after, "{text:?}");
    }
}

#[test]
fn what_was_under_an_item_that_goes_in_goes_on_counting_after_it() {
    for (text, after) in [
        ("1. a\n2. b\n   1. x\n   2. y\n3. c", "1. a\n   1. b\n   2. x\n   3. y\n2. c"),
        ("1. a\n   1. a1\n2. b\n   1. x\n   2. y\n3. c", "1. a\n   1. a1\n   2. b\n   3. x\n   4. y\n2. c"),
        ("1. a\n   8. a1\n2. b\n   1. x\n      - deep\n   2. y\n3. c", "1. a\n   8. a1\n   9. b\n   10. x\n       - deep\n   11. y\n2. c"),
        ("1. a\n2. b\n   1) x\n   2) y\n3. c", "1. a\n   1. b\n   1) x\n   2) y\n2. c"),
        ("1. a\n2. b\n   1. x\n   2. y\n\n3. c", "1. a\n   1. b\n   2. x\n   3. y\n\n3. c"),
        // Set in another way than its new neighbours, it is a list apart.
        ("1. a\n\t1. a1\n2. b\n    1. x\n    2. y\n3. c", "1. a\n\t1. a1\n\t2. b\n    1. x\n    2. y\n2. c"),
    ] {
        let at = text.find('b').unwrap() + 1;
        assert_eq!(tabbed(text, at, at, false), (after.into(), after.find('b').unwrap() + 1), "{text:?}");
    }
    for (text, after) in [
        ("1. a\n   1. a1\n2. b\n   1. x\n   2. y\n3. c", "1. a\n   1. a1\n   2. b\n      1. x\n   3. y\n2. c"),
        ("1. a\n   1. a1\n2. b\n\t1. x\n   2. y\n3. c", "1. a\n   1. a1\n   2. b\n       1. x\n   3. y\n2. c"),
        ("1. a\n     1. a1\n2. b\n\t1. x\n     2. y\n3. c", "1. a\n     1. a1\n     2. b\n         1. x\n     3. y\n2. c"),
    ] {
        assert_eq!(tabbed(text, text.find('b').unwrap(), text.find('x').unwrap() + 1, false), (after.into(), after.find('x').unwrap() + 1), "{text:?}");
    }
}

/// The same is chosen after a step, so that the next one goes further.
#[test]
fn what_was_chosen_stays_chosen() {
    let text = "- a\n- bée\n- c";
    let edit = moves(text, 6, text.len(), false).unwrap();
    let after = apply(text, &edit);
    assert_eq!(after, "- a\n  - bée\n  - c");
    assert_eq!(&after[edit.from..edit.to], "bée\n  - c");
    let edit = moves("- a\n- b", 0, 7, false).unwrap();
    assert_eq!((edit.from, edit.to), (0, 11));
}

/// Going over a list that is very long takes no time one would feel.
#[test]
fn a_very_long_list_goes_in_at_once() {
    let text = "- an item of a list that somebody pasted\n".repeat(20_000);
    let began = std::time::Instant::now();
    let edit = moves(&text, 0, text.len(), false).unwrap();
    assert_eq!(apply(&text, &edit).lines().filter(|line| line.starts_with("  - ")).count(), 20_000);
    let numbers: String = (1..5_000).map(|n| format!("{n}. an item\n")).collect();
    let after = entered(&numbers, "1. an item".len()).0;
    assert!(after.ends_with("\n5000. an item\n"));
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
}
