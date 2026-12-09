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
