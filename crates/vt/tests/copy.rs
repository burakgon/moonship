//! Copy mode goes through the same cells on the screen and once in history.

use std::time::{Duration, Instant};
use vt::{Found, Motion::*, Screen, Shape};

fn screen(cols: u16, rows: u16, text: &str) -> Screen {
    let mut s = Screen::new(cols, rows);
    s.feed(text.as_bytes());
    s
}

#[test]
fn characters_go_by_whole_cells_and_rows_by_column() {
    for s in [screen(8, 3, "a日b\r\nx日\r\nend"), screen(8, 1, "a日b\r\nx日\r\nend")] {
        assert_eq!(s.copy_rows(), (0, 3));
        for (from, motion, count, want) in [
            ((0, 2), Stay, 1, (0, 1)), ((0, 1), Right, 1, (0, 3)), ((0, 3), Left, 1, (0, 1)),
            ((0, 0), Right, 2, (0, 3)), ((0, 3), Left, 2, (0, 0)), ((1, 7), Right, 1, (1, 7)),
            ((1, 0), Left, 1, (1, 0)), ((0, 0), Right, u32::MAX, (0, 7)), ((2, 7), Left, u32::MAX, (2, 0)),
            ((2, 2), Up, 1, (1, 1)), ((0, 3), Down, 0, (1, 3)), ((0, 3), Down, u32::MAX, (2, 3)),
            ((2, 5), Up, u32::MAX, (0, 5)), ((1, 5), HistoryTop, 1, (0, 5)), ((0, 5), HistoryBottom, 1, (2, 5)),
        ] {
            assert_eq!(s.copy_motion(from, motion, count, ""), want, "{from:?} {count} {motion:?}");
        }
    }
}

#[test]
fn line_ends_and_indentation_belong_to_the_row_under_the_cursor() {
    for s in [screen(6, 4, " abcde  b日 \r\n   \r\n"), screen(6, 1, " abcde  b日 \r\n   \r\n")] {
        for (row, first, last) in [(0, 1, 5), (1, 2, 3), (2, 0, 0), (3, 0, 0)] {
            assert_eq!(s.copy_motion((row, 4), LineStart, 1, ""), (row, 0));
            assert_eq!(s.copy_motion((row, 4), FirstNonBlank, 1, ""), (row, first));
            assert_eq!(s.copy_motion((row, 1), LineEnd, 1, ""), (row, last));
        }
        assert_eq!(s.copy_motion((0, 2), HistoryBottom, 1, ""), (3, 2));
    }
}

#[test]
fn words_skip_blank_rows_and_big_words_keep_their_punctuation() {
    let input = "  a_b..c d\r\n\r\n  —e/f";
    for s in [screen(12, 3, input), screen(12, 1, input)] {
        for (motion, steps) in [
            (WordForward, &[(0, 2), (0, 5), (0, 7), (0, 9), (2, 2), (2, 4), (2, 5)][..]),
            (BigWordForward, &[(0, 2), (0, 9), (2, 2)]),
            (WordEnd, &[(0, 4), (0, 6), (0, 7), (0, 9), (2, 3), (2, 4), (2, 5)]),
            (BigWordEnd, &[(0, 7), (0, 9), (2, 5)]),
            (WordBackward, &[(2, 5), (2, 4), (2, 2), (0, 9), (0, 7), (0, 5), (0, 2)]),
            (BigWordBackward, &[(2, 2), (0, 9), (0, 2)]),
        ] {
            let start = if matches!(motion, WordBackward | BigWordBackward) { (2, 10) } else { (0, 0) };
            for (i, &want) in steps.iter().enumerate() {
                assert_eq!(s.copy_motion(start, motion, i as u32 + 1, ""), want, "{motion:?} {i}");
            }
            assert_eq!(s.copy_motion(start, motion, u32::MAX, ""), *steps.last().unwrap());
        }
        assert_eq!(s.copy_motion((0, 3), WordBackward, 1, ""), (0, 2));
        assert_eq!(s.copy_motion((0, 3), WordEnd, 1, ""), (0, 4));
        assert_eq!(s.copy_motion((0, 3), WordForward, 1, ""), (0, 5));
    }
}

