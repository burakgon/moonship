//! Text found in a screen's history and main screen, as a find bar asks
//! for it: rows numbered as `history_total` numbers them, a line at a time,
//! the rows autowrap made of a line one.

use std::time::Duration;
use vt::{FindCount, Found, Screen};

/// A screen of `cols` by `rows` that has been sent `bytes`.
fn screen(cols: u16, rows: u16, bytes: &[u8]) -> Screen {
    let mut s = Screen::new(cols, rows);
    s.feed(bytes);
    s
}

/// The row after the main screen's last: everything is before it.
fn end(s: &Screen) -> (u64, usize) {
    (s.history_total() + u64::from(s.size().1), 0)
}

fn found(first: (u64, usize), last: (u64, usize)) -> Option<Found> {
    Some(Found { first, last })
}

#[test]
fn text_on_the_screen_is_found_where_it_is() {
    let s = screen(20, 3, b"hello world\r\nworld");
    // Backwards: the last that starts before.
    assert_eq!(s.find("world", end(&s), true), found((1, 0), (1, 4)));
    assert_eq!(s.find("world", (1, 0), true), found((0, 6), (0, 10)));
    assert_eq!(s.find("world", (0, 6), true), None);
    // Forwards: the first that starts at or after.
    assert_eq!(s.find("world", (0, 0), false), found((0, 6), (0, 10)));
    assert_eq!(s.find("world", (0, 6), false), found((0, 6), (0, 10)));
    assert_eq!(s.find("world", (0, 7), false), found((1, 0), (1, 4)));
    assert_eq!(s.find("world", (1, 1), false), None);
    assert_eq!(s.find("moon", end(&s), true), None);
    assert_eq!(s.find("moon", (0, 0), false), None);
}

