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