#[test]
fn a_word_continues_across_a_wrap_even_when_a_wide_character_left_a_space() {
    for s in [screen(5, 4, "abcd日xyz next\r\nx"), screen(5, 2, "abcd日xyz next\r\nx")] {
        assert_eq!(s.copy_motion((0, 1), WordEnd, 1, ""), (1, 4));
        assert_eq!(s.copy_motion((0, 0), WordForward, 1, ""), (2, 1));
        assert_eq!(s.copy_motion((2, 1), WordBackward, 1, ""), (0, 0));
        assert_eq!(s.copy_motion((1, 3), BigWordBackward, 1, ""), (0, 0));
        assert_eq!(s.copy_motion((2, 1), BigWordForward, 1, ""), (3, 0));
    }
}

#[test]
fn a_paragraph_goes_to_the_next_blank_row_in_the_same_column() {
    let s = screen(10, 2, "one\r\n\x1b[41m   \x1b[m\r\n\r\nword\r\nnext\r\n\r\nend");
    assert_eq!(s.copy_motion((0, 2), ParagraphForward, 1, ""), (1, 2));
    assert_eq!(s.copy_motion((0, 2), ParagraphForward, 2, ""), (2, 2));
    assert_eq!(s.copy_motion((0, 2), ParagraphForward, u32::MAX, ""), (5, 2));
    assert_eq!(s.copy_motion((6, 4), ParagraphBackward, 2, ""), (2, 4));
    assert_eq!(s.copy_motion((1, 2), ParagraphBackward, 1, ""), (1, 2));
    assert_eq!(s.copy_motion((6, 2), ParagraphForward, 1, ""), (6, 2));
}

#[test]
fn paragraphs_find_the_same_blanks_when_every_row_is_styled() {
    let rows = [
        "\x1b[31ma\x1b[32mb", "\x1b[41m   ", "\x1b[4:3;38;2;12;24;36m   text",
        "\x1b[42m\u{3000}", "\x1b[35m日本", "\x1b[43m\x1b]8;;https://example.org\x1b\\   \x1b]8;;\x1b\\",
        "\x1b[32m  \x1b[36mword", "\x1b[41m\u{a0}", "\x1b[31mend",
    ];
    let text = rows.join("\x1b[m\r\n");
    for s in [screen(12, 9, &text), screen(12, 1, &text)] {
        for (i, row) in [1, 3, 5, 7].into_iter().enumerate() {
            assert_eq!(s.copy_motion((0, 3), ParagraphForward, i as u32 + 1, ""), (row, 3));
            assert_eq!(s.copy_motion((8, 3), ParagraphBackward, 4 - i as u32, ""), (row, 3));
        }
    }
}

#[test]
fn jumps_and_stops_short_cross_wraps_but_never_cross_a_line_end() {
    for s in [screen(5, 4, "ab:c日:xy:z\r\n!"), screen(5, 2, "ab:c日:xy:z\r\n!")] {
        let jump = |from, forward, till, count, text| s.copy_motion(from, Char { forward, till }, count, text);
        assert_eq!(jump((0, 0), true, false, 1, ":"), (0, 2));
        assert_eq!(jump((0, 2), true, false, 1, ":"), (1, 2));
        assert_eq!(jump((0, 0), true, false, 2, ":"), (1, 2));
        assert_eq!(jump((2, 1), false, false, 2, ":"), (1, 2));
        assert_eq!(jump((0, 0), true, true, 2, ":"), (1, 0));
        assert_eq!(jump((2, 1), false, true, 1, ":"), (1, 3));
        assert_eq!(jump((0, 1), true, true, 1, ":"), (1, 0));
        assert_eq!(jump((0, 0), true, true, 1, "日"), (0, 3));
        assert_eq!(jump((1, 4), false, true, 1, "c"), (1, 0));
        assert_eq!(jump((0, 0), true, false, 1, "!"), (0, 0));
        assert_eq!(jump((3, 0), false, false, 1, "z"), (3, 0));
        assert_eq!(jump((0, 0), true, false, u32::MAX, ":"), (2, 0));
    }
    let short = screen(12, 1, "abc");
    assert_eq!(short.copy_motion((0, 9), Char { forward: false, till: true }, 1, "c"), (0, 3));
    assert_eq!(short.copy_motion((0, 0), Char { forward: true, till: false }, 1, " "), (0, 0));
    let s = screen(14, 1, "a 👩‍💻 e\u{301} z");
    assert_eq!(s.copy_motion((0, 0), Char { forward: true, till: false }, 1, "👩‍💻"), (0, 2));
    assert_eq!(s.copy_motion((0, 8), Char { forward: false, till: false }, 1, "e\u{301}"), (0, 5));
}