#[test]
fn text_that_scrolled_off_the_top_is_found_in_the_history() {
    // Five lines on a screen of two rows: three went to the history.
    let s = screen(10, 2, b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
    assert_eq!((s.history_start(), s.history_total()), (0, 3));
    assert_eq!(s.find("two", end(&s), true), found((1, 0), (1, 2)));
    assert_eq!(s.find("o", (1, 2), true), found((0, 0), (0, 0)));
    assert_eq!(s.find("o", (1, 2), false), found((1, 2), (1, 2)));
    assert_eq!(s.find("o", (1, 3), false), found((3, 1), (3, 1)));
    assert_eq!(s.find("fi", (0, 0), false), found((4, 0), (4, 1)));
    // Rows the history forgot are not searched; the numbers go on.
    let mut s = screen(10, 2, b"");
    s.set_history_lines(2);
    s.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
    assert_eq!(s.history_start(), 1);
    assert_eq!(s.find("one", end(&s), true), None);
    assert_eq!(s.find("one", (0, 0), false), None);
    assert_eq!(s.find("two", end(&s), true), found((1, 0), (1, 2)));
    assert_eq!(s.find("two", (0, 0), false), found((1, 0), (1, 2)));
}

#[test]
fn text_autowrap_took_on_to_the_next_row_is_found_across_it() {
    let wrapped = b"0123456789abc";
    let s = screen(10, 3, wrapped);
    assert_eq!(s.find("89ab", end(&s), true), found((0, 8), (1, 1)));
    // And in the history, which keeps its rows as bytes.
    let s = screen(10, 3, &[&wrapped[..], b"\r\n\r\n\r\n\r\n"].concat());
    assert_eq!(s.history_total(), 3);
    assert_eq!(s.find("89ab", end(&s), true), found((0, 8), (1, 1)));
    // A line that goes on from the history into the screen.
    let s = screen(10, 2, b"0123456789abcdefghijXY");
    assert_eq!(s.history_total(), 1);
    assert_eq!(s.find("9abc", end(&s), true), found((0, 9), (1, 2)));
    assert_eq!(s.find("jX", (0, 0), false), found((1, 9), (2, 0)));
    // Blanks within a row that goes on are the line's.
    let blanks = b"ab\x1b[10Gcd\r\n\r\n\r\n\r\n";
    for s in [screen(10, 3, &blanks[..9]), screen(10, 3, blanks)] {
        assert_eq!(s.find("cd", (0, 0), false), found((0, 9), (1, 0)));
        assert_eq!(s.find(&format!("b{}c", " ".repeat(7)), (0, 0), false), found((0, 1), (0, 9)));
        assert_eq!(s.find(&format!("b{}c", " ".repeat(6)), (0, 0), false), None);
    }
    // A line that ends does not go on in the next row.
    let s = screen(10, 3, b"foo\r\nbar");
    assert_eq!(s.find("foobar", end(&s), true), None);
    assert_eq!(s.find("foo bar", end(&s), true), None);
}

#[test]
fn a_wide_character_is_found_in_both_its_cells() {
    let s = screen(10, 3, "日本語".as_bytes());
    assert_eq!(s.find("本", end(&s), true), found((0, 2), (0, 3)));
    assert_eq!(s.find("本語", end(&s), true), found((0, 2), (0, 5)));
    // One that went whole to the next row left a blank that is no text,
    // on the screen and in the history.
    let spacer = "abcd日\r\n\r\n\r\n\r\n".as_bytes();
    for s in [screen(5, 3, &spacer[..7]), screen(5, 3, spacer)] {
        assert_eq!(s.find("d日", (0, 0), false), found((0, 3), (1, 1)));
        assert_eq!(s.find("d 日", (0, 0), false), None);
    }
}

#[test]
fn letters_are_found_in_either_case_unless_a_capital_is_asked_for() {
    let s = screen(40, 3, b"Hello HELLO hello");
    assert_eq!(s.find("hello", end(&s), true), found((0, 12), (0, 16)));
    assert_eq!(s.find("hello", (0, 12), true), found((0, 6), (0, 10)));
    assert_eq!(s.find("Hello", (0, 12), true), found((0, 0), (0, 4)));
    assert_eq!(s.find("Hello", (0, 1), false), None);
    // I is found as i or ı, and İ as i, for Turkish; ı is not i.
    let s = screen(40, 3, "IRMAK ırmak İSTANBUL".as_bytes());
    assert_eq!(s.find("ırmak", end(&s), true), found((0, 6), (0, 10)));
    assert_eq!(s.find("ırmak", (0, 6), true), found((0, 0), (0, 4)));
    assert_eq!(s.find("irmak", end(&s), true), found((0, 0), (0, 4)));
    assert_eq!(s.find("istanbul", end(&s), true), found((0, 12), (0, 19)));
    // And in the history.
    let s = screen(40, 2, "IRMAK\r\n\r\n\r\n".as_bytes());
    assert_eq!(s.find("ırmak", end(&s), true), found((0, 0), (0, 4)));
}

#[test]
fn nothing_is_found_for_blanks_alone() {
    let s = screen(10, 3, b"a  b");
    assert_eq!(s.find("", end(&s), true), None);
    assert_eq!(s.find("  ", end(&s), true), None);
    assert_eq!(s.find("a  b", end(&s), true), found((0, 0), (0, 3)));
    // Blanks that end a line are none of its text, as a selection copies it.
    assert_eq!(s.find("b ", end(&s), true), None);
    assert_eq!(s.find("a ", end(&s), true), found((0, 0), (0, 1)));
}

/// How long finding takes in a history as full as it is kept by default:
/// 8 MiB of long colored lines, searched through for text it has not, and
/// for text near its end.
#[test]
#[ignore = "a measurement: cargo test --release -p vt --test find -- --ignored --nocapture"]
fn measure_finding_in_a_full_history() {
    let mut s = Screen::new(200, 50);
    let mut line = 0;
    while s.history_len() < 9000 || line < 12_000 {
        let words: String = (0..60).map(|w| format!("\x1b[3{}mword{}-{} ", (line + w) % 8, line % 97, w)).collect();
        s.feed(format!("{words}\x1b[0m\r\n").as_bytes());
        line += 1;
    }
    let bytes: usize = (0..s.history_len()).map(|i| s.history_line(i).len()).sum();
    println!("{} rows kept, {} cells", s.history_len(), bytes);
    // And all of its text, as Select All copies it.
    let started = std::time::Instant::now();
    let all = s.all_text();
    println!("all its text: {} bytes in {:.1} ms", all.len(), started.elapsed().as_secs_f64() * 1e3);
    for (text, wanted) in [("not-there", false), ("word11-59", true), ("WORD", false)] {
        let started = std::time::Instant::now();
        let found = s.find(text, end(&s), true);
        println!("find       {text:>10}: {:?} in {:.2} ms", found.map(|f| f.first), started.elapsed().as_secs_f64() * 1e3);
        assert_eq!(found.is_some(), wanted);
    }
    for text in ["not-there", "WORD", "worr", "m", "word11-59", "word", "w"] {
        let started = std::time::Instant::now();
        let counted = s.find_count(text, end(&s), true);
        let full = started.elapsed().as_secs_f64() * 1e3;
        // Also measure incremental stepping with a 1 ms per-turn budget.
        let mut finder = s.start_find(text, end(&s), true, true);
        let (mut steps, mut worst) = (0usize, 0.0f64);
        let inc = loop {
            let t = std::time::Instant::now();
            let done = finder.step(&s, Duration::from_millis(1));
            worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
            steps += 1;
            if let Some(done) = done {
                break done;
            }
        };
        assert_eq!(inc, counted);
        println!("find_count {text:>10}: {}/{} in {:.2} ms (inc: {steps} steps, max {:.2} ms)", counted.index, counted.total, full, worst);
    }
    // Plain ASCII full 8 MiB history (no SGR escapes).
    let mut plain = Screen::new(200, 50);
    let mut line = 0;
    while plain.history_len() < 40_000 && line < 10_000 {
        let words: String = (0..100).map(|w| format!("word{}-{} ", line % 97, w)).collect();
        plain.feed(format!("{words}\r\n").as_bytes());
        line += 1;
    }
    let plain_cells: usize = (0..plain.history_len()).map(|i| plain.history_line(i).len()).sum();
    println!("plain: {} rows kept, {} cells", plain.history_len(), plain_cells);
    for text in ["not-there", "worr", "word11-59", "word"] {
        let started = std::time::Instant::now();
        let counted = plain.find_count(text, end(&plain), true);
        println!("plain      {text:>10}: {}/{} in {:.2} ms", counted.index, counted.total, started.elapsed().as_secs_f64() * 1e3);
    }
    // Non-ASCII UTF-8 full 8 MiB history.
    let mut utf8 = Screen::new(200, 50);
    let mut line = 0;
    while line < 10_000 {
        let words: String = (0..30).map(|w| format!("ırmak{}-{} 日本語 ", line % 97, w)).collect();
        utf8.feed(format!("{words}\r\n").as_bytes());
        line += 1;
    }
    println!("utf8: {} rows kept", utf8.history_len());
    for text in ["not-there", "ırmak", "日本語"] {
        let started = std::time::Instant::now();
        let counted = utf8.find_count(text, end(&utf8), true);
        let full = started.elapsed().as_secs_f64() * 1e3;
        let mut finder = utf8.start_find(text, end(&utf8), true, true);
        let (mut steps, mut worst) = (0usize, 0.0f64);
        let inc = loop {
            let t = std::time::Instant::now();
            let done = finder.step(&utf8, Duration::from_millis(1));
            worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
            steps += 1;
            if let Some(done) = done {
                break done;
            }
        };
        assert_eq!(inc, counted);
        println!("utf8       {text:>10}: {}/{} in {:.2} ms (inc: {steps} steps, max {:.2} ms)", counted.index, counted.total, full, worst);
    }
}

#[test]
fn the_alternate_screen_is_searched_in_the_place_of_the_one_it_hides() {
    let mut s = screen(20, 3, b"an old line\r\ntwo\r\nthree\r\na line\x1b[?1049h\x1b[2;1Hits line");
    assert_eq!(s.history_total(), 1);
    // By the numbers its rows are shown at: its second is the third there is.
    assert_eq!(s.find("line", end(&s), true), found((2, 4), (2, 7)));
    assert_eq!(s.find("line", (1, 0), false), found((2, 4), (2, 7)));
    assert_eq!(s.find_count("line", end(&s), true), FindCount { found: found((2, 4), (2, 7)), index: 1, total: 2 });
    // The history before it too, but nothing of what cannot be shown now.
    assert_eq!(s.find_count("line", (2, 4), true), FindCount { found: found((0, 7), (0, 10)), index: 2, total: 2 });
    assert_eq!(s.find_count("two", end(&s), true), FindCount { found: None, index: 0, total: 0 });
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.find_count("line", end(&s), true), FindCount { found: found((3, 2), (3, 5)), index: 1, total: 2 });
    assert_eq!(s.find_count("two", end(&s), true), FindCount { found: found((1, 0), (1, 2)), index: 1, total: 1 });
}

