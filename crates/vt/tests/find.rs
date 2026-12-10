//! Text found in a screen's history and main screen, as a find bar asks
//! for it: rows numbered as `history_total` numbers them, a line at a time,
//! the rows autowrap made of a line one.

use vt::{Found, Screen};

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
        println!("{text:>10}: {:?} in {:.1} ms", found.map(|f| f.first), started.elapsed().as_secs_f64() * 1e3);
        assert_eq!(found.is_some(), wanted);
    }
}

#[test]
fn the_main_screen_is_searched_while_the_alternate_one_is_shown() {
    let s = screen(20, 3, b"main\x1b[?1049halternate");
    assert_eq!(s.find("main", end(&s), true), found((0, 0), (0, 3)));
    assert_eq!(s.find("alternate", end(&s), true), None);
}
