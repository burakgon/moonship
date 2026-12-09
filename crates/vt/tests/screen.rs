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

/// Everything a Screen shows: every cell of its rows and its history, and
/// its cursor.
fn observe(s: &Screen) -> impl PartialEq + std::fmt::Debug {
    let (cols, rows) = s.size();
    let lines: Vec<Vec<vt::Cell>> = (0..rows as usize).map(|r| s.line(r).to_vec()).collect();
    let history: Vec<Vec<vt::Cell>> = (0..s.history_len()).map(|i| s.history_line(i)).collect();
    (cols, lines, history, s.cursor())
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
    // Styles, in history and on screen, and the pen left set at the end.
    (6, 2, b"\x1b[1;38;2;10;20;30mab\x1b[4:3;58:5:9mcd\r\n\x1b[0;41m  e\x1b[49m\r\nf\x1b[7;92mg\x1b[38:5:200mhijkl\x1b[0;3m"),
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

#[test]
fn sgr_sets_the_style_of_the_text_that_follows() {
    use vt::{Attrs, Color, Style};
    let s = screen(10, 1, b"a\x1b[1;31mb\x1b[0mc");
    let bold_red = Style { fg: Color::Indexed(1), attrs: Attrs::BOLD, ..Style::default() };
    let styles: Vec<Style> = s.line(0)[..3].iter().map(|cell| cell.style).collect();
    assert_eq!(styles, [Style::default(), bold_red, Style::default()]);
}

#[test]
fn sgr_understands_every_attribute_color_form_and_reset() {
    use vt::{Attrs, Color, Style, Underline};
    let d = Style::default();
    let fg = |fg| Style { fg, ..d };
    let bg = |bg| Style { bg, ..d };
    let underline = |underline| Style { underline, ..d };
    let attrs = |attrs| Style { attrs, ..d };
    // ECMA-48 8.3.117, xterm's control sequences, and kitty's underline
    // extensions; colons separate sub-parameters (ITU T.416).
    let cases: Vec<(&str, Style)> = vec![
        ("1;2;3;5;7;8;9;53", attrs(Attrs::BOLD | Attrs::DIM | Attrs::ITALIC | Attrs::BLINK | Attrs::INVERSE | Attrs::HIDDEN | Attrs::STRIKE | Attrs::OVERLINE)),
        ("6", attrs(Attrs::BLINK)),
        ("4", underline(Underline::Single)),
        ("21", underline(Underline::Double)),
        ("4:0", d),
        ("4:1", underline(Underline::Single)),
        ("4:2", underline(Underline::Double)),
        ("4:3", underline(Underline::Curly)),
        ("4:4", underline(Underline::Dotted)),
        ("4:5", underline(Underline::Dashed)),
        ("1;2;22", d),
        ("3;23", d),
        ("4:3;24", d),
        ("5;25", d),
        ("7;27", d),
        ("8;28", d),
        ("9;29", d),
        ("53;55", d),
        ("1;0", d),
        ("1m\x1b[", d),
        ("32;45", Style { fg: Color::Indexed(2), bg: Color::Indexed(5), ..d }),
        ("92;105", Style { fg: Color::Indexed(10), bg: Color::Indexed(13), ..d }),
        ("38;5;208", fg(Color::Indexed(208))),
        ("48;5;17", bg(Color::Indexed(17))),
        ("38;2;1;2;3", fg(Color::Rgb(1, 2, 3))),
        ("48;2;4;5;6", bg(Color::Rgb(4, 5, 6))),
        ("38:5:208", fg(Color::Indexed(208))),
        ("38:2::1:2:3", fg(Color::Rgb(1, 2, 3))),
        ("38:2:0:1:2:3", fg(Color::Rgb(1, 2, 3))),
        ("38:2:1:2:3", fg(Color::Rgb(1, 2, 3))),
        ("58:2::9:8:7", Style { underline_color: Color::Rgb(9, 8, 7), ..d }),
        ("58;5;3", Style { underline_color: Color::Indexed(3), ..d }),
        ("58;5;3;59", d),
        ("31;39", d),
        ("41;49", d),
        // What follows a color is read as usual.
        ("38;5;1;1", Style { fg: Color::Indexed(1), attrs: Attrs::BOLD, ..d }),
        ("38:5:1;1", Style { fg: Color::Indexed(1), attrs: Attrs::BOLD, ..d }),
        ("38;2;1;2;3;4", Style { fg: Color::Rgb(1, 2, 3), underline: Underline::Single, ..d }),
    ];
    for (params, expected) in cases {
        let s = screen(4, 1, format!("\x1b[{params}mx").as_bytes());
        assert_eq!(s.line(0)[0].style, expected, "CSI {params} m");
    }
}