#[test]
fn a_line_of_the_history_does_not_go_on_in_the_alternate_screen() {
    // The first row of the line is in the history, its second on the main
    // screen, which the alternate one hides.
    let mut s = screen(5, 2, b"\x1b[31mhelloworld\x1b[m\r\nend\x1b[?1049h\x1b[Hworld");
    assert_eq!(s.history_total(), 1);
    assert_eq!(s.find_count("oworld", end(&s), true), FindCount { found: None, index: 0, total: 0 });
    assert_eq!(s.find_count("world", end(&s), true), FindCount { found: found((1, 0), (1, 4)), index: 1, total: 1 });
    assert_eq!(s.find_count("hello", end(&s), true), FindCount { found: found((0, 0), (0, 4)), index: 1, total: 1 });
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.find_count("oworld", end(&s), true), FindCount { found: found((0, 4), (1, 4)), index: 1, total: 1 });
}

#[test]
fn the_places_in_the_rows_shown_are_those_a_find_visits_there() {
    // The first two lines are in the history. Of those shown one goes on in
    // the next row, one is of wide characters and has two places that lie
    // over each other, and one is in capitals.
    let s = screen(10, 5, "apple\r\nan Apple\r\n0123456\x1b[31mapple\x1b[0m\r\naaa 日本\r\nAPPLE ap".as_bytes());
    assert_eq!(s.history_total(), 1);
    let visited = |text: &str| {
        let (mut from, mut all) = (end(&s), Vec::new());
        while let Some(place) = s.find(text, from, true) {
            from = place.first;
            all.insert(0, place);
        }
        all.retain(|place| place.first.0 >= s.history_total());
        all
    };
    for text in ["apple", "aa", "a", "日", "日本", "APPLE", "apple ", "pear", " ", ""] {
        assert_eq!(s.find_shown(text), visited(text), "{text:?}");
    }
    assert_eq!(s.find_shown("apple").len(), 3);
    assert_eq!(Some(s.find_shown("日本")[0]), found((4, 4), (4, 7)));
    // Of the alternate screen it is what that shows.
    let s = screen(20, 3, b"main\x1b[?1049halternate");
    assert_eq!(s.find_shown("main"), []);
    assert_eq!(Some(s.find_shown("alternate")[0]).map(|place| (place.first, place.last)), Some(((0, 4), (0, 12))));
}