#[test]
fn copied_cells_and_rows_join_wraps_and_a_rectangle_keeps_each_row() {
    let input = "abcd日ef\r\n\x1b[32ma日本\x1b[m\r\n\r\n12345";
    for s in [screen(5, 5, input), screen(5, 1, input), screen(5, 4, input)] {
        for (a, b, shape, want) in [
            ((0, 3), (1, 1), Shape::Cells, "d日"),
            ((0, 3), (1, 1), Shape::Rows, "abcd日ef"),
            ((0, 1), (1, 2), Shape::Block, "bc\n日e"),
            ((2, 2), (4, 3), Shape::Block, "日本\n\n34"),
            ((2, 3), (4, 2), Shape::Block, "日本\n\n34"),
            ((2, 2), (2, 2), Shape::Cells, "日"),
            ((2, 2), (4, 1), Shape::Cells, "日本\n\n12"),
            ((1, 2), (2, 2), Shape::Rows, "日ef\na日本"),
            ((0, 4), (4, 0), Shape::Rows, "abcd日ef\na日本\n\n12345"),
        ] {
            assert_eq!(s.copy_text(a, b, shape), want, "{a:?} {b:?} {shape:?}");
            assert_eq!(s.copy_text(b, a, shape), want);
        }
    }
    let s = screen(4, 1, "abc def\r\n👩‍💻a ");
    assert_eq!(s.copy_text((0, 0), (2, 3), Shape::Cells), "abc def\n👩‍💻a");
}

#[test]
fn only_the_rows_still_kept_or_the_alternate_screen_can_be_read() {
    let mut s = screen(8, 2, "zero\r\none\r\ntwo\r\nthree\r\nfour");
    s.set_history_lines(1);
    assert_eq!(s.copy_rows(), (2, 5));
    assert_eq!(s.copy_motion((0, 1), Up, 1, ""), (2, 1));
    assert_eq!(s.copy_motion((u64::MAX, usize::MAX), Stay, 1, ""), (4, 7));
    assert_eq!(s.copy_text((0, 0), (99, 99), Shape::Rows), "two\nthree\nfour");
    s.feed(b"\x1b[?1049h\x1b[Halt\r\nrow");
    assert_eq!(s.copy_rows(), (3, 5));
    assert_eq!(s.copy_motion((3, 0), WordBackward, 1, ""), (3, 0));
    assert_eq!(s.copy_text((0, 0), (99, 99), Shape::Cells), "alt\nrow");
    // The history can be shown over it, and is copied as it was.
    assert_eq!(s.history_text((0, 0), (99, 99), Shape::Cells), "two\nthree\nfour");
    assert_eq!(s.history_text((2, 1), (3, 2), Shape::Cells), "wo\nthr");
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.history_text((0, 0), (99, 99), Shape::Cells), s.copy_text((0, 0), (99, 99), Shape::Cells));
    assert_eq!(s.copy_rows(), (2, 5));
}

