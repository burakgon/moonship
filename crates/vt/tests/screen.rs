//! The terminal engine's seam: bytes go in, the screen comes out.

use vt::Screen;

fn screen(cols: u16, rows: u16, bytes: &[u8]) -> Screen {
    let mut s = Screen::new(cols, rows);
    s.feed(bytes);
    s
}

#[test]
fn printable_text_appears_on_the_first_row() {
    assert_eq!(screen(10, 3, b"hello").rows(), ["hello", "", ""]);
}

#[test]
fn carriage_return_and_line_feed_start_the_next_row() {
    assert_eq!(screen(10, 3, b"one\r\ntwo").rows(), ["one", "two", ""]);
}

#[test]
fn text_that_reaches_the_right_edge_continues_on_the_next_row() {
    assert_eq!(screen(5, 3, b"abcdefg").rows(), ["abcde", "fg", ""]);
}

#[test]
fn a_line_feed_on_the_last_row_scrolls_the_top_row_into_history() {
    let s = screen(5, 2, b"1\r\n2\r\n3");
    assert_eq!(s.rows(), ["2", "3"]);
    assert_eq!(s.history(), ["1"]);
}

#[test]
fn cursor_position_moves_where_the_next_text_appears() {
    // CSI row ; column H, counted from 1.
    assert_eq!(screen(10, 3, b"\x1b[2;4Hx").rows(), ["", "   x", ""]);
}

#[test]
fn a_snapshot_fed_to_a_new_screen_restores_its_rows_history_and_cursor() {
    let original = screen(5, 2, b"1\r\n2\r\n3x");
    let mut restored = Screen::new(5, 2);
    restored.feed(&original.snapshot());
    restored.feed(b"y"); // lands where the cursor was
    assert_eq!(restored.rows(), ["2", "3xy"]);
    assert_eq!(restored.history(), ["1"]);
}

#[test]
fn a_snapshot_keeps_a_pending_wrap() {
    let original = screen(3, 2, b"abc");
    let mut restored = Screen::new(3, 2);
    restored.feed(&original.snapshot());
    restored.feed(b"d"); // wraps, as it would have on the original
    assert_eq!(restored.rows(), ["abc", "d"]);
}

#[test]
fn history_keeps_the_most_recent_ten_thousand_rows() {
    let mut s = Screen::new(10, 3);
    for n in 1..=20_000 {
        s.feed(format!("{n}\r\n").as_bytes());
    }
    assert_eq!(s.rows(), ["19999", "20000", ""]);
    let history = s.history();
    assert_eq!(history.len(), 10_000);
    assert_eq!((history[0].as_str(), history[9_999].as_str()), ("9999", "19998"));
}

#[test]
fn utf8_text_appears_whole_even_when_it_arrives_a_byte_at_a_time() {
    let mut s = Screen::new(10, 2);
    for byte in "héllo ✓".bytes() {
        s.feed(&[byte]);
    }
    assert_eq!(s.rows(), ["héllo ✓", ""]);
}

#[test]
fn malformed_utf8_shows_one_replacement_for_each_maximal_subpart() {
    // The examples of The Unicode Standard, section 3.9: tables 3-8 (mixed),
    // 3-10 (overlong forms), 3-11 (surrogates) and 3-12 (truncated sequences).
    let r = "\u{FFFD}";
    let cases: [(&[u8], String); 4] = [
        (b"\x61\xF1\x80\x80\xE1\x80\xC2\x62\x80\x63\x80\xBF\x64", format!("a{r}{r}{r}b{r}c{r}{r}d")),
        (b"\xC0\xAF\xE0\x80\xBF\xF0\x81\x82\x41", format!("{}A", r.repeat(8))),
        (b"\xED\xA0\x80\xED\xBF\xBF\xED\xAF\x41", format!("{}A", r.repeat(8))),
        (b"\xE1\x80\xE2\xF0\x91\x92\xF1\xBF\x41", format!("{}A", r.repeat(4))),
    ];
    for (bytes, expected) in cases {
        assert_eq!(screen(20, 1, bytes).rows(), [expected], "{bytes:02X?}");
    }
}

/// Everything a Screen shows: its rows, its history and its cursor.
fn observe(s: &Screen) -> impl PartialEq + std::fmt::Debug {
    (s.rows(), s.history(), s.cursor())
}

/// Bytes that exercise the engine; each is cut at every point in turn.
const CORPUS: &[(u16, u16, &[u8])] = &[
    (12, 3, "héllo ✓ wörld 🌕".as_bytes()),
    (10, 3, b"ab\x1b[2;3Hcd"),
    // A control inside a sequence acts at once; the sequence goes on.
    (10, 3, b"x\x1b[2;\n3Hy"),
    (5, 2, b"abcdefgh\r\nij"),
    // An abandoned sequence, and a malformed character.
    (10, 2, b"a\x1b[3\x18b\xe2\x82c"),
    // A sequence that went wrong is ignored up to its final byte.
    (10, 2, b"a\x1b[?1<2Hz"),
];

#[test]
fn a_snapshot_taken_between_any_two_bytes_continues_exactly_like_the_original() {
    for &(cols, rows, bytes) in CORPUS {
        for split in 0..=bytes.len() {
            let (before, after) = bytes.split_at(split);
            let mut original = Screen::new(cols, rows);
            original.feed(before);
            let mut rebuilt = Screen::new(cols, rows);
            rebuilt.feed(&original.snapshot());
            original.feed(after);
            rebuilt.feed(after);
            let input = String::from_utf8_lossy(bytes);
            assert_eq!(observe(&rebuilt), observe(&original), "{input:?} cut after {split} bytes");
        }
    }
}