fn counted(first: (u64, usize), last: (u64, usize), index: u32, total: u32) -> FindCount {
    FindCount { found: found(first, last), index, total }
}

#[test]
fn matches_are_counted_and_numbered_from_the_newest() {
    // Four matches across history and screen, two on the same line:
    // oldest to newest: (0,0), (1,0), (1,6), (4,3).
    let s = screen(20, 2, b"apple\r\napple apple\r\nother\r\nanother\r\nan apple");
    assert_eq!(s.history_total(), 3);
    // Backwards from the end: 1, 2, 3, 4, then none (still reporting total 4).
    assert_eq!(s.find_count("apple", end(&s), true), counted((4, 3), (4, 7), 1, 4));
    assert_eq!(s.find_count("apple", (4, 3), true), counted((1, 6), (1, 10), 2, 4));
    assert_eq!(s.find_count("apple", (1, 6), true), counted((1, 0), (1, 4), 3, 4));
    assert_eq!(s.find_count("apple", (1, 0), true), counted((0, 0), (0, 4), 4, 4));
    assert_eq!(s.find_count("apple", (0, 0), true), FindCount { found: None, index: 0, total: 4 });
    // Forwards from the start: 4, 3, 2, 1, then none (still reporting total 4).
    assert_eq!(s.find_count("apple", (0, 0), false), counted((0, 0), (0, 4), 4, 4));
    assert_eq!(s.find_count("apple", (0, 1), false), counted((1, 0), (1, 4), 3, 4));
    assert_eq!(s.find_count("apple", (1, 1), false), counted((1, 6), (1, 10), 2, 4));
    assert_eq!(s.find_count("apple", (1, 7), false), counted((4, 3), (4, 7), 1, 4));
    assert_eq!(s.find_count("apple", (4, 4), false), FindCount { found: None, index: 0, total: 4 });
    // Nothing found, or blanks alone: 0 of 0.
    assert_eq!(s.find_count("pear", end(&s), true), FindCount { found: None, index: 0, total: 0 });
    assert_eq!(s.find_count("   ", end(&s), true), FindCount { found: None, index: 0, total: 0 });
    assert_eq!(s.find_count("", end(&s), true), FindCount { found: None, index: 0, total: 0 });
}