#[test]
fn rows_no_longer_kept_are_left_out_of_what_is_copied() {
    let mut s = screen(8, 2, "zero\r\none\r\ntwo\r\nthree\r\nfour");
    s.set_history_lines(1);
    assert_eq!(s.copy_rows(), (2, 5));
    for (a, b, shape, want) in [
        ((0, 2), (1, 2), Shape::Cells, ""), ((0, 2), (1, 2), Shape::Block, ""), ((5, 0), (9, 3), Shape::Rows, ""),
        // What is left of it begins and ends with whole rows.
        ((0, 2), (2, 1), Shape::Cells, "tw"), ((1, 1), (3, 2), Shape::Cells, "two\nthr"), ((3, 2), (9, 1), Shape::Cells, "ree\nfour"),
        ((0, 1), (3, 2), Shape::Block, "wo\nhr"),
    ] {
        assert_eq!(s.copy_text(a, b, shape), want, "{a:?} {b:?} {shape:?}");
        assert_eq!(s.copy_text(b, a, shape), want);
    }
    s.feed(b"\x1b[3J");
    assert_eq!((s.copy_rows(), s.copy_text((2, 0), (2, 2), Shape::Cells)), ((3, 5), String::new()));
    s.feed(b"\x1b[?1049h\x1b[Halt");
    assert_eq!(s.copy_text((0, 0), (2, 7), Shape::Cells), "");
}

#[test]
fn copy_search_starts_beyond_the_cursor_and_wraps_in_the_screen_being_read() {
    let mut s = screen(6, 2, "Apple apple\r\nAPPLE\r\nend");
    let find = |s: &Screen, text: &str, from, back| s.start_copy_find(text, from, back).step(s, Duration::MAX).unwrap().found;
    let hit = |row| Some(Found { first: (row, 0), last: (row, 4) });
    assert_eq!(find(&s, "apple", (0, 0), false), hit(1));
    assert_eq!(find(&s, "apple", (1, 3), true), hit(0));
    assert_eq!(find(&s, "apple", (0, 0), true), hit(2));
    assert_eq!(find(&s, "apple", (2, 0), false), hit(0));
    assert_eq!(find(&s, "Apple", (1, 0), false), hit(0));
    assert_eq!(find(&s, "LE ap", (2, 0), false), None);
    assert_eq!(find(&s, "le ap", (2, 0), false), Some(Found { first: (0, 3), last: (1, 1) }));
    s.feed(b"\x1b[?1049h\x1b[Halt");
    assert_eq!(find(&s, "apple", (3, 0), true), None);
    assert_eq!(find(&s, "alt", (3, 0), false), Some(Found { first: (2, 0), last: (2, 2) }));
    assert!(s.find("apple", (0, 0), false).is_some());
    let wide = screen(10, 2, "日i\r\n日İ");
    assert_eq!(find(&wide, "日", (1, 1), true), Some(Found { first: (0, 0), last: (0, 1) }));
    assert_eq!(find(&wide, "日i", (1, 2), true), Some(Found { first: (0, 0), last: (0, 2) }));
    assert_eq!(find(&wide, "日i", (0, 0), false), Some(Found { first: (1, 0), last: (1, 2) }));
}