#[test]
fn overlapping_wrapped_colored_and_unicode_matches_count_exact_visitable_places() {
    // Overlapping matches at distinct cells: "aa" in "aaa" has two places.
    let s = screen(10, 2, b"aaa\r\n\r\n\r\n");
    assert_eq!(s.find_count("aa", end(&s), true), counted((0, 1), (0, 2), 1, 2));
    assert_eq!(s.find_count("aa", (0, 1), true), counted((0, 0), (0, 1), 2, 2));

    // A match split by SGR color escapes and autowrap in the history.
    let s = screen(10, 2, b"01234567\x1b[31m89\x1b[32mab\x1b[0mc\r\n\r\n\r\n");
    assert_eq!(s.find_count("89ab", end(&s), true), counted((0, 8), (1, 1), 1, 1));

    // Turkish case folding and wide characters across wrapped history rows.
    let s = screen(10, 2, "IRMAK\r\nırmak\r\nİSTANBUL\r\nabcd日\r\n\r\n\r\n".as_bytes());
    assert_eq!(s.find_count("ırmak", end(&s), true), counted((1, 0), (1, 4), 1, 2));
    assert_eq!(s.find_count("ırmak", (1, 0), true), counted((0, 0), (0, 4), 2, 2));
    assert_eq!(s.find_count("i", end(&s), true), counted((2, 0), (2, 0), 1, 2));
    assert_eq!(s.find_count("i", (2, 0), true), counted((0, 0), (0, 0), 2, 2));
    assert_eq!(s.find_count("d日", end(&s), true), counted((3, 3), (3, 5), 1, 1));

    // Two combining marks in one cell start at the same cell and can only be
    // visited once, so they count as one place.
    let s = screen(10, 2, "e\u{301}\u{301} e\u{301}".as_bytes());
    assert_eq!(s.find_count("\u{301}", end(&s), true), counted((0, 2), (0, 2), 1, 2));
    assert_eq!(s.find_count("\u{301}", (0, 2), true), counted((0, 0), (0, 0), 2, 2));
    assert_eq!(s.find_count("\u{301}", (0, 0), true), FindCount { found: None, index: 0, total: 2 });

    // Rows forgotten from the history are not counted.
    let mut s = screen(10, 2, b"");
    s.set_history_lines(2);
    s.feed(b"hit\r\nhit\r\nhit\r\nhit\r\nhit");
    assert_eq!(s.history_start(), 1);
    assert_eq!(s.find_count("hit", end(&s), true), counted((4, 0), (4, 2), 1, 4));
    assert_eq!(s.find_count("hit", (0, 0), false), counted((1, 0), (1, 2), 4, 4));
}

#[test]
fn incremental_finding_matches_full_count_and_survives_output_resize_and_clear() {
    let mut s = screen(20, 2, b"");
    for i in 0..200 {
        s.feed(format!("\x1b[3{}mitem {i} apple\x1b[0m\r\n", i % 8).as_bytes());
    }
    let expected = s.find_count("apple", (150, 0), true);
    assert_eq!(expected.total, 200);
    assert_eq!(expected.index, 51);
    // Stepping with zero budget yields before finishing and still produces
    // the exact same count and place.
    let mut finder = s.start_find("apple", (150, 0), true, true);
    let mut steps = 0;
    let result = loop {
        steps += 1;
        if let Some(done) = finder.step(&s, Duration::ZERO) {
            break done;
        }
        assert!(steps < 1000, "incremental find did not terminate");
    };
    assert!(steps > 1, "expected incremental find to yield across steps");
    assert_eq!(result, expected);

    // Output arriving between steps leaves already-numbered history rows
    // intact and finishes cleanly.
    let mut finder = s.start_find("apple", (150, 0), true, true);
    assert!(finder.step(&s, Duration::ZERO).is_none());
    s.feed(b"fresh line\r\nmore output\r\n");
    let result = loop {
        if let Some(done) = finder.step(&s, Duration::ZERO) {
            break done;
        }
    };
    assert_eq!(result, expected);

    // Resizing mid-search restarts cleanly with the new row numbers.
    let mut finder = s.start_find("apple", (u64::MAX, 0), true, true);
    assert!(finder.step(&s, Duration::ZERO).is_none());
    s.resize(10, 2);
    let after_resize = s.find_count("apple", (u64::MAX, 0), true);
    let result = loop {
        if let Some(done) = finder.step(&s, Duration::ZERO) {
            break done;
        }
    };
    assert_eq!(result, after_resize);

    // Clearing the history mid-search restarts cleanly and counts only what stays.
    let mut finder = s.start_find("apple", (u64::MAX, 0), true, true);
    assert!(finder.step(&s, Duration::ZERO).is_none());
    s.clear_history(true);
    let after_clear = s.find_count("apple", (u64::MAX, 0), true);
    let result = loop {
        if let Some(done) = finder.step(&s, Duration::ZERO) {
            break done;
        }
    };
    assert_eq!(result, after_clear);
}