#[test]
fn copy_find_and_scrollback_agree_on_rows_printed_straight_into_history() {
    // Three lines in history and a fourth that wraps onto the screen.
    // The colored blank, the space before one wrap and the long cluster
    // must survive both the first read and a checkpoint.
    let mut s = Screen::new(10, 4);
    s.set_history_lines(3);
    s.feed(b"\x1b[4H");
    s.feed(concat!(
        "\x1b[4:3;38;2;12;24;36mhit 日本\x1b[m\r\n\x1b[41m  \u{3000}\x1b[0m\r\n",
        "123456789 hit!\r\nabcdefghijhit\r\n",
    ).as_bytes());
    // First read the wrap while both rows are visible. Now let just
    // its first row scroll off, after the read has populated its cells.
    assert_eq!(s.copy_text((7, 8), (8, 2), Shape::Cells), "ijhit");
    s.feed("e\u{301} 👩🏽‍💻\r\n最後 hit\r\n".as_bytes());
    let check = |s: &Screen| {
        assert_eq!((s.copy_rows(), s.history_total()), ((3, 12), 8));
        assert_eq!(s.copy_motion((3, 1), ParagraphForward, 1, ""), (4, 1));
        assert_eq!(s.copy_motion((7, 1), ParagraphBackward, 1, ""), (4, 1));
        assert_eq!(s.copy_motion((5, 0), WordForward, 1, ""), (6, 0));
        assert_eq!(s.copy_motion((7, 8), Char { forward: true, till: false }, 1, "t"), (8, 2));
        assert_eq!(s.copy_text((8, 2), (5, 8), Shape::Cells), "9 hit!\nabcdefghijhit");
        assert_eq!(s.copy_text((8, 1), (10, 3), Shape::Block), "it\n 👩🏽‍💻\n最後");
        let found = |first, last| Some(Found { first, last });
        let search = |from, back| s.start_copy_find("hit", from, back).step(s, Duration::MAX).unwrap().found;
        assert_eq!(search((8, 1), true), found((6, 0), (6, 2)));
        assert_eq!(search((10, 5), false), found((3, 0), (3, 2)));
        assert_eq!(s.find("9 hit", (3, 0), false), found((5, 8), (6, 2)));
        assert_eq!(s.find("jhit", (3, 0), false), found((7, 9), (8, 2)));
        assert_eq!(s.find_count("hit", (6, 0), false), vt::FindCount { found: found((6, 0), (6, 2)), index: 3, total: 4 });
        assert_eq!(s.history(), ["hit 日本", "", "123456789", "hit!", "abcdefghij"]);
        assert_eq!(s.rows(), ["hit", "e\u{301} 👩🏽‍💻", "最後 hit", ""]);
        let text = "hit 日本\n\n123456789 hit!\nabcdefghijhit\ne\u{301} 👩🏽‍💻\n最後 hit";
        assert_eq!(s.all_text(), text);
        assert_eq!(s.copy_text((3, 0), (10, 9), Shape::Rows), text);
        let mut page = Screen::new(10, 4);
        page.feed(&s.viewport(3));
        assert_eq!(page.line(0)[0].style.underline, vt::Underline::Curly);
        assert_ne!(page.line(1)[0].style.bg, vt::Color::DEFAULT);
        assert_eq!(page.all_text(), "hit 日本\n\n123456789 hit!");
        let mut page = Screen::new(10, 4);
        page.feed(&s.viewport(7));
        assert_eq!(page.all_text(), "abcdefghijhit\ne\u{301} 👩🏽‍💻\n最後 hit");
    };
    check(&s);
    let mut restored = Screen::new(10, 4);
    restored.feed(&s.snapshot());
    restored.number_history_from(s.history_start());
    check(&restored);
}

#[test]
#[ignore = "a measurement: cargo test --release -p vt --test copy -- --ignored --nocapture"]
fn going_through_a_full_history_and_copying_it() {
    let mut s = Screen::new(200, 24);
    s.set_history_lines(100_000);
    let batch = format!("{}\r\n", "word ".repeat(40)).repeat(1000);
    for _ in 0..50 {
        s.feed(batch.as_bytes());
    }
    let (first, end) = s.copy_rows();
    let start = Instant::now();
    assert_eq!(s.copy_motion((first, 0), ParagraphForward, 1, ""), (end - 1, 0));
    let paragraph = start.elapsed();
    let start = Instant::now();
    let text = s.copy_text((first, 0), (end - 1, 0), Shape::Rows);
    println!("{} rows, {} bytes, paragraph {paragraph:?}, copy {:?}", end - first, text.len(), start.elapsed());
    assert_eq!(text.trim_end_matches('\n'), s.all_text());
}
